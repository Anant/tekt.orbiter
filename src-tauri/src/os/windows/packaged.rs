//! Packaged (Store, UWP, MSIX) apps: what the values Win32 and the shell hand back mean. Plain
//! functions, so they compile and are tested on every OS; `shell.rs` reads the values.
//!
//! A UWP app does not own its window. `ApplicationFrameHost.exe` owns the top-level frame, for every
//! such app at once, and the app draws in a `Windows.UI.Core.CoreWindow` of its own process inside
//! it. Taken at face value every one of them is the same app, and nothing in them belongs to the
//! process that owns the window. No app is named here: identity comes from the AppUserModelID.

use crate::os::capture::{normalize_app_id, AppIdentity};
use crate::os::launcher::{spoken_name, Catalog};
use crate::os::switcher::display_name_for_app_id;

/// The class of the window a UWP app draws in.
pub const CORE_WINDOW: &str = "Windows.UI.Core.CoreWindow";
/// The Windows process that owns the frames, never an app itself.
const FRAME_HOST: &str = "applicationframehost";
/// `ShellExecuteW` starts any AppsFolder item by this prefix and its AppUserModelID.
const APPS_FOLDER: &str = r"shell:AppsFolder\";

/// One item of the AppsFolder: everything the Start menu can start, packaged or not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellApp {
    pub name: String,
    pub app_user_model_id: String,
}

pub fn launch_target(app_user_model_id: &str) -> String {
    format!("{APPS_FOLDER}{app_user_model_id}")
}

pub fn is_launch_target(target: &str) -> bool {
    target.starts_with(APPS_FOLDER)
}

/// Added after the Start Menu, which keeps the names it already has.
pub fn add_shell_apps(catalog: &mut Catalog, found: impl IntoIterator<Item = ShellApp>) {
    for app in found {
        let id = app.app_user_model_id.trim();
        if id.is_empty() || id.chars().any(char::is_control) {
            continue;
        }
        catalog.add(id, &app.name, launch_target(id));
    }
}

pub fn is_frame_host(image: &str) -> bool {
    normalize_app_id(image) == FRAME_HOST
}

/// Whether a visible, titled top-level window is an app someone could switch to. A `CoreWindow` is
/// top-level only while its app is minimised or suspended, beside the frame that stands for it, or
/// when it is the shell's own. A cloaked frame is what a closed or suspended app leaves behind:
/// listed, it would be switched to in place of starting the app.
pub fn is_app(class: &str, image: &str, cloaked: bool) -> bool {
    class != CORE_WINDOW && !(cloaked && is_frame_host(image))
}

/// A window by handle and owning process.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Win {
    pub window: u64,
    pub pid: u32,
}

/// The app windows inside a frame, from all its child windows and their classes.
pub fn hosted(frame: Win, children: impl IntoIterator<Item = (Win, String)>) -> Vec<Win> {
    children
        .into_iter()
        .filter(|(win, class)| class == CORE_WINDOW && win.pid != 0 && win.pid != frame.pid)
        .map(|(win, _)| win)
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostedApp {
    pub pid: u32,
    /// Executable file name. `None` when the process would not say.
    pub image: Option<String>,
    pub app_user_model_id: Option<String>,
}

/// One `ApplicationFrameHost.exe` window as read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub title: String,
    pub app_user_model_id: Option<String>,
    pub hosted: Vec<HostedApp>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppName {
    pub app_id: String,
    pub app_name: String,
}

impl Frame {
    /// Whose window this is. The AppUserModelID comes first because it does not change: the hosted
    /// child leaves the frame while the app is minimised, and a window is matched again by exactly
    /// these two values before it is focused. `shown` is the shell's name for an AppUserModelID, the
    /// one the launcher lists. `None` when nothing but a title is known, which names no app.
    pub fn app(&self, shown: &dyn Fn(&str) -> Option<String>) -> Option<AppName> {
        let known = |id: &Option<String>| id.clone().filter(|id| !id.trim().is_empty());
        let id = known(&self.app_user_model_id).or_else(|| {
            self.hosted
                .iter()
                .find_map(|app| known(&app.app_user_model_id))
        });
        let image = self.hosted.iter().find_map(|app| known(&app.image));
        let app_id = id.clone().or_else(|| image.clone())?;
        let app_name = id
            .and_then(|id| shown(&id))
            .or_else(|| titled(&self.title))
            .or_else(|| image.map(|image| display_name_for_app_id(&image)))
            .map(|name| spoken_name(&name))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| app_id.clone());
        Some(AppName { app_id, app_name })
    }

    /// Every name the exclusion list has to pass before the window is read. A hosted process that
    /// would not name itself, or a frame whose app is not known, is left empty, which refuses.
    pub fn owners(&self, frame_pid: u32, app: Option<&AppName>) -> Vec<AppIdentity> {
        let mut owners: Vec<_> = self
            .hosted
            .iter()
            .map(|app| AppIdentity {
                app_id: app.image.clone().unwrap_or_default(),
                pid: app.pid,
            })
            .collect();
        let names = app.map_or(vec![String::new()], |app| {
            vec![app.app_id.clone(), app.app_name.clone()]
        });
        owners.extend(names.into_iter().map(|app_id| AppIdentity {
            app_id,
            pid: frame_pid,
        }));
        owners
    }
}

/// Windows writes a frame's title as `what is open - app name`. Only the app's part is kept: the
/// rest can be the name of a message or a document. A title without that part names no app, since
/// it can be a document's name alone, and the names of open apps reach the model before the user
/// has chosen any of them.
fn titled(title: &str) -> Option<String> {
    let (_, name) = title.rsplit_once(" - ")?;
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// The window Drive acts in. `hosted` is empty unless a frame host owns it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pinned {
    pub win: Win,
    pub hosted: Vec<Win>,
}

impl Pinned {
    /// `owner` is the process that owns the pinned handle now, since a handle can be given away.
    pub fn is_front(&self, front: Win, owner: u32, own: u32) -> bool {
        self.win.pid != 0
            && self.win.window != 0
            && self.win.pid != own
            && owner == self.win.pid
            && (front == self.win || self.hosted.contains(&front))
    }

    /// `hit` is the window under the point and `root` the top-level window it is in. Inside a frame
    /// the window that was hit has to be the frame's or the app's own.
    pub fn owns_point(&self, hit: Win, root: Win) -> bool {
        if self.hosted.contains(&hit) || self.hosted.contains(&root) {
            return true;
        }
        self.win.window != 0
            && root.window == self.win.window
            && (self.hosted.is_empty() || self.owns_process(hit.pid))
    }

    pub fn owns_process(&self, pid: u32) -> bool {
        pid != 0 && (pid == self.win.pid || self.hosted.iter().any(|app| app.pid == pid))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::capture::Exclusions;
    use crate::os::launcher::{resolve_installed, sanitize_query, InstalledApp, LaunchError};
    use crate::os::switcher::{resolve_window, WindowInfo};
    use crate::os::CaptureError;

    const OWN: u32 = 7;
    const HOST: u32 = 100;

    fn shell(name: &str, id: &str) -> ShellApp {
        ShellApp {
            name: name.into(),
            app_user_model_id: id.into(),
        }
    }

    /// Two store apps, one with a name no query may spell, a classic app and a packaged Win32 one.
    fn store() -> Vec<ShellApp> {
        vec![
            shell("Calculator", "Contoso.Calc_8wekyb3d8bbwe!App"),
            shell("Weather", "Contoso.Weather_8wekyb3d8bbwe!App"),
            shell("Films & TV", "Contoso.Video_8wekyb3d8bbwe!Contoso.Video"),
            shell("Ночник", "Fabrikam.Lamp_abc123!App"),
            shell(
                "Text Studio",
                r"{6D809377-6AF0-444B-8957-A3773F02200E}\Text Studio\studio.exe",
            ),
            shell("Terminal", "Fabrikam.Terminal_abc123!App"),
        ]
    }

    fn catalog(found: Vec<ShellApp>) -> Vec<InstalledApp> {
        let mut catalog = Catalog::default();
        catalog.add(
            "text-studio",
            "Text Studio",
            r"C:\Start Menu\Text Studio.lnk",
        );
        add_shell_apps(&mut catalog, found);
        // App Paths: one app of its own, and a packaged one by a path Windows may not start.
        catalog.add("studio", "studio", r"C:\Program Files\studio.exe");
        catalog.add(
            "terminal",
            "terminal",
            r"C:\WindowsApps\Terminal\terminal.exe",
        );
        catalog.finish()
    }

    #[test]
    fn every_packaged_app_is_found_by_its_name_and_started_by_its_id() {
        let apps = catalog(store());
        for (query, id) in [
            ("calculator", "Contoso.Calc_8wekyb3d8bbwe!App"),
            ("Weather", "Contoso.Weather_8wekyb3d8bbwe!App"),
            ("films and tv", "Contoso.Video_8wekyb3d8bbwe!Contoso.Video"),
            ("ночник", "Fabrikam.Lamp_abc123!App"),
            ("Terminal", "Fabrikam.Terminal_abc123!App"),
        ] {
            let app = resolve_installed(query, &apps).unwrap();
            assert_eq!(app.info.id, id, "{query}");
            assert_eq!(app.target, format!(r"shell:AppsFolder\{id}"));
            assert!(is_launch_target(&app.target));
        }
        assert!(matches!(
            resolve_installed("maps", &apps),
            Err(LaunchError::NotFound(_))
        ));
    }

    #[test]
    fn the_same_app_from_two_places_is_listed_once_and_the_first_one_wins() {
        let apps = catalog(store());
        let studio = resolve_installed("text studio", &apps).unwrap();
        assert_eq!(studio.target, r"C:\Start Menu\Text Studio.lnk");
        assert!(!is_launch_target(&studio.target));
        // Two of the store's names are taken twice: once before it and once after.
        assert_eq!(apps.len(), 1 + store().len());

        let twice = catalog(store().into_iter().chain(store()).collect());
        assert_eq!(twice, apps);
    }

    #[test]
    fn an_item_without_a_usable_name_or_id_is_left_out() {
        let bad = vec![
            shell("Maps", ""),
            shell("Maps", "  "),
            shell("Maps", "Contoso.Maps\0!App"),
            shell("", "Contoso.Blank_1!App"),
            shell("…", "Contoso.Dots_1!App"),
        ];
        assert_eq!(catalog(bad), catalog(vec![]));
    }

    fn frame(title: &str, id: Option<&str>, app: Option<(u32, &str)>) -> Frame {
        Frame {
            title: title.into(),
            app_user_model_id: id.map(Into::into),
            hosted: app
                .into_iter()
                .map(|(pid, image)| HostedApp {
                    pid,
                    image: Some(image.into()),
                    app_user_model_id: None,
                })
                .collect(),
        }
    }

    fn shown(id: &str) -> Option<String> {
        store()
            .into_iter()
            .find(|app| app.app_user_model_id == id)
            .map(|app| app.name)
    }

    #[test]
    fn a_frame_is_named_after_the_app_in_it() {
        for (frame, id, name) in [
            (
                frame(
                    "Calculator",
                    Some("Contoso.Calc_8wekyb3d8bbwe!App"),
                    Some((21, "CalcApp.exe")),
                ),
                "Contoso.Calc_8wekyb3d8bbwe!App",
                "Calculator",
            ),
            // The title is not the name when the shell knows the name.
            (
                frame(
                    "Oslo - Weather",
                    Some("Contoso.Weather_8wekyb3d8bbwe!App"),
                    None,
                ),
                "Contoso.Weather_8wekyb3d8bbwe!App",
                "Weather",
            ),
            // The id is only on the process, and the shell does not list it.
            (
                Frame {
                    hosted: vec![HostedApp {
                        pid: 23,
                        image: Some("Player.exe".into()),
                        app_user_model_id: Some("Fabrikam.Player_1!App".into()),
                    }],
                    ..frame("Secret song - Player & Radio", None, None)
                },
                "Fabrikam.Player_1!App",
                "Player and Radio",
            ),
            // Nothing but the process.
            (
                frame("", None, Some((24, "Notes.exe"))),
                "Notes.exe",
                "Notes",
            ),
        ] {
            let app = frame.app(&shown).unwrap();
            assert_eq!((app.app_id.as_str(), app.app_name.as_str()), (id, name));
            assert!(!is_frame_host(&app.app_id));
        }
        assert_eq!(frame("Anything", None, None).app(&shown), None);
    }

    #[test]
    fn a_title_names_an_app_only_by_its_app_part() {
        let unlisted = Some("Fabrikam.Unlisted_1!App");
        for title in ["Salary review.docx", "Re: your offer", " - ", ""] {
            let app = frame(title, unlisted, Some((25, "Writer.exe")));
            assert_eq!(app.app(&shown).unwrap().app_name, "Writer", "{title}");
            let app = frame(title, unlisted, None).app(&shown).unwrap();
            assert_eq!(app.app_name, app.app_id, "{title}");
        }
        let app = frame("Salary - review.docx - Ink Pad", unlisted, None);
        assert_eq!(app.app(&shown).unwrap().app_name, "Ink Pad");
    }

    /// Minimising takes the hosted window out of the frame. The window must still be the same one.
    #[test]
    fn a_frame_keeps_its_identity_while_the_app_is_minimised() {
        for app in store() {
            let id = Some(app.app_user_model_id.as_str());
            assert_eq!(
                frame("Up", id, Some((21, "App.exe"))).app(&shown),
                frame("Away", id, None).app(&shown),
            );
        }
    }

    /// What the stage does after a launch: match the new windows by the name of the app it started.
    #[test]
    fn a_started_packaged_app_is_matched_to_its_window() {
        let apps = catalog(store());
        let windows: Vec<WindowInfo> = store()
            .iter()
            .enumerate()
            .map(|(i, app)| {
                let named = frame("", Some(&app.app_user_model_id), None)
                    .app(&shown)
                    .unwrap();
                WindowInfo {
                    id: i as u64 + 1,
                    app_id: named.app_id,
                    app_name: named.app_name,
                    pid: HOST,
                }
            })
            .collect();
        for app in &apps {
            assert_eq!(
                sanitize_query(&app.info.name).as_ref(),
                Ok(&app.info.name),
                "the stage could not ask for it"
            );
            if is_launch_target(&app.target) {
                let window = resolve_window(&app.info.name, &windows).unwrap();
                assert_eq!(window.app_id, app.info.id);
            }
        }
    }

    #[test]
    fn leftover_frames_and_bare_core_windows_are_not_apps() {
        let host = "ApplicationFrameHost.exe";
        assert!(is_app("ApplicationFrameWindow", host, false));
        assert!(!is_app("ApplicationFrameWindow", host, true));
        assert!(!is_app(CORE_WINDOW, "App.exe", false));
        // An ordinary window on another virtual desktop is cloaked too, and still an app.
        assert!(is_app("Editor", "editor.exe", true));
        assert!(is_frame_host(
            r"C:\Windows\System32\APPLICATIONFRAMEHOST.EXE"
        ));
        assert!(!is_frame_host("ApplicationFrameHostess.exe"));
    }

    fn excluding(apps: &[&str]) -> Exclusions {
        let exclusions = Exclusions::default();
        exclusions.set(apps.iter().copied());
        exclusions
    }

    #[test]
    fn a_frame_is_excluded_by_the_app_in_it() {
        let vault = frame(
            "Vault",
            Some("Fabrikam.Vault_1!App"),
            Some((21, "VaultUI.exe")),
        );
        let app = vault.app(&|_| Some("My Vault".into())).unwrap();
        let owners = vault.owners(HOST, Some(&app));
        assert_eq!(excluding(&["notes"]).check(&owners), Ok(()));
        for name in ["vaultui", "My Vault", "Fabrikam.Vault_1!App"] {
            assert!(
                matches!(
                    excluding(&[name]).check(&owners),
                    Err(CaptureError::Excluded(_))
                ),
                "{name}"
            );
        }
        let mut silent = vault.clone();
        silent.hosted[0].image = None;
        for owners in [
            silent.owners(HOST, Some(&app)),
            Frame::default().owners(HOST, None),
        ] {
            assert!(matches!(
                excluding(&[]).check(&owners),
                Err(CaptureError::ExclusionUnknown(_))
            ));
        }
    }

    const FRAME: Win = Win {
        window: 1,
        pid: HOST,
    };
    const CORE: Win = Win { window: 2, pid: 21 };

    fn pinned() -> Pinned {
        let title_bar = Win {
            window: 3,
            pid: HOST,
        };
        let stranger = Win { window: 4, pid: 55 };
        Pinned {
            win: FRAME,
            hosted: hosted(
                FRAME,
                [
                    (title_bar, "ApplicationFrameTitleBarWindow".into()),
                    (CORE, CORE_WINDOW.into()),
                    (stranger, "Overlay".into()),
                ],
            ),
        }
    }

    #[test]
    fn only_the_apps_own_core_window_counts_as_hosted() {
        assert_eq!(pinned().hosted, [CORE]);
        let own_core = Win {
            window: 5,
            pid: HOST,
        };
        assert!(hosted(FRAME, [(own_core, CORE_WINDOW.into())]).is_empty());
    }

    #[test]
    fn a_frame_is_in_front_through_itself_or_its_app() {
        let pinned = pinned();
        assert!(pinned.is_front(FRAME, HOST, OWN));
        assert!(pinned.is_front(CORE, HOST, OWN));
        // Another packaged app's frame has the same owner.
        assert!(!pinned.is_front(Win { window: 9, ..FRAME }, HOST, OWN));
        assert!(!pinned.is_front(Win { window: 9, pid: 21 }, HOST, OWN));
        assert!(!pinned.is_front(
            Win {
                window: 8,
                pid: OWN
            },
            HOST,
            OWN
        ));
        // The handle was given to another process, or belongs to Orbiter.
        assert!(!pinned.is_front(FRAME, 55, OWN));
        assert!(!pinned.is_front(FRAME, HOST, HOST));
        assert!(!Pinned::default().is_front(Win::default(), 0, OWN));
    }

    #[test]
    fn a_point_in_the_frame_or_its_app_is_accepted_and_any_other_is_not() {
        let pinned = pinned();
        let title_bar = Win {
            window: 3,
            pid: HOST,
        };
        for (hit, root) in [
            (CORE, FRAME),
            (CORE, CORE),
            (Win { window: 6, pid: 21 }, CORE),
            (title_bar, FRAME),
            (FRAME, FRAME),
        ] {
            assert!(pinned.owns_point(hit, root), "{hit:?} in {root:?}");
        }
        let other_frame = Win { window: 9, ..FRAME };
        let orbiter = Win {
            window: 8,
            pid: OWN,
        };
        for (hit, root) in [
            (
                Win {
                    window: 10,
                    pid: 77,
                },
                Win {
                    window: 10,
                    pid: 77,
                },
            ),
            (
                Win {
                    window: 11,
                    pid: 31,
                },
                other_frame,
            ),
            (other_frame, other_frame),
            (orbiter, orbiter),
            // Another program's window put inside the frame.
            (Win { window: 4, pid: 55 }, FRAME),
            (Win::default(), Win::default()),
        ] {
            assert!(!pinned.owns_point(hit, root), "{hit:?} in {root:?}");
        }
        assert!(pinned.owns_process(HOST) && pinned.owns_process(21));
        assert!(!pinned.owns_process(55) && !pinned.owns_process(OWN) && !pinned.owns_process(0));
    }

    #[test]
    fn an_ordinary_window_is_held_to_what_it_was_before() {
        let editor = Win { window: 1, pid: 30 };
        let pinned = Pinned {
            win: editor,
            hosted: vec![],
        };
        assert!(pinned.is_front(editor, 30, OWN));
        assert!(!pinned.is_front(Win { window: 2, pid: 30 }, 30, OWN));
        assert!(pinned.owns_point(Win { window: 5, pid: 30 }, editor));
        assert!(!pinned.owns_point(Win { window: 5, pid: 30 }, Win { window: 2, pid: 30 }));
        assert!(pinned.owns_process(30) && !pinned.owns_process(31));
        assert!(!Pinned::default().owns_point(Win::default(), Win::default()));
    }
}
