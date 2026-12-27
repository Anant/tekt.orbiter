"""Generate a demo workspace with the same SHAPE as a real one, and none of its content.

The counts match a real import (437 Claude chats, 618 ChatGPT chats, 21 Claude projects,
5 ChatGPT projects = 1081 entries) so the screenshots show honestly how the app behaves when
it is full. The titles are synthetic: README images are published, and what Orbiter stores is
exactly the titles of someone's conversations.
"""
import json, random

SUBJECTS = [
    "Tauri transparent windows", "Rust ownership", "SQLite WAL mode", "React Suspense",
    "Three.js instancing", "pgvector similarity", "MV3 service workers", "CSS container queries",
    "Postgres row level security", "WebGL context loss", "Vite chunk splitting", "cargo workspaces",
    "HiDPI scale factors", "X11 window hints", "AppImage packaging", "code signing on macOS",
    "GitHub Actions matrices", "cursor pagination", "constant time comparison", "tokio tasks",
    "serde untagged enums", "IndexedDB storage", "Snappy framing", "Web Share Target",
    "service discovery on loopback", "global shortcuts", "tray menus", "drag regions",
    "reduced motion", "focus trapping", "colour contrast", "prefers-color-scheme",
    "SQLite migrations", "versioned backups", "tombstones and deletes", "last write wins",
    "QR pairing flows", "device credentials", "token rotation", "CORS preflights",
]
FORMS = [
    "{s}", "{s} questions", "Debugging {s}", "{s} — first pass", "Notes on {s}",
    "Why does {s} fail?", "Rewriting {s}", "{s} in practice", "Reviewing {s}",
    "{s}: what I got wrong", "Planning {s}", "Shipping {s}", "{s} edge cases",
]
PROJECT_NAMES = [
    "Orbit widget", "Companion service", "Browser extension", "History import", "Robot genome",
    "Release pipeline", "Shared workspaces", "Mobile client", "Design system", "Storage rewrite",
    "Provider adapters", "Accessibility pass", "Packaging", "Telemetry-free analytics",
    "Docs and onboarding", "Security review", "Performance budget", "Icon set",
    "Pairing flow", "Backup format", "Search ranking", "Deployment modes",
    "Vector search spike", "Changelog automation", "Issue triage", "Fleet experiments",
]
NOTES = [
    "", "", "", "picked this back up after the rewrite", "the answer was in the second half",
    "worth re-reading before the next pass", "superseded by the newer thread", "",
    "keep for the benchmark numbers", "", "started from the failing test",
]


def build(seed: int = 7) -> dict:
    rng = random.Random(seed)
    items, used = [], set()

    def title() -> str:
        for _ in range(200):
            t = rng.choice(FORMS).format(s=rng.choice(SUBJECTS))
            if t not in used:
                used.add(t)
                return t
        return f"{rng.choice(SUBJECTS)} {rng.randrange(10**4)}"

    now = 1761200000000
    projects = []
    for i, name in enumerate(PROJECT_NAMES[:21]):
        pid = f"claude-project-demo{i:04d}"
        projects.append((pid, "claude"))
        items.append({"id": pid, "type": "project", "title": name, "provider": "claude",
                      "url": f"https://claude.ai/project/demo{i:04d}", "folder": "", "note": "",
                      "pinned": i < 2, "updated": now - i * 86400000})
    for i, name in enumerate(["Writing assistant", "Research sweeps", "Interview prep",
                              "Travel planning", "Reading list"]):
        pid = f"chatgpt-g-p-demo{i:04d}"
        projects.append((pid, "chatgpt"))
        items.append({"id": pid, "type": "project", "title": name, "provider": "chatgpt",
                      "url": f"https://chatgpt.com/g/g-p-demo{i:04d}", "folder": "", "note": "",
                      "pinned": False, "updated": now - (i + 21) * 86400000})

    def chats(count: int, provider: str, prefix: str, url: str):
        pool = [p for p, who in projects if who == provider]
        for i in range(count):
            linked = rng.random() < 0.42
            items.append({
                "id": f"{prefix}{i:05d}", "type": "chat", "title": title(), "provider": provider,
                "url": url.format(i=i), "folder": "", "note": rng.choice(NOTES),
                "pinned": i < 2, "updated": now - rng.randrange(400) * 3600000,
                "projectId": rng.choice(pool) if linked and pool else "",
            })

    chats(437, "claude", "claude-chat-demo", "https://claude.ai/chat/demo{i:05d}")
    chats(618, "chatgpt", "chatgpt-demo", "https://chatgpt.com/c/demo{i:05d}")
    return {"items": items, "settings": {"grok": False, "compact": False, "robot": True}}


def readme_build() -> dict:
    """A short synthetic workspace for the current-screen shots.

    Titles only, and the same shape the app stores: Claude, ChatGPT and Grok chats, plus Claude
    and ChatGPT projects. Grok is on so the Find filters name it. Nothing here is a real chat.
    """
    now = 1761200000000
    hosts = {
        "claude": "https://claude.ai/chat/demo{i:05d}",
        "chatgpt": "https://chatgpt.com/c/demo{i:05d}",
        "grok": "https://grok.com/c/demo{i:05d}",
    }
    prefixes = {"claude": "claude-chat-demo", "chatgpt": "chatgpt-demo", "grok": "grok-demo"}

    def chat(i, provider, title, pinned=False, age=0):
        return {
            "id": f"{prefixes[provider]}{i:05d}", "type": "chat", "title": title, "provider": provider,
            "url": hosts[provider].format(i=i), "folder": "", "note": "",
            "pinned": pinned, "updated": now - age * 3600000,
        }

    items = [
        chat(1, "claude", "Debugging Tauri transparent windows", True, 1),
        chat(1, "chatgpt", "SQLite WAL mode in practice", True, 2),
        chat(1, "grok", "Notes on MV3 service workers", True, 3),
        chat(2, "claude", "Planning a local index", False, 4),
        chat(2, "chatgpt", "Search ranking for the index", False, 5),
        chat(2, "grok", "Notes on index pagination", False, 6),
        chat(3, "claude", "React Suspense questions", False, 7),
        chat(3, "chatgpt", "Why does Vite chunk splitting fail?", False, 8),
        chat(3, "grok", "HiDPI scale factors — first pass", False, 9),
        {"id": "claude-project-demo0001", "type": "project", "title": "Provider adapters",
         "provider": "claude", "url": "https://claude.ai/project/demo0001", "folder": "", "note": "",
         "pinned": False, "updated": now - 10 * 3600000},
        {"id": "chatgpt-g-p-demo0001", "type": "project", "title": "Search ranking",
         "provider": "chatgpt", "url": "https://chatgpt.com/g/g-p-demo0001", "folder": "", "note": "",
         "pinned": False, "updated": now - 11 * 3600000},
    ]
    return {"items": items, "settings": {"grok": True, "compact": False, "robot": True}}


def rail_build() -> dict:
    """The workspace behind rail.mjs. Synthetic titles from all five sites, some filed in projects."""
    now = 1798329600000
    urls = {
        "claude": "https://claude.ai/chat/demo{i:05d}", "chatgpt": "https://chatgpt.com/c/demo{i:05d}",
        "grok": "https://grok.com/c/demo{i:05d}", "gemini": "https://gemini.google.com/app/demo{i:05d}",
        "copilot": "https://copilot.com/chat/conversation/demo{i:05d}",
    }
    projects = [
        ("p1", "claude", "Launch plan", "https://claude.ai/project/demo0001"),
        ("p2", "chatgpt", "Kitchen renovation", "https://chatgpt.com/g/g-p-demo0001"),
        ("p3", "claude", "Research notes", "https://claude.ai/project/demo0002"),
        ("p4", "grok", "Market watch", "https://grok.com/project/demo0001"),
        ("p5", "gemini", "Travel planner", "https://gemini.google.com/gem/demo0001"),
    ]
    chats = [
        ("claude", "Pricing page, second draft", "p1", True), ("chatgpt", "Cabinet layout for a narrow kitchen", "p2", True),
        ("gemini", "Ten days in Portugal by train", "p5", False), ("grok", "What people say about launch pricing", "p4", False),
        ("claude", "Launch email for the waitlist", "p1", False), ("copilot", "Quarterly numbers into a chart", "", False),
        ("chatgpt", "Why is my SQL join slow?", "", False), ("claude", "Launch checklist and owners", "p1", False),
        ("chatgpt", "Launch day post, three versions", "", False), ("gemini", "Compare two heat pumps", "", False),
        ("claude", "Paper summary: memory in agents", "p3", False), ("copilot", "Meeting notes to action items", "", False),
        ("chatgpt", "Budget for the renovation", "p2", False), ("grok", "Names for a small robot", "", False),
        ("claude", "Interview questions for the study", "p3", False), ("chatgpt", "Paint colours that suit oak", "p2", False),
        ("gemini", "Launch video outline", "", False), ("claude", "Risks before the launch", "p1", False),
    ]
    items = [{"id": pid, "type": "project", "title": title, "provider": provider, "url": url, "folder": "", "note": "",
              "pinned": i == 0, "updated": now - (i + 2) * 5400000, "sourceBrowser": {"name": "Chrome"}} for i, (pid, provider, title, url) in enumerate(projects)]
    for i, (provider, title, project, pinned) in enumerate(chats):
        items.append({"id": f"{provider}-demo{i:05d}", "type": "chat", "title": title, "provider": provider,
                      "url": urls[provider].format(i=i), "folder": "", "note": "", "pinned": pinned,
                      "updated": now - i * 4100000, "projectId": project, "sourceBrowser": {"name": "Chrome"}})
    return {"items": items, "settings": {"grok": True, "compact": False, "microphoneConsent": "granted"}}


if __name__ == "__main__":
    data = build()
    kinds = {}
    for item in data["items"]:
        kinds[(item["type"], item["provider"])] = kinds.get((item["type"], item["provider"]), 0) + 1
    print(len(data["items"]), "entries", kinds)
    print(json.dumps(data)[:200])
