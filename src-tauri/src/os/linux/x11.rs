//! Adapted from Freefall clients/linux/src/x11.rs (67d3757).
//! Copyright (c) 2026 Freefall contributors. MIT, THIRD_PARTY_LICENSES/freefall-MIT.txt.
use super::{focus::parse_wm_class, Session};
use crate::os::{
    a11y_tree::BoundingBox,
    capture::{AppIdentity, CaptureSource},
    CaptureError as Error, CaptureFrame, CaptureTarget,
};
use crate::session::CancelToken;
use std::{
    net::Shutdown,
    os::{fd::AsFd, unix::net::UnixStream},
    sync::mpsc,
    time::Duration,
};
use x11rb::{
    connection::Connection,
    protocol::{
        composite::{ConnectionExt as _, Redirect},
        randr::ConnectionExt as _,
        res::{ClientIdMask, ClientIdSpec, ConnectionExt as _},
        xproto::*,
    },
    rust_connection::RustConnection,
};

fn unavailable(e: impl std::fmt::Display) -> Error {
    Error::ApiUnavailable(e.to_string())
}

// Bound setup even for a stale DISPLAY socket or an unresponsive accessibility bus.
// Never use this for posting input: a timed-out worker must not deliver a late action.
pub(super) fn probe<T: Send + 'static>(
    f: impl FnOnce() -> Option<T> + Send + 'static,
) -> Option<T> {
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .spawn(move || {
            let _ = tx.send(f());
        })
        .ok()?;
    rx.recv_timeout(Duration::from_secs(2)).ok().flatten()
}

pub(super) struct X11 {
    pub conn: RustConnection,
    pub root: u32,
    screen: usize,
    pid_atom: u32,
}

impl X11 {
    pub fn connect(session: Session) -> Result<Self, Error> {
        if session != Session::X11 || std::env::var_os("DISPLAY").is_none_or(|d| d.is_empty()) {
            // A portal/PipeWire stream cannot attest every visible owner. Never
            // use XWayland's partial view as a substitute for that guarantee.
            return Err(unavailable("assist requires a native X11 display"));
        }
        probe(|| {
            let (conn, screen) = RustConnection::connect(None).ok()?;
            let root = conn.setup().roots.get(screen)?.root;
            let pid_atom = conn
                .intern_atom(false, b"_NET_WM_PID")
                .ok()?
                .reply()
                .ok()?
                .atom;
            Some(Self {
                conn,
                root,
                screen,
                pid_atom,
            })
        })
        .ok_or_else(|| unavailable("X11 display unavailable"))
    }

    // x11rb waits synchronously for replies. Disconnect a stalled server
    // rather than abandoning an input worker that could resume after Stop.
    // Dropping the sender disarms this deadline between operations.
    pub fn deadline(&self) -> Result<mpsc::Sender<()>, Error> {
        let socket = UnixStream::from(
            self.conn
                .stream()
                .as_fd()
                .try_clone_to_owned()
                .map_err(unavailable)?,
        );
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .spawn(move || {
                if matches!(
                    rx.recv_timeout(Duration::from_secs(3)),
                    Err(mpsc::RecvTimeoutError::Timeout)
                ) {
                    let _ = socket.shutdown(Shutdown::Both);
                }
            })
            .map_err(unavailable)?;
        Ok(tx)
    }

    // _NET_WM_PID is client-supplied. Require the server to confirm it
    // before associating pixels or an AT-SPI connection with this window.
    pub fn verify_pid(&self, w: u32, pid: u32) -> Result<(), Error> {
        let spec = ClientIdSpec {
            client: w,
            mask: ClientIdMask::LOCAL_CLIENT_PID,
        };
        let reply = self
            .conn
            .res_query_client_ids(&[spec])
            .map_err(unavailable)?
            .reply()
            .map_err(unavailable)?;
        if reply.ids.len() != 1 || reply.ids[0].value != [pid] {
            return Err(Error::ExclusionUnknown("unverified X11 client PID".into()));
        }
        Ok(())
    }

    pub fn identity(&self, w: u32) -> Result<AppIdentity, Error> {
        let pid = self
            .conn
            .get_property(false, w, self.pid_atom, AtomEnum::CARDINAL, 0, 1)
            .map_err(unavailable)?
            .reply()
            .map_err(unavailable)?;
        let pid = pid
            .value32()
            .and_then(|mut v| v.next())
            .filter(|p| *p != 0)
            .ok_or_else(|| Error::ExclusionUnknown("missing window PID".into()))?;
        self.verify_pid(w, pid)?;
        let class = self
            .conn
            .get_property(false, w, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 1024)
            .map_err(unavailable)?
            .reply()
            .map_err(unavailable)?;
        let app_id = parse_wm_class(&class.value)
            .filter(|_| class.bytes_after == 0)
            .ok_or_else(|| Error::ExclusionUnknown("missing WM_CLASS".into()))?;
        Ok(AppIdentity { pid, app_id })
    }

    /// Where the window's own content is on the screen, without the frame a window manager adds.
    pub fn place(&self, w: u32) -> Option<BoundingBox> {
        let size = self.conn.get_geometry(w).ok()?;
        let at = self.conn.translate_coordinates(w, self.root, 0, 0).ok()?;
        let (size, at) = (size.reply().ok()?, at.reply().ok()?);
        Some(BoundingBox {
            x: at.dst_x.into(),
            y: at.dst_y.into(),
            width: size.width.into(),
            height: size.height.into(),
        })
    }

    fn monitor(&self, index: u32) -> Result<(i16, i16, u16, u16), Error> {
        let mut list = self
            .conn
            .randr_get_monitors(self.root, true)
            .map_err(unavailable)?
            .reply()
            .map_err(unavailable)?
            .monitors;
        list.sort_by_key(|m| !m.primary);
        let m = list.get(index as usize).ok_or(Error::TargetGone)?;
        Ok((m.x, m.y, m.width, m.height))
    }

    fn image(
        &self,
        id: u32,
        visual: u32,
        (x, y, w, h): (i16, i16, u16, u16),
    ) -> Result<CaptureFrame, Error> {
        let setup = self.conn.setup();
        let screen = &setup.roots[self.screen];
        let valid = screen
            .allowed_depths
            .iter()
            .flat_map(|d| &d.visuals)
            .any(|v| {
                v.visual_id == visual
                    && v.class == VisualClass::TRUE_COLOR
                    && (v.red_mask, v.green_mask, v.blue_mask) == (0xff0000, 0xff00, 0xff)
            });
        if !valid
            || setup.image_byte_order != ImageOrder::LSB_FIRST
            || u64::from(w) * u64::from(h) > 64 * 1024 * 1024
        {
            return Err(unavailable("unsupported X11 visual or frame size"));
        }
        let reply = self
            .conn
            .get_image(ImageFormat::Z_PIXMAP, id, x, y, w, h, u32::MAX)
            .map_err(unavailable)?
            .reply()
            .map_err(|e| Error::NoFrame(e.to_string()))?;
        if !setup
            .pixmap_formats
            .iter()
            .any(|p| p.depth == reply.depth && p.bits_per_pixel == 32)
        {
            return Err(unavailable("expected 32-bit X11 pixels"));
        }
        let mut bgra = reply.data;
        for p in bgra.as_chunks_mut::<4>().0 {
            p[3] = 255;
        }
        Ok(CaptureFrame {
            width: w.into(),
            height: h.into(),
            bgra,
        })
    }
}

pub(super) fn open(session: Session) -> Result<Box<dyn CaptureSource>, Error> {
    let x = X11::connect(session)?;
    let _deadline = x.deadline()?;
    x.conn
        .res_query_clients()
        .map_err(unavailable)?
        .reply()
        .map_err(unavailable)?;
    Ok(Box::new(x))
}

impl CaptureSource for X11 {
    fn owners(&mut self, target: &CaptureTarget) -> Result<Vec<AppIdentity>, Error> {
        let _deadline = self.deadline()?;
        let first = match target {
            CaptureTarget::Window(w) => u32::try_from(*w).map_err(|_| Error::TargetGone)?,
            CaptureTarget::Display(_) => self.root,
        };
        // Include all visible clients on the root, conservatively even on other
        // monitors. Only inherit a parent's identity within the same X client.
        let clients = self
            .conn
            .res_query_clients()
            .map_err(unavailable)?
            .reply()
            .map_err(unavailable)?
            .clients;
        let mut pending = vec![(first, None)];
        let mut owners = Vec::new();
        let mut count = 0;
        while let Some((w, parent)) = pending.pop() {
            count += 1;
            if count > 4096 {
                return Err(Error::ExclusionUnknown("window tree too large".into()));
            }
            let attr = self
                .conn
                .get_window_attributes(w)
                .map_err(unavailable)?
                .reply()
                .map_err(|_| Error::TargetGone)?;
            if attr.map_state != MapState::VIEWABLE || attr.class == WindowClass::INPUT_ONLY {
                if w == first {
                    return Err(Error::TargetGone);
                }
                continue;
            }
            let client = if w == self.root {
                if matches!(target, CaptureTarget::Window(_)) {
                    return Err(Error::TargetGone);
                }
                None
            } else {
                let base = clients
                    .iter()
                    .find(|c| w & !c.resource_mask == c.resource_base)
                    .ok_or_else(|| Error::ExclusionUnknown("unknown X client".into()))?
                    .resource_base;
                if Some(base) != parent {
                    owners.push(self.identity(w)?);
                }
                Some(base)
            };
            let tree = self
                .conn
                .query_tree(w)
                .map_err(unavailable)?
                .reply()
                .map_err(unavailable)?;
            pending.extend(tree.children.into_iter().map(|child| (child, client)));
        }
        Ok(owners)
    }

    /// X11 answers with the pixels at once, so there is no wait to cancel.
    fn grab(&mut self, target: &CaptureTarget, _: &CancelToken) -> Result<CaptureFrame, Error> {
        let _deadline = self.deadline()?;
        let c = &self.conn;
        match target {
            CaptureTarget::Display(i) => self.image(
                self.root,
                c.setup().roots[self.screen].root_visual,
                self.monitor(*i)?,
            ),
            CaptureTarget::Window(w) => {
                let w = u32::try_from(*w).map_err(|_| Error::TargetGone)?;
                let visual = c
                    .get_window_attributes(w)
                    .map_err(unavailable)?
                    .reply()
                    .map_err(|_| Error::TargetGone)?
                    .visual;
                // Never crop the root: an occluder might be excluded.
                c.composite_query_version(0, 4)
                    .map_err(unavailable)?
                    .reply()
                    .map_err(unavailable)?;
                let pix = c.generate_id().map_err(unavailable)?;
                c.composite_redirect_window(w, Redirect::AUTOMATIC)
                    .map_err(unavailable)?
                    .check()
                    .map_err(unavailable)?;
                let result = (|| {
                    c.composite_name_window_pixmap(w, pix)
                        .map_err(unavailable)?
                        .check()
                        .map_err(unavailable)?;
                    let g = c
                        .get_geometry(pix)
                        .map_err(unavailable)?
                        .reply()
                        .map_err(unavailable)?;
                    self.image(pix, visual, (0, 0, g.width, g.height))
                })();
                let _ = c.free_pixmap(pix);
                let _ = c.composite_unredirect_window(w, Redirect::AUTOMATIC);
                let _ = c.flush();
                result
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::Capture;
    #[test]
    fn assist_is_lazy_and_restricted_sessions_fail_closed() {
        let mut cap = crate::os::platform::assist_capture(Default::default());
        assert_eq!(
            cap.capture(&CaptureTarget::Display(0), &CancelToken::new()),
            Err(Error::AssistOff)
        );
        for s in [Session::Unknown, Session::Wayland] {
            assert!(matches!(open(s), Err(Error::ApiUnavailable(_))));
        }
        if std::env::var_os("DISPLAY").is_none() {
            assert!(matches!(cap.enable_assist(), Err(Error::ApiUnavailable(_))));
        }
    }

    // Run only on a disposable X server. Never capture a developer's desktop in CI.
    #[test]
    #[ignore = "requires an isolated Xvfb display"]
    fn xvfb_capture_and_exclusions() {
        use x11rb::wrapper::ConnectionExt as _;
        let x = X11::connect(Session::X11).unwrap();
        let c = &x.conn;
        let w = c.generate_id().unwrap();
        c.create_window(
            0,
            w,
            x.root,
            10,
            10,
            60,
            40,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new().background_pixel(0x123456),
        )
        .unwrap()
        .check()
        .unwrap();
        c.change_property8(
            PropMode::REPLACE,
            w,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            b"test\0Fixture\0",
        )
        .unwrap();
        c.change_property32(
            PropMode::REPLACE,
            w,
            x.pid_atom,
            AtomEnum::CARDINAL,
            &[std::process::id()],
        )
        .unwrap();
        c.map_window(w).unwrap().check().unwrap();
        let exclusions = crate::os::capture::Exclusions::default();
        let mut gate = crate::os::platform::assist_capture(exclusions.clone());
        gate.enable_assist().unwrap();
        for target in [CaptureTarget::Window(w.into()), CaptureTarget::Display(0)] {
            assert_eq!(
                gate.capture(&target, &CancelToken::new()),
                Err(Error::NotPermitted)
            );
            gate.permit(target.clone());
            exclusions.set(["fixture"]);
            assert!(matches!(
                gate.capture(&target, &CancelToken::new()),
                Err(Error::Excluded(_))
            ));
            exclusions.set(["other"]);
            let frame = gate.capture(&target, &CancelToken::new()).unwrap();
            if matches!(target, CaptureTarget::Window(_)) {
                assert_eq!((frame.width, frame.height), (60, 40));
            }
            let offset = (frame.width as usize * 15 + 15) * 4;
            assert_eq!(&frame.bgra[offset..offset + 4], &[0x56, 0x34, 0x12, 255]);
        }

        // An embedded client without an identity cannot inherit its host's permission.
        let other = X11::connect(Session::X11).unwrap();
        let child = other.conn.generate_id().unwrap();
        other
            .conn
            .create_window(
                0,
                child,
                w,
                0,
                0,
                20,
                20,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &CreateWindowAux::new(),
            )
            .unwrap()
            .check()
            .unwrap();
        other.conn.map_window(child).unwrap().check().unwrap();
        let target = CaptureTarget::Window(w.into());
        assert!(matches!(
            gate.capture(&target, &CancelToken::new()),
            Err(Error::ExclusionUnknown(_))
        ));
        gate.disable_assist();
        assert_eq!(
            gate.capture(&target, &CancelToken::new()),
            Err(Error::AssistOff)
        );
    }
}
