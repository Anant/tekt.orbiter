//! Only public settings and presence bits cross the IPC boundary.
use crate::model_clients::{model_key_present, KeyVendor};
use serde_json::{json, Value};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
struct Snapshot {
    settings: Value,
    keys: serde_json::Map<String, Value>,
}

#[derive(Default)]
pub struct Cache {
    data: Mutex<Snapshot>,
    // Serialize rebuilds without blocking readers during disk access.
    writer: Mutex<()>,
}

impl Cache {
    fn read(&self) -> Value {
        let data = self.data.lock().unwrap_or_else(|e| e.into_inner());
        let mut result = data.settings.clone();
        if !result.is_null() {
            result["keys"] = Value::Object(data.keys.clone());
        }
        result
    }

    fn update(
        &self,
        db: &crate::Database,
        extras: impl FnOnce() -> (Value, Value),
    ) -> Result<(), String> {
        let _writer = self.writer.lock().map_err(|e| e.to_string())?;
        let (voice, models) = crate::model_commands::load_pair(db)?;
        let lines = crate::disclosure::lines(&voice, &models).unwrap_or_default();
        let (catalog, ptt) = extras();
        self.data.lock().map_err(|e| e.to_string())?.settings =
            json!({"voice":voice,"models":models,"lines":lines,"catalog":catalog,"ptt":ptt});
        Ok(())
    }

    fn warm_keys(&self, present: impl Fn(KeyVendor) -> Option<bool>) {
        use KeyVendor::*;
        for vendor in [Openrouter, Openai, OpenaiResponses, Anthropic, DeepseekChat] {
            // A write can finish while the OS unlock prompt is open. It wins.
            let value = json!(present(vendor));
            self.data
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .keys
                .entry(vendor.id())
                .or_insert(value);
        }
    }

    fn set_key(&self, vendor: KeyVendor, present: bool) {
        self.data
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keys
            .insert(vendor.id().into(), json!(present));
    }
}

#[tauri::command]
pub fn settings_snapshot(cache: State<Cache>) -> Value {
    cache.read()
}

pub fn key_changed(app: &AppHandle, vendor: KeyVendor, present: bool) {
    app.state::<Cache>().set_key(vendor, present);
    let _ = app.emit("settings-refreshed", ());
}

pub fn warm(app: &AppHandle) {
    app.manage(Cache::default());
    refresh(app);
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Cache>()
            .warm_keys(|vendor| model_key_present(vendor).ok());
        let _ = app.emit("settings-refreshed", ());
    });
}

pub fn refresh(app: &AppHandle) {
    if app.try_state::<Cache>().is_none() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let cache = app.state::<Cache>();
        let result = cache.update(&app.state::<crate::Database>(), || {
            let catalog = crate::stt::commands::stt_models(app.clone()).ok();
            let ptt = crate::push_to_talk_settings(app.state(), app.state(), app.state()).ok();
            (json!(catalog), json!(ptt))
        });
        if result.is_ok() {
            let _ = app.emit("settings-refreshed", ());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice_settings::persist_microphone_choice;
    use std::sync::Arc;

    fn database() -> crate::Database {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL);")
            .unwrap();
        crate::store::migrate(&conn).unwrap();
        crate::Database(Arc::new(Mutex::new(conn)))
    }

    #[test]
    fn settings_snapshot_reads_need_no_db_or_keychain_and_writes_win_during_warmup() {
        let cache = Cache::default();
        cache
            .update(&database(), || (Value::Null, Value::Null))
            .unwrap();
        cache.warm_keys(|vendor| {
            if vendor == KeyVendor::Openai {
                cache.set_key(vendor, true);
            }
            Some(false)
        });
        let mut copy = cache.read();
        assert_eq!(copy["keys"]["openai"], true);
        copy["keys"]["openai"] = json!(false);
        assert_eq!(cache.read()["keys"]["openai"], true);
        cache.set_key(KeyVendor::Openai, false);
        assert_eq!(cache.read()["keys"]["openai"], false);
    }

    #[test]
    fn settings_snapshot_refreshes_on_consent_and_voice_writes() {
        let db = database();
        let cache = Cache::default();
        for granted in [true, false] {
            persist_microphone_choice(&db.0.lock().unwrap(), granted).unwrap();
            cache.update(&db, || (Value::Null, Value::Null)).unwrap();
            let snapshot = cache.read();
            assert_eq!(snapshot["voice"]["enabled"], granted);
            assert_eq!(snapshot["voice"]["consent"].is_object(), granted);
        }
    }
}
