//! IPC adapter for the shared Voice and Drive surface.
use crate::assist::{
    drive::{
        inline::{Controls, Inline},
        safety::{permitted, Classifier, Safety},
        sight,
        stage::{leading_open, names_an_app, Eyes, Hands, NoHands, Opening, Stage},
        Drive, Scene, Stop, Window,
    },
    Leading, Mode, NamedApp, OfferedModel, PlanRequest, PlannerModel,
};
use crate::model_clients;
use crate::os::{
    a11y_tree, capture::Exclusions, launcher, platform, switcher, CaptureTarget, PermittedCapture,
};
use crate::session::StopReason;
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
    // The panel shows Stop at once, and so does the tray. Looking the app up can take seconds.
    app.state::<super::VoiceHost>().handoff_starts();
    let result = from_panel(window, &app, request).await;
    app.state::<super::VoiceHost>().handoff_stopped();
    result
}

/// `drive_start` for a caller that has already marked the handoff.
pub(super) async fn from_panel(
    window: tauri::WebviewWindow,
    app: &tauri::AppHandle,
    request: String,
) -> Result<String, String> {
    if window.label() != "main" {
        return Err("Drive is available in the companion only.".into());
    }
    let request = DriveRequest {
        text: request,
        leading_app: None,
        task: None,
        origin: Origin::Panel,
    };
    Ok(drive(app, request).await?)
}

/// Where a request came from. It changes nothing about consent, risk or what Drive may do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)] // Voice and Typed are for callers of `start_drive`.
pub(crate) enum Origin {
    Voice,
    Typed,
    Panel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DriveRequest {
    /// The full utterance or typed text, trimmed.
    pub(crate) text: String,
    /// App the user asked to open/switch to, if the router resolved one.
    pub(crate) leading_app: Option<String>,
    /// What to do inside that app; None or empty means "just open/switch".
    pub(crate) task: Option<String>,
    #[allow(dead_code)]
    pub(crate) origin: Origin,
}

#[derive(Debug)]
pub(crate) enum DriveError {
    Message(String),
}

impl From<DriveError> for String {
    fn from(e: DriveError) -> String {
        match e {
            DriveError::Message(m) => m,
        }
    }
}

impl From<String> for DriveError {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

impl From<&str> for DriveError {
    fn from(message: &str) -> Self {
        Self::Message(message.into())
    }
}

/// Runs Drive for a request. Same engine, consent, Stop and Esc-Esc behaviour as the
/// Drive panel's Start Drive button. Emits `drive:action` exactly as today.
#[allow(dead_code)] // The panel needs the report this drops, so it calls `drive` itself.
pub(crate) async fn start_drive(
    app: &tauri::AppHandle,
    req: DriveRequest,
) -> Result<(), DriveError> {
    drive(app, req).await.map(drop)
}

/// The request as Drive reads it, before anything on this computer is looked up.
#[derive(Debug, PartialEq, Eq)]
struct Asked {
    text: String,
    opening: Option<Opening>,
    /// The router already found this app, so it is not looked up again to see whether it is one.
    routed: bool,
}

/// `known` says whether a name with "and" or "&" in it is all of one app's name.
fn asked(req: DriveRequest, known: &dyn Fn(&str) -> bool) -> Result<Asked, DriveError> {
    let text = req.text.trim();
    if text.is_empty() {
        return Err("Tell Drive what to do first.".into());
    }
    let task = req.task.as_deref().unwrap_or_default().trim();
    if text.chars().count().max(task.chars().count()) > MAX_REQUEST_CHARS {
        return Err(format!("Keep the request under {MAX_REQUEST_CHARS} characters.").into());
    }
    let read = leading_open(text, known);
    let named = req.leading_app.as_deref().unwrap_or_default().trim();
    let routed = !named.is_empty();
    let opening = if routed {
        Some(Opening {
            app: named.into(),
            task: task.into(),
            may_launch: read.is_none_or(|read| read.may_launch),
        })
    } else {
        read
    };
    Ok(Asked {
        text: text.into(),
        opening,
        routed,
    })
}

/// Returns the report: which steps ran, whether or not the task finished.
async fn drive(app: &tauri::AppHandle, req: DriveRequest) -> Result<String, DriveError> {
    // A name with "and" in it is looked up in the catalog, which can take seconds.
    let Asked {
        text,
        opening,
        routed,
    } = tauri::async_runtime::spawn_blocking(move || {
        asked(
            req,
            &|name| match (launcher::native(), switcher::native()) {
                (Some(apps), Some(windows)) => names_an_app(name, &*apps, &*windows),
                _ => false,
            },
        )
    })
    .await
    .map_err(|_| "Drive ended unexpectedly. Check the app before you continue.".to_string())??;
    let excluded = excluded(app)?;
    let safety: Arc<dyn Safety> = Arc::new(Classifier::with(excluded.clone()));
    let mut plan = PlanRequest::new(text);
    plan.mode = Mode::Drive;
    plan.platform = freefall_gate::Platform::host();
    plan.sensitive_targets = safety.never_typed().iter().map(|s| s.to_string()).collect();
    if let Some(only) = opening.as_ref().filter(|opening| opening.task.is_empty()) {
        plan.open_only = true;
        let desktop = stage(NoHands, safety, only.may_launch)?;
        return Ok(run_inline(app.clone(), plan, desktop, NamedApp(only.app.clone())).await?);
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
    let model = OfferedModel::for_drive(super::live_edges(), selection);
    let sees = model.sees().is_some();
    plan.disclosure = disclosure(&recipient, sees);
    let mut launches = true;
    if let Some(opening) = opening {
        let known = routed || {
            let looking = stage(NoHands, safety.clone(), opening.may_launch)?;
            let name = opening.app.clone();
            tauri::async_runtime::spawn_blocking(move || looking.knows(&name))
                .await
                .map_err(|_| "Drive could not look up the app. Try again.")?
        };
        // Not an app: the model reads the whole request, and every step asks.
        if known {
            launches = opening.may_launch;
            plan.leading = Some(Leading {
                app: opening.app,
                task: opening.task,
            });
        } else if !opening.may_launch {
            // Installed and not open. "Switch to" never starts an app, and the model could.
            let looking = stage(NoHands, safety.clone(), true)?;
            let name = opening.app.clone();
            let installed = tauri::async_runtime::spawn_blocking(move || looking.knows(&name))
                .await
                .map_err(|_| "Drive could not look up the app. Try again.")?;
            if installed {
                return Err(format!(
                    "{0} is not open, so there is nothing to switch to. Say “open {0}” to start it.",
                    opening.app
                )
                .into());
            }
        }
    }
    let eyes = sees.then(|| Eyes {
        target: pinned,
        frame: sight::frame_if_thin,
        exclusions: excluded,
    });
    let desktop = stage(platform::drive_hands(), safety, launches)?.with_eyes(eyes);
    Ok(run_inline(app.clone(), plan, desktop, model).await?)
}

/// The user's list counts for every step, opening an app included, so an unreadable one stops here.
/// It is the live list: an app added in Settings while Drive runs is refused from then on.
fn excluded(app: &tauri::AppHandle) -> Result<Exclusions, String> {
    let db = app
        .try_state::<crate::Database>()
        .ok_or("Settings are not ready yet.")?;
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let apps = crate::voice_settings::excluded_apps(&conn).map_err(|error| {
        format!("Drive could not read the apps you excluded, so it did not start: {error}")
    })?;
    let host = app.state::<super::VoiceHost>();
    super::guide::exclude(&host, &apps);
    Ok(host.guide_excluded.clone())
}

/// The capture that shows this window, from the metadata Guide uses. It is known only for the app
/// window nearest the front, so a window behind another gets no picture.
fn pinned(window: u64) -> Option<PermittedCapture> {
    platform::guide_target()
        .ok()
        .flatten()
        .filter(|front| front.target == CaptureTarget::Window(window))
}

fn disclosure(recipient: &model_clients::Recipient, pictures: bool) -> String {
    let mut text = format!(
        "Before each step, {} ({}) receives your request, the names of open apps, and the names, positions and text of the controls in the app being driven. Password fields and excluded apps are left out. {}",
        recipient.name, recipient.destination, recipient.billing_note
    );
    if pictures {
        text.push_str(" When an app lists too few controls to work from, that step also sends one picture of the app's window, with everything visible in it. The apps Guide and Drive never touch are never pictured, and the picture is not saved on this computer.");
    }
    if recipient.billing != model_clients::Billing::Local {
        let shown = if pictures {
            "this screen text and any picture"
        } else {
            "this screen text"
        };
        text.push_str(&format!(
            " {} may retain your request and {shown} under its own retention policy. Orbiter cannot delete it there.",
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
        let host = app.state::<crate::voice_host::VoiceHost>();
        // Stopped while the app was looked up: nothing is asked for a request that is over.
        if host.stopped_early() {
            return Err(Stop::Interrupted.to_string());
        }
        let mut drive = Drive::begin(controller.clone(), request, desktop, &mut window)
            .map_err(|e| e.to_string())?;
        // Stop was on screen before this session existed. Pressed then, it found nothing to cancel.
        if host.handoff_stopped() {
            controller.stop(StopReason::Indicator);
        }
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

/// `drive_browser` only ever opens Chrome. `program` is what would be run, for a list that names it.
fn browser_allowed(safety: &dyn Safety, program: &str) -> Result<(), String> {
    let program = program.rsplit(['/', '\\']).next().unwrap_or_default();
    let names: Vec<&str> = ["Chrome", program]
        .into_iter()
        .filter(|name| !name.is_empty())
        .collect();
    permitted(safety, &names, 0).map_err(|stop| stop.to_string())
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
    let safety = Classifier::with(excluded(&app)?);
    browser_allowed(&safety, "")?;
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
            // Again, with the program found: Settings were open all the while.
            browser_allowed(&safety, &plan.program)?;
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
        let text = disclosure(&recipient, false);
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
            assert!(disclosure(&recipient, false).contains(&format!(
                "{} may retain your request and this screen text",
                recipient.name
            )));
        }
        recipient.billing = Billing::Local;
        assert!(!disclosure(&recipient, false).contains("retain"));
    }

    #[test]
    fn an_excluded_browser_is_not_opened_for_a_provider_page() {
        let excluded = Exclusions::default();
        let safety = Classifier::with(excluded.clone());
        assert!(browser_allowed(&safety, "").is_err(), "no list was read");
        excluded.set(["outlook.exe"]);
        assert_eq!(browser_allowed(&safety, "/usr/bin/google-chrome"), Ok(()));
        for listed in ["chrome.exe", "Google Chrome", "chrome"] {
            excluded.set([listed]);
            let refused = browser_allowed(&safety, "").unwrap_err();
            assert_eq!(refused, "Chrome is excluded from Drive.", "{listed}");
        }
        excluded.set(["google-chrome"]);
        assert!(browser_allowed(&safety, "/usr/bin/google-chrome").is_err());
    }

    /// On a computer where no name with "and" in it is an app's.
    fn asked(req: DriveRequest) -> Result<Asked, DriveError> {
        super::asked(req, &|_| false)
    }

    fn request(text: &str, app: Option<&str>, task: Option<&str>, origin: Origin) -> DriveRequest {
        DriveRequest {
            text: text.into(),
            leading_app: app.map(Into::into),
            task: task.map(Into::into),
            origin,
        }
    }

    #[test]
    fn plain_text_and_a_routed_request_ask_for_the_same_thing_from_every_origin() {
        for origin in [Origin::Panel, Origin::Voice, Origin::Typed] {
            let text = " open Paint and draw a circle ";
            let read = asked(request(text, None, None, origin)).unwrap();
            let routed =
                asked(request(text, Some("Paint"), Some("draw a circle"), origin)).unwrap();
            assert_eq!(read.text, "open Paint and draw a circle");
            assert_eq!(
                read.opening,
                Some(Opening {
                    app: "Paint".into(),
                    task: "draw a circle".into(),
                    may_launch: true,
                })
            );
            assert_eq!((&read.text, &read.opening), (&routed.text, &routed.opening));
            assert!(routed.routed && !read.routed);
            // An empty name or task is a missing one.
            let blank = asked(request(text, Some(" "), Some(""), origin)).unwrap();
            assert_eq!(blank, read);
            let bare = asked(request("bring up Slack", Some("Slack"), None, origin)).unwrap();
            assert_eq!(bare.opening.unwrap().task, "");
            let switch = asked(request("switch to Slack", Some("Slack"), None, origin)).unwrap();
            assert!(!switch.opening.unwrap().may_launch);
            assert_eq!(
                asked(request("click Save", None, None, origin))
                    .unwrap()
                    .opening,
                None
            );
            assert!(asked(request("  ", Some("Slack"), None, origin)).is_err());
            let long = "x".repeat(MAX_REQUEST_CHARS + 1);
            assert!(asked(request(&long, None, None, origin)).is_err());
            assert!(asked(request("open Slack", Some("Slack"), Some(&long), origin)).is_err());
        }
    }

    #[test]
    fn the_entry_points_keep_their_signatures() {
        use std::future::Future;
        fn command<F: Future<Output = Result<String, String>>>(
            _: fn(tauri::WebviewWindow, tauri::AppHandle, String) -> F,
        ) {
        }
        fn internal<'a, F: Future<Output = Result<(), DriveError>> + 'a>(
            _: fn(&'a tauri::AppHandle, DriveRequest) -> F,
        ) {
        }
        command(drive_start);
        internal(start_drive);
        assert_eq!(String::from(DriveError::Message("why".into())), "why");
    }

    #[test]
    fn the_consent_mentions_a_picture_only_when_one_could_be_sent() {
        let recipient = model_clients::recipient(&Selection {
            path: ModelPath::OwnKey {
                vendor: KeyVendor::Anthropic,
                model: "claude-sonnet-5-6".into(),
            },
            billing: Billing::OwnApiKey,
            confirmed_recipient: None,
        })
        .unwrap();
        assert!(!disclosure(&recipient, false).contains("picture"));
        let text = disclosure(&recipient, true);
        assert!(text.contains("sends one picture of the app's window"));
        assert!(text.contains("this screen text and any picture"));
    }

    #[test]
    fn only_a_drive_model_that_takes_pictures_is_offered_one() {
        let own = Selection {
            path: ModelPath::OwnKey {
                vendor: KeyVendor::Anthropic,
                model: "claude-sonnet-5-6".into(),
            },
            billing: Billing::OwnApiKey,
            confirmed_recipient: None,
        };
        let text_only = Selection {
            path: ModelPath::OwnKey {
                vendor: KeyVendor::DeepseekChat,
                model: "any".into(),
            },
            ..own.clone()
        };
        let edges = crate::voice_host::live_edges;
        assert!(OfferedModel::for_drive(edges(), own.clone())
            .sees()
            .is_some());
        assert!(OfferedModel::for_drive(edges(), text_only).sees().is_none());
        // Guide's model would answer a Drive step with a pointer.
        assert!(OfferedModel::new(edges(), own).sees().is_none());
    }
}
