//! Local sherpa-onnx adapter. Lane C2 implements `voice::Transcriber` here.
//! `stt-local` is the cargo feature; the crate itself is not linked in L0.

pub fn feature_enabled() -> bool {
    cfg!(feature = "stt-local")
}
