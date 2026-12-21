//! Every `<what> → <where>` disclosure line (Freefall X1–X5) is written here.
//! Lane C1 fills `lines()`. L0 returns none, so a fresh build names no recipient
//! it cannot yet send to.

use serde::Serialize;

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Feature {
    Voice,
    Commands,
    Guide,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct DisclosureLine {
    pub feature: Feature,
    pub what: String,
    #[serde(rename = "where")]
    pub where_: String,
    pub line: String,
}

pub fn lines() -> Vec<DisclosureLine> {
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l0_disclosure_is_empty() {
        assert!(lines().is_empty());
    }
}
