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
    ensure_controls(&app)?;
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

fn ensure_controls(app: &tauri::AppHandle) -> Result<(), Stop> {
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
    Ok(())
}

// A single external launch has no desktop input or planner. Resolve a fixed
// provider home locally and use the same cancellable inline approval as Drive.
#[tauri::command]
pub async fn drive_browser(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    provider: String,
) -> Result<(), String> {
    use crate::assist::drive::{Effect, Prompt, Target};
    use crate::session::{Phase, SessionKind, StopReason};
    use std::time::{Duration, Instant};

    if window.label() != "main" {
        return Err("Voice is available in the companion only.".into());
    }
    let host = crate::providers::PROVIDER_HOSTS
        .iter()
        .find(|(id, _)| *id == provider)
        .and_then(|(_, hosts)| hosts.first())
        .ok_or("Choose a supported provider.")?;
    let url = crate::openable_url(&format!("https://{host}/"))?;
    ensure_controls(&app).map_err(|_| "Drive controls unavailable.")?;
    let controller = app.state::<super::VoiceHost>().controller.clone();
    let session = controller
        .begin(SessionKind::Drive)
        .map_err(|_| "Finish speaking first.")?;
    controller.set_phase(&session, Phase::Working);
    tauri::async_runtime::spawn_blocking(move || {
        let controls = app.state::<Controls>().inner().clone();
        let mut view = Inline::new(controls, move |entry| {
            app.emit_to("main", "drive:action", entry).is_ok()
        });
        let target = Target {
            app: "Chrome".into(),
            window: "Provider home".into(),
            element: provider,
            parameters: url.clone(),
            effect: Effect::Other,
        };
        let (tx, rx) = std::sync::mpsc::channel();
        view.progress(1, 1);
        view.ask(
            &session,
            Prompt::Action {
                line: "Open provider home without sending search terms",
                target: &target,
            },
            false,
            tx,
        );
        let result = crate::assist::drive::wait_for_yes(
            &session.token,
            rx,
            Instant::now() + Duration::from_secs(30),
            None,
        )
        .map_err(|_| "Browser launch cancelled.".to_string())
        .and_then(|_| {
            view.status("executing");
            use crate::browsers::{current_os, launch_command, spawn, Live};
            let plan = launch_command(current_os(), &Live, "Chrome", "", &url)?;
            if plan.system_default {
                return Err("Chrome is not installed. No page was opened.".into());
            }
            if !controller.is_live(&session) {
                return Err("Browser launch cancelled.".to_string());
            }
            spawn(&plan)
        });
        view.status(if result.is_ok() { "done" } else { "stopped" });
        controller.end(
            &session,
            if result.is_ok() {
                StopReason::Finished
            } else {
                StopReason::Indicator
            },
        );
        result
    })
    .await
    .map_err(|_| "Browser worker unavailable.")?
}
