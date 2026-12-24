//! The Win32 half of Windows capture: reads windows, monitors and processes, and takes one frame
//! with Windows Graphics Capture through a D3D11 staging readback. Every decision about what those
//! values mean is in `capture.rs`; consent and exclusions are in `os::capture`.
//!
//! One capture session per frame, closed straight after: nothing is cached between grabs, so a
//! failure can never be answered with an older frame, and Windows' yellow capture border shows
//! only while a frame is being taken.
//!
//! Portions adapted from Freefall, clients/windows/src/win/capture.rs (`D3d`, `Stream`, monitor
//! enumeration) and clients/windows/src/win/probe.rs (window and process reads), at commit 67d3757
//! of https://github.com/walidboulanouar/freefall.
//! Copyright (c) 2026 Freefall contributors. MIT License; the full text is in
//! THIRD_PARTY_LICENSES/freefall-MIT.txt. Changed for Orbiter: the device is made on the GPU that
//! drives the target's monitor (dual-GPU laptops), frames stay BGRA in memory instead of JPEG,
//! sessions are per frame, and Private-mode compositing is not used.

use std::ffi::c_void;
use std::time::Duration;

use windows::core::{Interface, BOOL, PWSTR};
use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Wdk::System::SystemServices::RtlGetVersion;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HMODULE, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D,
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE,
    D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter, IDXGIAdapter1, IDXGIDevice, IDXGIFactory1,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, HDC, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, OpenInputDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_SWITCHDESKTOP,
};
use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetWindowLongW, GetWindowRect, GetWindowTextLengthW,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, GWL_EXSTYLE,
    MONITORINFOF_PRIMARY,
};

use super::capture::{self as decide, RawWindow};
use crate::os::capture::{first_frame, AppIdentity, CaptureSource};
use crate::os::{CaptureError, CaptureFrame, CaptureTarget, PermittedCapture};
use crate::session::CancelToken;

const FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;
const FIRST_FRAME_WAIT: Duration = Duration::from_secs(2);

fn win_err<'a>(
    step: &'static str,
    adapter: Option<&'a str>,
) -> impl Fn(windows::core::Error) -> CaptureError + 'a {
    move |e| decide::map_hresult(step, e.code().0, &e.message(), adapter)
}

fn hwnd(raw: u64) -> HWND {
    HWND(raw as usize as *mut c_void)
}

// ---------------------------------------------------------------------------------------------
// Reads

fn build_number() -> Option<u32> {
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: a sized out struct. RtlGetVersion, unlike GetVersionEx, is not shimmed by the manifest.
    unsafe { RtlGetVersion(&mut info) }
        .is_ok()
        .then_some(info.dwBuildNumber)
}

fn session_id() -> Option<u32> {
    let mut session = 0u32;
    // SAFETY: a plain out-parameter call on this process's own id.
    unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) }
        .ok()
        .map(|_| session)
}

fn desktop_locked() -> bool {
    // SAFETY: the handle, when one comes back, is closed straight away. While the secure desktop
    // (lock screen, UAC) is up this process cannot open the input desktop.
    match unsafe { OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_SWITCHDESKTOP) } {
        Ok(desk) => {
            let _ = unsafe { CloseDesktop(desk) };
            false
        }
        Err(_) => true,
    }
}

struct Process(HANDLE);

impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: the handle came from OpenProcess and is closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Executable file name of a process. `None` when it cannot be opened: protected processes refuse
/// even limited query access, and that window then makes the exclusion check refuse.
fn image_name(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    // SAFETY: query-only access; the handle is owned by Process.
    let p = Process(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?);
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: buf holds len u16s; len is updated to the written length.
    unsafe {
        QueryFullProcessImageNameW(p.0, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
    }
    .ok()?;
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    path.rsplit(['\\', '/'])
        .next()
        .map(str::to_string)
        .filter(|n| !n.is_empty())
}

fn pid_of(h: HWND) -> u32 {
    let mut pid = 0u32;
    // SAFETY: valid out pointer; an invalid hwnd yields pid 0, which is then unnamed and refused.
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}

unsafe extern "system" fn collect(h: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: lparam is the &mut Vec<HWND> passed below, alive for the enumeration.
    let out = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
    out.push(h);
    BOOL(1)
}

fn child_pids(h: HWND) -> Vec<u32> {
    let mut children: Vec<HWND> = Vec::new();
    // SAFETY: the callback only pushes into `children`, which outlives the call. EnumChildWindows
    // returns FALSE both for "no children" and for errors, so its result says nothing.
    let _ = unsafe {
        EnumChildWindows(
            Some(h),
            Some(collect),
            LPARAM(&mut children as *mut Vec<HWND> as isize),
        )
    };
    children.into_iter().map(pid_of).collect()
}

fn raw_window(h: HWND) -> RawWindow {
    // SAFETY: read-only queries on a window handle; a stale handle fails harmlessly.
    unsafe {
        let mut cloaked = 0u32;
        let cloaked =
            DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut c_void, 4)
                .is_ok()
                && cloaked != 0;
        let mut r = RECT::default();
        if DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut r as *mut RECT as *mut c_void,
            size_of::<RECT>() as u32,
        )
        .is_err()
        {
            let _ = GetWindowRect(h, &mut r);
        }
        RawWindow {
            hwnd: h.0 as usize as u64,
            pid: pid_of(h),
            visible: IsWindowVisible(h).as_bool(),
            cloaked,
            iconic: IsIconic(h).as_bool(),
            bounds: [r.left, r.top, r.right, r.bottom],
            child_pids: child_pids(h),
            app_window: decide::is_app_window(
                GetWindowTextLengthW(h) > 0,
                GetWindowLongW(h, GWL_EXSTYLE) as u32,
            ),
        }
    }
}

fn raw_windows() -> Result<Vec<RawWindow>, CaptureError> {
    let mut hwnds: Vec<HWND> = Vec::new();
    // SAFETY: the callback only pushes into `hwnds`, which outlives the call.
    unsafe { EnumWindows(Some(collect), LPARAM(&mut hwnds as *mut Vec<HWND> as isize)) }.map_err(
        |e| CaptureError::ExclusionUnknown(format!("EnumWindows failed: {}", e.message())),
    )?;
    Ok(hwnds.into_iter().map(raw_window).collect())
}

/// Reads window positions and process names only. No capture API is touched and no title is read.
pub fn front_window() -> Result<Option<PermittedCapture>, CaptureError> {
    Ok(decide::front_window(
        &raw_windows()?,
        std::process::id(),
        &image_name,
    ))
}

unsafe extern "system" fn collect_monitor(
    m: HMONITOR,
    _: HDC,
    _: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    // SAFETY: lparam is the &mut Vec passed by `monitors`.
    let out = unsafe { &mut *(lparam.0 as *mut Vec<(HMONITOR, bool, [i32; 4])>) };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: a monitor handle from the enumeration and a sized struct.
    if unsafe { GetMonitorInfoW(m, &mut info) }.as_bool() {
        let r = info.rcMonitor;
        out.push((
            m,
            info.dwFlags & MONITORINFOF_PRIMARY != 0,
            [r.left, r.top, r.right, r.bottom],
        ));
    }
    BOOL(1)
}

fn monitors() -> Vec<(HMONITOR, [i32; 4])> {
    let mut found = Vec::new();
    // SAFETY: the callback only pushes into `found`, which outlives the call.
    let _ = unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(collect_monitor),
            LPARAM(&mut found as *mut _ as isize),
        )
    };
    decide::order_monitors(found)
}

fn monitor(display: u32) -> Result<(HMONITOR, [i32; 4]), CaptureError> {
    monitors()
        .get(display as usize)
        .copied()
        .ok_or(CaptureError::TargetGone)
}

fn live_window(raw: u64) -> Result<HWND, CaptureError> {
    let h = hwnd(raw);
    // SAFETY: IsWindow accepts any value.
    if raw == 0 || !unsafe { IsWindow(Some(h)) }.as_bool() {
        return Err(CaptureError::TargetGone);
    }
    Ok(h)
}

// ---------------------------------------------------------------------------------------------
// D3D11 on the right GPU

struct D3d {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    winrt: IDirect3DDevice,
    /// The adapter's own name, for errors.
    adapter: Option<String>,
}

/// The DXGI adapter with an output on `monitor`. On a hybrid laptop the default adapter is often
/// the discrete GPU while the panel hangs off the integrated one; WGC then fails or hands back
/// empty frames, so the device is made where the display actually is.
fn adapter_for(monitor: HMONITOR) -> Option<(IDXGIAdapter1, String)> {
    // SAFETY: plain factory and enumeration calls; every interface is reference counted.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        for i in 0.. {
            let adapter = factory.EnumAdapters1(i).ok()?;
            for j in 0.. {
                let Ok(output) = adapter.EnumOutputs(j) else {
                    break;
                };
                if output.GetDesc().is_ok_and(|d| d.Monitor == monitor) {
                    let name = adapter
                        .GetDesc1()
                        .map(|d| {
                            let n = d
                                .Description
                                .iter()
                                .position(|c| *c == 0)
                                .unwrap_or(d.Description.len());
                            String::from_utf16_lossy(&d.Description[..n])
                        })
                        .unwrap_or_default();
                    return Some((adapter, name));
                }
            }
        }
        None
    }
}

impl D3d {
    fn on(monitor: HMONITOR) -> Result<D3d, CaptureError> {
        let found = adapter_for(monitor);
        let (adapter, name): (Option<IDXGIAdapter>, Option<String>) = match &found {
            Some((a, n)) => (a.cast().ok(), Some(n.clone())),
            None => (None, None),
        };
        // A specific adapter needs DRIVER_TYPE_UNKNOWN; without one, the default hardware device.
        let driver: D3D_DRIVER_TYPE = if adapter.is_some() {
            D3D_DRIVER_TYPE_UNKNOWN
        } else {
            D3D_DRIVER_TYPE_HARDWARE
        };
        let mut device: Option<ID3D11Device> = None;
        let mut context: Option<ID3D11DeviceContext> = None;
        let name_ref = name.as_deref();
        // SAFETY: out pointers are valid for the call.
        unsafe {
            D3D11CreateDevice(
                adapter.as_ref(),
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        }
        .map_err(win_err("D3D11 device", name_ref))?;
        let no =
            |what: &str| CaptureError::Backend(format!("D3D11CreateDevice returned no {what}"));
        let device = device.ok_or_else(|| no("device"))?;
        let context = context.ok_or_else(|| no("context"))?;
        // The frame pool is free-threaded: Windows uses this device from its capture thread while
        // this one copies and maps on the immediate context, which is not thread-safe on its own.
        let guard: ID3D11Multithread = context
            .cast()
            .map_err(win_err("D3D11 multithread", name_ref))?;
        // SAFETY: a valid context; the call only sets a flag.
        let _ = unsafe { guard.SetMultithreadProtected(true) };
        let dxgi: IDXGIDevice = device.cast().map_err(win_err("DXGI device", name_ref))?;
        // SAFETY: a valid DXGI device.
        let winrt: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }
            .and_then(|i| i.cast())
            .map_err(win_err("WinRT device", name_ref))?;
        Ok(D3d {
            device,
            context,
            winrt,
            adapter: name,
        })
    }

    fn read(
        &self,
        texture: &ID3D11Texture2D,
        width: u32,
        height: u32,
    ) -> Result<CaptureFrame, CaptureError> {
        let adapter = self.adapter.as_deref();
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: valid out pointers; the staging texture is created, copied, mapped and unmapped
        // on this thread, and read only while mapped.
        unsafe {
            texture.GetDesc(&mut desc);
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            desc.MiscFlags = 0;
            let mut staging: Option<ID3D11Texture2D> = None;
            self.device
                .CreateTexture2D(&desc, None, Some(&mut staging))
                .map_err(win_err("staging texture", adapter))?;
            let staging =
                staging.ok_or_else(|| CaptureError::Backend("no staging texture".into()))?;
            self.context.CopyResource(&staging, texture);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .map_err(win_err("map", adapter))?;
            let w = width.min(desc.Width);
            let h = height.min(desc.Height);
            let pitch = mapped.RowPitch as usize;
            // D3D11 guarantees `pitch` bytes per row except the last, which may end right after
            // its pixels: never claim more than that.
            let frame = if mapped.pData.is_null() || w == 0 || h == 0 || pitch < w as usize * 4 {
                Err(CaptureError::NoFrame("short texture readback".into()))
            } else {
                let len = pitch * (h as usize - 1) + w as usize * 4;
                let bytes = std::slice::from_raw_parts(mapped.pData as *const u8, len);
                decide::read_rows(w, h, pitch, bytes, adapter)
            };
            self.context.Unmap(&staging, 0);
            frame
        }
    }
}

/// Opens a session on `item`, waits for the first frame with pixels, reads it back and closes the
/// session. `Ok(None)` when no frame came before the deadline. A stop closes it at once.
fn one_frame(
    d3d: &D3d,
    item: &GraphicsCaptureItem,
    cancel: &CancelToken,
) -> Result<Option<CaptureFrame>, CaptureError> {
    let adapter = d3d.adapter.as_deref();
    let size = item.Size().map_err(win_err("item size", adapter))?;
    if size.Width <= 0 || size.Height <= 0 {
        return Ok(None);
    }
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&d3d.winrt, FORMAT, 1, size)
        .map_err(win_err("frame pool", adapter))?;
    let session = pool
        .CreateCaptureSession(item)
        .map_err(win_err("session", adapter))?;
    // Windows 10 2004 and later; earlier builds include the pointer, which is harmless.
    let _ = session.SetIsCursorCaptureEnabled(false);
    let result = (|| {
        session.StartCapture().map_err(win_err("start", adapter))?;
        first_frame(FIRST_FRAME_WAIT, cancel, || {
            if let Ok(f) = pool.TryGetNextFrame() {
                let content = f.ContentSize().map_err(win_err("content size", adapter))?;
                // A minimized or mid-resize window sends an empty frame: wait for a real one.
                if content.Width > 0 && content.Height > 0 {
                    let surface = f.Surface().map_err(win_err("surface", adapter))?;
                    let access: IDirect3DDxgiInterfaceAccess =
                        surface.cast().map_err(win_err("surface access", adapter))?;
                    // SAFETY: the surface wraps a D3D11 texture on our device.
                    let texture: ID3D11Texture2D =
                        unsafe { access.GetInterface() }.map_err(win_err("texture", adapter))?;
                    let frame = d3d.read(&texture, content.Width as u32, content.Height as u32);
                    let _ = f.Close();
                    return frame.map(Some);
                }
                let _ = f.Close();
            }
            Ok(None)
        })
    })();
    let _ = session.Close();
    let _ = pool.Close();
    result
}

// ---------------------------------------------------------------------------------------------

pub struct WgcSource {
    build: u32,
}

impl WgcSource {
    /// Checks that WGC can run here. Called only from `AssistCapture::enable_assist`. An unpackaged
    /// desktop app gets no consent dialog from Windows for WGC; the system's own yellow border
    /// around what is captured is the OS indicator.
    pub fn open() -> Result<WgcSource, CaptureError> {
        // SAFETY: joins (or finds) this thread's COM apartment. An STA already set up by the
        // webview answers RPC_E_CHANGED_MODE, and WinRT works from it too.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let build = build_number();
        let supported = GraphicsCaptureSession::IsSupported()
            .map_err(|e| format!("{} ({:#010x})", e.message(), e.code().0 as u32));
        if let Some(why) = decide::wgc_unavailable(session_id(), build, supported) {
            return Err(why);
        }
        Ok(WgcSource {
            build: build.unwrap_or(decide::WGC_MIN_BUILD),
        })
    }

    fn interop() -> Result<IGraphicsCaptureItemInterop, CaptureError> {
        windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
            .map_err(win_err("interop", None))
    }
}

impl CaptureSource for WgcSource {
    fn owners(&mut self, target: &CaptureTarget) -> Result<Vec<AppIdentity>, CaptureError> {
        match *target {
            CaptureTarget::Window(raw) => Ok(decide::window_owners(
                &raw_window(live_window(raw)?),
                &image_name,
            )),
            CaptureTarget::Display(i) => {
                let (_, rect) = monitor(i)?;
                Ok(decide::display_owners(&raw_windows()?, rect, &image_name))
            }
        }
    }

    fn grab(
        &mut self,
        target: &CaptureTarget,
        cancel: &CancelToken,
    ) -> Result<CaptureFrame, CaptureError> {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let interop = Self::interop()?;
        let (item, on, window) = match *target {
            CaptureTarget::Window(raw) => {
                let h = live_window(raw)?;
                // SAFETY: a live top-level window handle.
                let item: GraphicsCaptureItem =
                    unsafe { interop.CreateForWindow(h) }.map_err(win_err("window item", None))?;
                // SAFETY: any window handle.
                (
                    item,
                    unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) },
                    Some(h),
                )
            }
            CaptureTarget::Display(i) => {
                let (m, _) = monitor(i)?;
                // SAFETY: a monitor handle from EnumDisplayMonitors.
                let item: GraphicsCaptureItem = unsafe { interop.CreateForMonitor(m) }
                    .map_err(win_err("monitor item", None))?;
                (item, m, None)
            }
        };
        let d3d = D3d::on(on)?;
        match one_frame(&d3d, &item, cancel)? {
            Some(frame) => Ok(frame),
            None => {
                // SAFETY: any window handle.
                let iconic = window.is_some_and(|h| unsafe { IsIconic(h) }.as_bool());
                Err(decide::no_frame(self.build, iconic, desktop_locked()))
            }
        }
    }
}
