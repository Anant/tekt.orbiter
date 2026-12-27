//! Field identity for dictation binding. Browser DOM fields share one native HWND, so the UI
//! Automation runtime id is what actually moves when the caret tabs to another box on the page.
//! Classic Win32 `Edit` controls keep their HWND as identity when UIA cannot name them.
//! Anything else that cannot be named is refused.

use crate::os::InsertError;

/// FNV-1a over the little-endian runtime-id ints. `0` is reserved for "no UIA identity".
pub fn hash_runtime_id(ids: &[i32]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for id in ids {
        for byte in id.to_le_bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    if hash == 0 {
        1
    } else {
        hash
    }
}

/// The `element` value to store on `FocusTarget`. `Ok(0)` means a classic Win32 edit whose
/// native control HWND is identity enough. `Err` means the focused field could not be named.
pub fn element_identity(
    runtime_id: Option<&[i32]>,
    native_control: u64,
    classic_edit: bool,
) -> Result<u64, InsertError> {
    if let Some(ids) = runtime_id {
        if !ids.is_empty() {
            return Ok(hash_runtime_id(ids));
        }
    }
    if classic_edit && native_control != 0 {
        return Ok(0);
    }
    Err(InsertError::Refused(
        "the focused field could not be identified".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_runtime_ids_hash_apart() {
        let a = hash_runtime_id(&[1, 2, 3]);
        let b = hash_runtime_id(&[1, 2, 4]);
        assert_ne!(a, 0);
        assert_ne!(b, 0);
        assert_ne!(a, b);
        assert_eq!(a, hash_runtime_id(&[1, 2, 3]));
    }

    #[test]
    fn uia_identity_wins_over_a_shared_native_hwnd() {
        let first = element_identity(Some(&[7, 1]), 50, false).unwrap();
        let second = element_identity(Some(&[7, 2]), 50, false).unwrap();
        assert_ne!(first, second);
    }

    #[test]
    fn a_classic_edit_may_use_its_hwnd_when_uia_cannot_name_it() {
        assert_eq!(element_identity(None, 50, true).unwrap(), 0);
        assert_eq!(element_identity(Some(&[]), 50, true).unwrap(), 0);
    }

    #[test]
    fn an_unnamed_non_edit_field_is_refused() {
        assert!(matches!(
            element_identity(None, 50, false),
            Err(InsertError::Refused(_))
        ));
        assert!(matches!(
            element_identity(None, 0, true),
            Err(InsertError::Refused(_))
        ));
    }
}
