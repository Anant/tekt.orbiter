//! IPC adapter for the shared Voice and Drive surface.
use crate::assist::{
    drive::{
        inline::{Controls, Inline},
        Desktop, Drive, Stop, Window,
    },
    PlanRequest,
};
use tauri::{Emitter, Manager};

#[tauri::command]
pub fn drive_reply(
    window: tauri::WebviewWindow,
    controls: tauri::State<'_, Controls>,
    id: u64,
    decision: String,
) -> Result<(), ()> {
    if window.label() != "main" {
        return Err(());
    }
    controls.respond(id, &decision)
}

#[tauri::command]
pub fn drive_cancel(
    window: tauri::WebviewWindow,
    controls: tauri::State<'_, Controls>,
    id: u64,
) -> Result<(), ()> {
    if window.label() != "main" {
        return Err(());
    }
    controls.respond(id, "cancel")
}

/// Trusted callers provide a pinned desktop and planner. Never accept a target,
/// effect classification or input events from the webview.
#[allow(dead_code)]
pub async fn run_inline<D, M>(
    app: tauri::AppHandle,
    request: PlanRequest,
    desktop: D,
    model: M,
) -> Result<(), Stop>
where
    D: Desktop + Send + 'static,
    M: crate::assist::PlannerModel + 'static,
{
    if app.try_state::<Controls>().is_none() {
        app.plugin(
            tauri::plugin::Builder::<tauri::Wry>::new("drive")
                .invoke_handler(tauri::generate_handler![drive_reply, drive_cancel])
                .setup(|app, _| {
                    app.manage(Controls::default());
                    Ok(())
                })
                .build(),
        )
        .map_err(|_| Stop::Unavailable)?;
    }
    let controller = app
        .state::<crate::voice_host::VoiceHost>()
        .controller
        .clone();
    tauri::async_runtime::spawn_blocking(move || {
        let controls = app.state::<Controls>().inner().clone();
        let mut window = Inline::new(controls, move |entry| {
            app.emit_to("main", "drive:action", entry).is_ok()
        });
        let mut drive = Drive::begin(controller, request, desktop, &mut window)?;
        let result = drive.run_turn(&model, &mut window);
        window.status(if result.is_ok() { "done" } else { "stopped" });
        result
    })
    .await
    .map_err(|_| Stop::Unavailable)?
}
