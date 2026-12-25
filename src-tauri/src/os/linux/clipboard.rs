//! The X11 clipboard, through the GTK the window already runs. X11 keeps no copy of its own: the
//! text is there to paste for as long as Orbiter runs, or longer with a clipboard manager.

pub struct LinuxClipboard;

impl crate::os::Clipboard for LinuxClipboard {
    #[cfg(target_os = "linux")]
    fn copy(&mut self, text: &str) -> Result<(), String> {
        use gtk::{gdk, glib};
        let (text, (tx, rx)) = (text.to_string(), std::sync::mpsc::sync_channel(1));
        // GTK is only touched from the thread that runs the window.
        glib::MainContext::default().invoke(move || {
            if gdk::Display::default().is_some() {
                gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD).set_text(&text);
                let _ = tx.send(());
            }
        });
        rx.recv_timeout(std::time::Duration::from_secs(2))
            .map_err(|_| "the window did not take it".into())
    }

    #[cfg(not(target_os = "linux"))]
    fn copy(&mut self, _text: &str) -> Result<(), String> {
        Err("this is not Linux".into())
    }

    fn paste_keys(&self) -> &'static str {
        "Ctrl+V"
    }
}
