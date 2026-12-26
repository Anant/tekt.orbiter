//! IPC adapter for the shared Voice and Drive surface.
use crate::assist::{
    drive::{
        inline::{Controls, Inline},
        safety::{PreviewSafety, Safety},
        stage::{app_only, names_an_app, Hands, NoHands, Stage},
        Drive, Scene, Stop, Window,
    },
    Mode, NamedApp, OfferedModel, PlanRequest, PlannerModel,
};
use crate::model_clients;
use crate::os::{a11y_tree, launcher, platform, switcher};
use std::sync::Arc;
use tauri::{Emitter, Manager};

const MAX_REQUEST_CHARS: usize = 500;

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

/// The preview's one entry point. The window supplies the words of the request and nothing else:
/// app, window, model and risk are all resolved here.
#[tauri::command]
pub async fn drive_start(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    request: String,
) -> Result<String, String> {
    if window.label() != "main" {
        return Err("Drive is available in the companion only.".into());
    }
    let request = request.trim();
    if request.is_empty() {
        return Err("Tell Drive what to do first.".into());
    }
    if request.chars().count() > MAX_REQUEST_CHARS {
        return Err(format!(
            "Keep the request under {MAX_REQUEST_CHARS} characters."
        ));
    }
    let safety: Arc<dyn Safety> = Arc::new(PreviewSafety::default());
    let mut plan = PlanRequest::new(request);
    plan.mode = Mode::Drive;
    plan.platform = freefall_gate::Platform::host();
    plan.sensitive_targets = safety.sensitive().iter().map(|s| s.to_string()).collect();
    let named = {
        let request = request.to_string();
        // A name with "and" in it is looked up in the catalog, which can take seconds.
        tauri::async_runtime::spawn_blocking(move || {
            app_only(
                &request,
                &|name| match (launcher::native(), switcher::native()) {
                    (Some(apps), Some(windows)) => names_an_app(name, &*apps, &*windows),
                    _ => false,
                },
            )
        })
        .await
        .map_err(|_| "Drive ended unexpectedly. Check the app before you continue.".to_string())?
    };
    if let Some((name, may_launch)) = named {
        plan.open_only = true;
        let desktop = stage(NoHands, safety, may_launch)?;
        return run_inline(app, plan, desktop, NamedApp(name)).await;
    }
    if !platform::READS_WINDOWS {
        return Err("On this computer the Drive preview can only open an app or switch to it. Try “open” or “switch to” and the app's name.".into());
    }
    let selection = {
        let db = app
            .try_state::<crate::Database>()
            .ok_or("Settings are not ready yet.")?;
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        crate::voice_settings::load_models(&conn)?.guide
    }
    .ok_or("Choose a Guide & Drive model in Settings first.")?;
    let recipient = model_clients::recipient(&selection).map_err(|e| e.to_string())?;
    if selection.confirmed_recipient.as_deref() != Some(recipient.id.as_str()) {
        return Err("Confirm the Guide & Drive model in Settings first.".into());
    }
    plan.disclosure = disclosure(&recipient);
    let desktop = stage(platform::drive_hands(), safety, true)?;
    run_inline(
        app,
        plan,
        desktop,
        OfferedModel::new(super::live_edges(), selection),
    )
    .await
}

fn disclosure(recipient: &model_clients::Recipient) -> String {
    let mut text = format!(
        "Before each step, {} ({}) receives your request, the names of open apps, and the names, positions and text of the controls in the app being driven. Password fields and excluded apps are left out. {}",
        recipient.name, recipient.destination, recipient.billing_note
    );
    if recipient.billing != model_clients::Billing::Local {
        text.push_str(&format!(
            " {} may retain your request and this screen text under its own retention policy. Orbiter cannot delete it there.",
            recipient.name
        ));
    }
    text
}

fn stage<H: Hands>(
    hands: H,
    safety: Arc<dyn Safety>,
    may_launch: bool,
) -> Result<Stage<H>, String> {
    let missing = "Opening apps is not available on this computer.";
    Ok(Stage::new(
        hands,
        launcher::native().ok_or(missing)?,
        switcher::native().ok_or(missing)?,
        a11y_tree::native(safety.exclusions().clone()).ok_or(missing)?,
        safety,
        may_launch,
    ))
}

/// Trusted callers provide the desktop and planner. Never accept a target, effect classification
/// or input events from the webview. Both outcomes say which steps ran.
async fn run_inline<D, M>(
    app: tauri::AppHandle,
    request: PlanRequest,
    desktop: D,
    model: M,
) -> Result<String, String>
where
    D: Scene + Send + 'static,
    M: PlannerModel + 'static,
{
    ensure_controls(&app).map_err(|e| e.to_string())?;
    let controller = app
        .state::<crate::voice_host::VoiceHost>()
        .controller
        .clone();
    tauri::async_runtime::spawn_blocking(move || {
        // Before the first approval: microphone consent is what usually arms this, and Drive does
        // not need the microphone.
        let escape = super::EscapeHold::hold(&app);
        let controls = app.state::<Controls>().inner().clone();
        let emitter = app.clone();
        let mut window = Inline::new(controls, escape.armed, move |entry| {
            emitter.emit_to("main", "drive:action", entry).is_ok()
        });
        let mut drive =
            Drive::begin(controller, request, desktop, &mut window).map_err(|e| e.to_string())?;
        let result = drive.run_turn(&model, &mut window);
        window.status(if result.is_ok() { "done" } else { "stopped" });
        let report = drive.report(&result);
        result.map(|()| report.clone()).map_err(|_| report)
    })
    .await
    .map_err(|_| "Drive ended unexpectedly. Check the app before you continue.".to_string())?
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
        let escape = super::EscapeHold::hold(&app);
        let controls = app.state::<Controls>().inner().clone();
        let emitter = app.clone();
        let mut view = Inline::new(controls, escape.armed, move |entry| {
            emitter.emit_to("main", "drive:action", entry).is_ok()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model_clients::{Billing, KeyVendor, ModelPath, Selection};

    #[test]
    fn the_consent_names_who_receives_what_and_who_pays() {
        let selection = Selection {
            path: ModelPath::OwnKey {
                vendor: KeyVendor::Anthropic,
                model: "claude-sonnet-5-6".into(),
            },
            billing: Billing::OwnApiKey,
            confirmed_recipient: None,
        };
        let recipient = model_clients::recipient(&selection).unwrap();
        let text = disclosure(&recipient);
        for part in [
            &recipient.name,
            &recipient.destination,
            &recipient.billing_note,
        ] {
            assert!(text.contains(part.as_str()), "{part}");
        }
        assert!(text.contains("text of the controls"));
    }

    #[test]
    fn a_hosted_model_comes_with_a_retention_notice_and_a_local_one_does_not() {
        let mut recipient = model_clients::recipient(&Selection {
            path: ModelPath::OwnKey {
                vendor: KeyVendor::Anthropic,
                model: "claude-sonnet-5-6".into(),
            },
            billing: Billing::OwnApiKey,
            confirmed_recipient: None,
        })
        .unwrap();
        for billing in [Billing::OwnApiKey, Billing::Subscription] {
            recipient.billing = billing;
            assert!(disclosure(&recipient).contains(&format!(
                "{} may retain your request and this screen text",
                recipient.name
            )));
        }
        recipient.billing = Billing::Local;
        assert!(!disclosure(&recipient).contains("retain"));
    }
}
