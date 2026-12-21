//! Hosted OpenAI `gpt-transcribe`. Lane C3 implements the call with the user's
//! own key from the OS keychain. Env vars are never read. L0 does not send audio.

use super::{HostedStt, UnconfiguredHostedStt};

pub fn hosted() -> UnconfiguredHostedStt {
    UnconfiguredHostedStt
}

pub fn test_call() -> Result<(), String> {
    hosted().test_call()
}
