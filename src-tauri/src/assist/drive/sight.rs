//! Drive screenshot fallback seam (contract file).
pub fn frame_if_thin(
    _tree: &crate::os::a11y_tree::UiTree,
    _target: &crate::os::PermittedCapture,
) -> Option<crate::model_clients::PermittedScreenContext> {
    None
}
