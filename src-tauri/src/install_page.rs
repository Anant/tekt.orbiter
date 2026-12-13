//! The page a browser gets from `GET /` on the companion service: how to load Orbiter Link.
//!
//! `chrome://` and `about:` addresses cannot be links. A browser refuses to navigate to them from
//! a page, and the click fails with no error, so they are rendered as text with a copy button.

const RELEASE: &str = "https://github.com/Anant/tekt.orbiter/releases/latest";

struct Guide {
    name: &'static str,
    address: &'static str,
    then: &'static str,
    firefox: bool,
}

const GUIDES: &[Guide] = &[
    Guide {
        name: "Chrome",
        address: "chrome://extensions",
        then: "Turn on Developer mode, choose Load unpacked, and select the unzipped folder.",
        firefox: false,
    },
    Guide {
        name: "Edge",
        address: "edge://extensions",
        then: "Turn on Developer mode, choose Load unpacked, and select the unzipped folder.",
        firefox: false,
    },
    Guide {
        name: "Brave",
        address: "brave://extensions",
        then: "Turn on Developer mode, choose Load unpacked, and select the unzipped folder.",
        firefox: false,
    },
    Guide {
        name: "Vivaldi",
        address: "vivaldi://extensions",
        then: "Turn on Developer mode, choose Load unpacked, and select the unzipped folder.",
        firefox: false,
    },
    Guide {
        name: "Opera",
        address: "opera://extensions",
        then: "Turn on Developer mode, choose Load unpacked, and select the unzipped folder.",
        firefox: false,
    },
    Guide {
        name: "Firefox",
        address: "about:debugging#/runtime/this-firefox",
        then: "Choose Load Temporary Add-on and select Orbiter-Link-<version>.xpi, or the unzipped folder's manifest.json. Firefox drops a temporary add-on when it quits. An unsigned add-on is not kept.",
        firefox: true,
    },
];

/// Which of [`GUIDES`] this User-Agent is, if it is one we can name.
pub fn identify(agent: Option<&str>) -> Option<&'static str> {
    let agent = agent?;
    // Edge's token contains "Chrome", so it has to be recognised first. Opera and Vivaldi do too.
    let name = if agent.contains("Edg/") || agent.contains("Edg ") {
        "Edge"
    } else if agent.contains("OPR/") || agent.contains("Opera") {
        "Opera"
    } else if agent.contains("Vivaldi") {
        "Vivaldi"
    } else if agent.contains("Brave") {
        "Brave"
    } else if agent.contains("Firefox/") {
        "Firefox"
    } else if agent.contains("Chrome/") {
        "Chrome"
    } else {
        return None;
    };
    Some(name)
}

fn guide(name: &str) -> Option<&'static Guide> {
    GUIDES.iter().find(|guide| guide.name == name)
}

fn esc(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn address_block(guide: &Guide) -> String {
    let address = esc(guide.address);
    format!(
        "<p class=\"address\"><code>{address}</code> <button type=\"button\" data-copy=\"{address}\">Copy</button></p>\n<p>Paste that in the address bar. A link cannot open it.</p>\n<p>{}</p>",
        esc(guide.then)
    )
}

fn table() -> String {
    let rows: String = GUIDES
        .iter()
        .map(|guide| {
            format!(
                "<tr><td>{}</td><td><code>{}</code> <button type=\"button\" data-copy=\"{}\">Copy</button><br>{}</td></tr>",
                esc(guide.name),
                esc(guide.address),
                esc(guide.address),
                esc(guide.then)
            )
        })
        .collect();
    format!(
        "<table><thead><tr><th>Browser</th><th>Then</th></tr></thead><tbody>{rows}</tbody></table>"
    )
}

/// `paired` is whether this browser already completed pairing. The page never receives a token.
pub fn render(agent: Option<&str>, paired: bool) -> String {
    let named = identify(agent).and_then(guide);
    let (heading, first) = match named {
        Some(guide) => (
            format!("Install Orbiter Link in {}", esc(guide.name)),
            format!(
                "<p>You are reading this in {}.</p>\n{}",
                esc(guide.name),
                address_block(guide)
            ),
        ),
        None => (
            "Install Orbiter Link".to_string(),
            "<p>This browser was not recognised, so the steps for each one are below.</p>"
                .to_string(),
        ),
    };
    let pairing = if paired {
        "<p><strong>This browser is already paired with Orbiter.</strong> You can save a chat from Orbiter Link, or import the chats you already have.</p>"
    } else {
        "<h2>Pair it</h2><ol><li>In Orbiter, open Settings and choose Connect.</li><li>Choose Pair a browser.</li><li>In Orbiter Link, choose Allow Orbiter access, then Pair with Orbiter.</li></ol>"
    };
    let import = "<h2>Import the chats you already have</h2><ol><li>Open Orbiter Link.</li><li>Choose <strong>Import existing chats and projects</strong>.</li><li>In Orbiter, New chat says how many conversations are saved. Find lists them.</li></ol><p>If nothing is saved yet, New chat says <strong>0 saved conversations yet</strong>. Choose <strong>Start a new chat</strong> to pick a provider, or <strong>Import existing chats with Orbiter Link</strong> to open Settings, then Connect.</p>";
    let others = match named {
        Some(_) => format!("<h2>Other browsers</h2>{}", table()),
        None => table(),
    };
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Install Orbiter Link</title>
<style>
body{{margin:0;background:#10171c;color:#e8eeef;font:16px/1.55 'Segoe UI',sans-serif}}
main{{max-width:40rem;margin:0 auto;padding:2.5rem 1.25rem 4rem}}
h1{{font-size:1.7rem;margin:0 0 0.5rem}}
h2{{font-size:1.1rem;margin:1.8rem 0 0.4rem}}
a{{color:#9be6d5}}
code{{font:0.92rem ui-monospace,monospace;background:#18252b;padding:0.12rem 0.35rem;border-radius:4px}}
button{{margin-left:0.4rem;border:0;border-radius:6px;padding:0.25rem 0.6rem;background:#9be6d5;color:#18322b;font:inherit;cursor:pointer}}
table{{border-collapse:collapse;width:100%}}
td,th{{text-align:left;vertical-align:top;padding:0.45rem 0.6rem 0.45rem 0;border-bottom:1px solid #ffffff18}}
.muted{{color:#8d9da6}}
</style>
</head>
<body>
<main>
<p class="muted">Orbiter Link</p>
<h1>{heading}</h1>
<p>Orbiter does not install the extension for you, and it is not in a browser store yet.</p>
<ol>
<li><strong>Download.</strong> Open <a href="{release}">an Orbiter release</a> and save <code>Orbiter-Link-&lt;version&gt;.zip</code>. Firefox can use <code>Orbiter-Link-&lt;version&gt;.xpi</code> from that same release.</li>
<li><strong>Unzip</strong> it into a folder you keep. Chromium browsers load that folder, not the zip. A checkout of this repository can load <code>browser-extension/</code> instead.</li>
<li><strong>Load it</strong> in this browser. Paste the address below into the address bar. A link cannot open it.</li>
</ol>
{first}
{pairing}
{import}
{others}
<p class="muted">Orbiter stores titles and links. It does not read message content, and this page has no pairing token.</p>
</main>
<script>
document.querySelectorAll('[data-copy]').forEach(function (button) {{
  button.addEventListener('click', function () {{
    var text = button.getAttribute('data-copy') || '';
    var done = function () {{ button.textContent = 'Copied'; }};
    if (navigator.clipboard && navigator.clipboard.writeText) {{
      navigator.clipboard.writeText(text).then(done, function () {{ button.textContent = 'Select the address'; }});
    }} else {{
      button.textContent = 'Select the address';
    }}
  }});
}});
</script>
</body>
</html>
"#,
        heading = heading,
        release = RELEASE,
        first = first,
        pairing = pairing,
        import = import,
        others = others,
    )
}

/// A chromium extension and Firefox are paired under different labels.
pub fn matches_paired_label(agent: Option<&str>, label: &str) -> bool {
    match identify(agent).and_then(guide) {
        // LibreWolf and Waterfox still look like Firefox in the user agent. A
        // reported Chromium fork still looks like Chrome. The page only needs
        // to know this machine already paired a browser of that family.
        Some(guide) if guide.firefox => {
            matches!(label, "Firefox" | "LibreWolf" | "Waterfox")
        }
        Some(_) => matches!(
            label,
            "Chrome or Edge"
                | "Chrome"
                | "Edge"
                | "Brave"
                | "Arc"
                | "Opera"
                | "Vivaldi"
                | "Chromium"
        ),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chrome_and_firefox_each_lead_with_their_own_address_as_text() {
        let chrome = render(Some("Mozilla/5.0 Chrome/120.0.0.0 Safari/537.36"), false);
        let firefox = render(Some("Mozilla/5.0 Firefox/128.0"), false);
        assert!(
            chrome.find("Install Orbiter Link in Chrome").unwrap()
                < chrome.find("Other browsers").unwrap()
        );
        assert!(chrome.contains("<code>chrome://extensions</code>"));
        assert!(!chrome.contains("href=\"chrome://"));
        assert!(firefox.contains("<code>about:debugging#/runtime/this-firefox</code>"));
        assert!(!firefox.contains("href=\"about:"));
        assert!(chrome.contains(RELEASE));
        assert!(firefox.contains("manifest.json"));
    }

    #[test]
    fn an_unrecognised_browser_gets_the_whole_table() {
        let page = render(Some("SomeNewBrowser/1.0"), false);
        assert!(page.contains("was not recognised"));
        for guide in GUIDES {
            assert!(page.contains(guide.address), "{}", guide.name);
        }
    }

    #[test]
    fn edge_is_not_called_chrome_and_a_paired_browser_is_told_it_is_done() {
        let edge = render(
            Some("Mozilla/5.0 Chrome/120.0.0.0 Safari/537.36 Edg/120.0.0.0"),
            true,
        );
        assert!(edge.contains("Install Orbiter Link in Edge"));
        assert!(edge.contains("already paired"));
        assert!(!edge.contains("Choose Pair a browser"));
        assert!(matches_paired_label(
            Some("Mozilla/5.0 Chrome/120.0.0.0"),
            "Chrome or Edge"
        ));
        assert!(matches_paired_label(
            Some("Mozilla/5.0 Chrome/120.0.0.0 Safari/537.36"),
            "Brave"
        ));
        assert!(!matches_paired_label(
            Some("Mozilla/5.0 Firefox/128.0"),
            "Chrome or Edge"
        ));
        assert!(!matches_paired_label(
            Some("Mozilla/5.0 Chrome/120.0.0.0"),
            "Firefox"
        ));
    }

    #[test]
    fn the_page_says_what_to_download_how_to_load_it_and_what_to_click_next() {
        let chrome = render(Some("Mozilla/5.0 Chrome/120.0.0.0 Safari/537.36"), false);
        assert!(chrome.contains("<strong>Download.</strong>"));
        assert!(chrome.contains("Orbiter-Link-&lt;version&gt;.zip"));
        assert!(chrome.contains("<strong>Unzip</strong>"));
        assert!(chrome.contains("Load unpacked"));
        assert!(chrome.contains("Paste the address below"));
        assert!(chrome.contains("Choose Pair a browser."));
        assert!(chrome.contains("Pair with Orbiter"));
        assert!(chrome.contains("Import existing chats and projects"));
        assert!(chrome.contains("0 saved conversations yet"));
        assert!(!chrome.contains("href=\"chrome://"));
        let firefox = render(Some("Mozilla/5.0 Firefox/128.0"), false);
        assert!(firefox.contains("Import existing chats and projects"));
        assert!(firefox.contains("manifest.json"));
        assert!(!firefox.contains("href=\"about:"));
        let paired = render(
            Some("Mozilla/5.0 Chrome/120.0.0.0 Safari/537.36 Edg/120.0.0.0"),
            true,
        );
        assert!(paired.contains("already paired"));
        assert!(paired.contains("Import existing chats and projects"));
        assert!(!paired.contains("Choose Pair a browser"));
        assert!(!paired.to_lowercase().contains("token="));
    }

    #[test]
    fn the_page_carries_no_token() {
        let sentinel = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let page = render(Some("Mozilla/5.0 Chrome/120.0.0.0"), false);
        assert!(!page.contains(sentinel));
        assert!(!page.contains("Bearer"));
        assert!(!page.to_lowercase().contains("token="));
    }
}
