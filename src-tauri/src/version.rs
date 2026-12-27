//! Ordering the updater plugin uses. tauri-plugin-updater 2.14 compares with the `semver` crate
//! and strips one leading `v`. These tests pin that order, including prereleases and a dev follow.

use semver::Version;

fn version(raw: &str) -> Version {
    Version::parse(raw.trim().trim_start_matches('v')).unwrap_or_else(|error| {
        panic!("Not a version: {raw} ({error})");
    })
}

fn cmp(left: &str, right: &str) -> i32 {
    match version(left).cmp(&version(right)) {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}

#[test]
fn prerelease_and_tag_order_matches_the_updater() {
    assert!(cmp("0.3.0-alpha.10", "0.3.0-alpha.9") > 0);
    assert!(cmp("0.3.0-alpha.10", "0.3.0-alpha.2") > 0);
    assert!(cmp("0.3.0", "0.3.0-alpha.10") > 0);
    assert_eq!(cmp("0.3.0-alpha.3", "0.3.0-alpha.3"), 0);
    assert_eq!(cmp("v0.3.0-alpha.4", "0.3.0-alpha.4"), 0);
    // The plugin offers an update with `release.version > current` (semver's total
    // order), so build metadata participates. Spec precedence ignores it.
    assert_eq!(
        version("0.3.0-alpha.4+9").cmp_precedence(&version("0.3.0-alpha.4+1")),
        std::cmp::Ordering::Equal
    );
    assert!(cmp("0.3.0-alpha.4+9", "0.3.0-alpha.4+1") > 0);

    for n in 1..21 {
        let installed = format!("0.3.0-alpha.{n}");
        let next = format!("0.3.0-alpha.{}", n + 1);
        assert!(
            cmp(&next, &installed) > 0,
            "{next} should be newer than {installed}"
        );
        assert!(
            cmp("0.3.0", &installed) > 0,
            "0.3.0 should be newer than {installed}"
        );
    }

    let shuffled = [
        "0.4.0",
        "0.3.0-alpha.10",
        "0.3.0",
        "0.3.1-alpha.1",
        "0.3.0-rc.1",
        "0.3.0-alpha.2",
        "0.3.0-beta.1",
        "0.3.0-alpha.1",
        "0.2.9",
    ];
    let mut sorted = shuffled.to_vec();
    sorted.sort_by(|left, right| version(left).cmp(&version(right)));
    assert_eq!(
        sorted,
        vec![
            "0.2.9",
            "0.3.0-alpha.1",
            "0.3.0-alpha.2",
            "0.3.0-alpha.10",
            "0.3.0-beta.1",
            "0.3.0-rc.1",
            "0.3.0",
            "0.3.1-alpha.1",
            "0.4.0",
        ]
    );

    // A dev build follows the latest tag: newer than that tag, older than the next tag and stable.
    assert!(cmp("0.3.0-alpha.6.dev", "0.3.0-alpha.6") > 0);
    assert!(cmp("0.3.0-alpha.7", "0.3.0-alpha.6.dev") > 0);
    assert!(cmp("0.3.0", "0.3.0-alpha.6.dev") > 0);
    assert!(cmp("0.3.0-alpha.6", "0.3.0-alpha.3") > 0);

    // A rolling dev prerelease is monotonic, newer than the alphas of the same core, older than stable.
    assert!(cmp("0.3.0-dev.10", "0.3.0-dev.9") > 0);
    assert!(cmp("0.3.0-dev.2", "0.3.0-dev.1") > 0);
    assert!(cmp("0.3.0-dev.1", "0.3.0-alpha.6") > 0);
    assert!(cmp("0.3.0", "0.3.0-dev.99") > 0);
}
