//! Edges under a Wayland compositor that has `zwlr_layer_shell_v1`: sway, KDE, Hyprland, COSMIC and
//! others, but not GNOME (#368). An ordinary Wayland window is not told where it is and cannot say where
//! it wants to be. A layer surface is anchored to an edge and says how much room it needs.
//!
//! GTK 3 reaches the protocol through gtk-layer-shell. It is loaded here if the system has it and never
//! linked, so Orbiter still starts without it.

use crate::dock::Side;
use gtk::{glib::translate::ToGlibPtr, prelude::*};
use std::ffi::{c_char, c_int, c_void, CStr};
use std::sync::OnceLock;

type Window = *mut gtk::ffi::GtkWindow;

struct Api {
    init: unsafe extern "C" fn(Window),
    namespace: unsafe extern "C" fn(Window, *const c_char),
    layer: unsafe extern "C" fn(Window, c_int),
    anchor: unsafe extern "C" fn(Window, c_int, c_int),
    margin: unsafe extern "C" fn(Window, c_int, c_int),
    zone: unsafe extern "C" fn(Window, c_int),
    keyboard: unsafe extern "C" fn(Window, c_int),
}

const LAYER_TOP: c_int = 2;
const LEFT: c_int = 0;
const RIGHT: c_int = 1;
const TOP: c_int = 2;
const BOTTOM: c_int = 3;
const KEYBOARD_NONE: c_int = 0;
const KEYBOARD_ON_DEMAND: c_int = 2;

fn load() -> Option<Api> {
    let library = unsafe {
        libc::dlopen(
            c"libgtk-layer-shell.so.0".as_ptr(),
            libc::RTLD_NOW | libc::RTLD_LOCAL,
        )
    };
    if library.is_null() {
        return None;
    }
    let symbol = |name: &CStr| {
        let found = unsafe { libc::dlsym(library, name.as_ptr()) };
        if found.is_null() {
            eprintln!("libgtk-layer-shell has no {name:?}, so Orbiter cannot dock on Wayland");
        }
        (!found.is_null()).then_some(found)
    };
    // The signatures are those of gtk-layer-shell.h 0.6, which first had the keyboard mode.
    unsafe {
        let supported: unsafe extern "C" fn() -> c_int =
            std::mem::transmute(symbol(c"gtk_layer_is_supported")?);
        if supported() == 0 {
            return None;
        }
        Some(Api {
            init: std::mem::transmute::<*mut c_void, _>(symbol(c"gtk_layer_init_for_window")?),
            namespace: std::mem::transmute::<*mut c_void, _>(symbol(c"gtk_layer_set_namespace")?),
            layer: std::mem::transmute::<*mut c_void, _>(symbol(c"gtk_layer_set_layer")?),
            anchor: std::mem::transmute::<*mut c_void, _>(symbol(c"gtk_layer_set_anchor")?),
            margin: std::mem::transmute::<*mut c_void, _>(symbol(c"gtk_layer_set_margin")?),
            zone: std::mem::transmute::<*mut c_void, _>(symbol(c"gtk_layer_set_exclusive_zone")?),
            keyboard: std::mem::transmute::<*mut c_void, _>(symbol(
                c"gtk_layer_set_keyboard_mode",
            )?),
        })
    }
}

fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| crate::dock::wayland().then(load).flatten())
        .as_ref()
}

pub fn available() -> bool {
    api().is_some()
}

fn anchors(side: Side) -> [(c_int, bool); 2] {
    [(LEFT, side == Side::Left), (RIGHT, side == Side::Right)]
}

/// Before the window is first shown: a window that was already an ordinary one stays one.
pub fn adopt(window: &gtk::ApplicationWindow, takes_keyboard: bool) {
    let Some(api) = api() else {
        return;
    };
    let raw: Window = window.upcast_ref::<gtk::Window>().to_glib_none().0;
    let keyboard = if takes_keyboard {
        KEYBOARD_ON_DEMAND
    } else {
        KEYBOARD_NONE
    };
    unsafe {
        (api.init)(raw);
        (api.namespace)(raw, c"orbiter".as_ptr());
        (api.layer)(raw, LAYER_TOP);
        (api.keyboard)(raw, keyboard);
    }
}

/// The rail: full height, and its width taken off what other windows may fill. A layer surface is given
/// the size its content asks for, never the size it is resized to, and one whose content asks for
/// nothing, as a webview does, is never drawn.
pub fn rail(window: &gtk::ApplicationWindow, side: Side, width: i32) {
    let Some(api) = api() else {
        return;
    };
    window.set_size_request(width, width);
    let raw: Window = window.upcast_ref::<gtk::Window>().to_glib_none().0;
    unsafe {
        for (edge, on) in anchors(side)
            .into_iter()
            .chain([(TOP, true), (BOTTOM, true)])
        {
            (api.anchor)(raw, edge, on.into());
        }
        (api.zone)(raw, width);
    }
}

/// The sliver: against the side, this far from the top, and no room taken.
pub fn sliver(window: &gtk::ApplicationWindow, side: Side, top: i32) {
    let Some(api) = api() else {
        return;
    };
    let raw: Window = window.upcast_ref::<gtk::Window>().to_glib_none().0;
    unsafe {
        for (edge, on) in anchors(side).into_iter().chain([(TOP, true)]) {
            (api.anchor)(raw, edge, on.into());
        }
        (api.margin)(raw, TOP, top);
        (api.zone)(raw, 0);
    }
}
