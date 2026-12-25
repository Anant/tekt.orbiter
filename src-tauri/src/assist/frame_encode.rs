//! In-memory BGRA-to-PNG encoding for Phase 1B multimodal Guide context (#226).
//!
//! Kept in its own file so nothing that touches `CaptureFrame` touches disk, serde,
//! logging or Tauri (enforced by `os::tests::capture_frames_never_reach_disk_or_logs`).

use crate::model_clients::{ImageMediaType, PermittedScreenContext};
use crate::os::{Capture, CaptureError, CaptureFrame, PermittedCapture};
use crate::session::CancelToken;
use base64::Engine;

/// Encodes one validated BGRA `CaptureFrame` as an in-memory PNG. Never writes to disk.
pub fn encode_png(frame: &CaptureFrame) -> Result<Vec<u8>, CaptureError> {
    let expected = (frame.width as usize)
        .checked_mul(frame.height as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| CaptureError::NoFrame("frame dimensions overflowed".into()))?;
    if frame.width == 0 || frame.height == 0 || frame.bgra.len() != expected {
        return Err(CaptureError::NoFrame(format!(
            "malformed frame: {}x{} with {} bytes",
            frame.width,
            frame.height,
            frame.bgra.len()
        )));
    }

    let mut rgba = Vec::with_capacity(frame.bgra.len());
    for px in frame.bgra.chunks_exact(4) {
        rgba.push(px[2]);
        rgba.push(px[1]);
        rgba.push(px[0]);
        rgba.push(px[3]);
    }

    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, frame.width, frame.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| CaptureError::Backend(format!("PNG header failed: {e}")))?;
        writer
            .write_image_data(&rgba)
            .map_err(|e| CaptureError::Backend(format!("PNG encode failed: {e}")))?;
    }
    Ok(out)
}

/// Encodes one validated BGRA `CaptureFrame` as a base64 PNG string in memory.
pub fn encode_png_base64(frame: &CaptureFrame) -> Result<String, CaptureError> {
    let bytes = encode_png(frame)?;
    Ok(base64::engine::general_purpose::STANDARD.encode(&bytes))
}

/// Captures one permitted frame in memory and wraps it as a [`PermittedScreenContext`].
///
/// The frame never touches disk, serde, or logs; its dimensions must match `permitted` so
/// model coordinates align with `GuideOverlay` bounds.
pub fn capture_to_screen_context(
    capture: &mut dyn Capture,
    permitted: &PermittedCapture,
    cancel: &CancelToken,
) -> Result<PermittedScreenContext, CaptureError> {
    let frame = capture.capture(&permitted.target, cancel)?;
    if frame.width != permitted.width || frame.height != permitted.height {
        return Err(CaptureError::NoFrame(format!(
            "captured frame {}x{} does not match permitted bounds {}x{}",
            frame.width, frame.height, permitted.width, permitted.height
        )));
    }
    let data_base64 = encode_png_base64(&frame)?;
    PermittedScreenContext::new(permitted.clone(), ImageMediaType::Png, data_base64)
        .map_err(|e| CaptureError::NoFrame(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_bgra_frame_to_valid_png_with_swapped_channels() {
        // 2x1 BGRA: pixel 0 = (B=10, G=20, R=30, A=255), pixel 1 = (B=40, G=50, R=60, A=128)
        let frame = CaptureFrame {
            width: 2,
            height: 1,
            bgra: vec![10, 20, 30, 255, 40, 50, 60, 128],
        };
        let bytes = encode_png(&frame).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");

        let decoder = png::Decoder::new(std::io::Cursor::new(&bytes));
        let mut reader = decoder.read_info().unwrap();
        let info = reader.info();
        assert_eq!((info.width, info.height), (2, 1));
        let row = reader.next_row().unwrap().unwrap();
        assert_eq!(row.data(), &[30, 20, 10, 255, 60, 50, 40, 128]);
    }

    #[test]
    fn rejects_empty_or_mismatched_frames() {
        let bad_dims = CaptureFrame {
            width: 0,
            height: 1,
            bgra: vec![],
        };
        assert!(matches!(
            encode_png(&bad_dims),
            Err(CaptureError::NoFrame(_))
        ));

        let bad_len = CaptureFrame {
            width: 2,
            height: 2,
            bgra: vec![0; 8],
        };
        assert!(matches!(
            encode_png(&bad_len),
            Err(CaptureError::NoFrame(_))
        ));
    }
}
