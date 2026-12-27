#!/usr/bin/env python3
"""Capture the Orbiter widget's real UI and assemble the README animation.

Runs the built bundle in Firefox on a virtual display, with Tauri's bridge stubbed (see stub.js)
so the NATIVE widget layout renders rather than the browser page. Drives it through Marionette —
Firefox's own automation protocol, length-prefixed JSON over a socket — so no synthetic input is
sent to the real desktop and the whole run is repeatable.

    pnpm build && python3 docs/screenshots/capture/capture.py [--real] [--keep]
    pnpm build && python3 docs/screenshots/capture/capture.py --readme

--real uses the live workspace from SQLite instead of the demo one. Only for looking at locally:
the demo data exists because a README is published and Orbiter stores conversation titles.

--readme captures the current screens (first run, import, search, the queued-rename count, and
the Orbiter Link popup) and does not rewrite the older stills or demo.gif.

This draws the floating robot, which is off by default now. rail.mjs takes the README's pictures of
the docked panel, first-run.png among them, so do not commit this script's copy of that one.
"""
import argparse, base64, functools, io, json, os, pathlib, shutil, signal, socket, subprocess, sys, time

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parents[2]
DIST = ROOT / 'dist'
OUT = HERE.parent
WIDTH = 330          # the compact width the widget actually uses on a 1280x680 work area
TALLEST = 529        # the open widget's height; shorter states are cropped, not resized
DPR = 2              # captured at 2x, downscaled for crispness
DISPLAY = ':99'
PORT = 8731
MARIONETTE = 2829


class Marionette:
    """Minimal Marionette client: `<length>:<json>` frames, [type, id, command, params]."""

    def __init__(self, port):
        self.sock, self.next_id = None, 1
        for _ in range(200):
            try:
                self.sock = socket.create_connection(('127.0.0.1', port), timeout=60)
                break
            except OSError:
                time.sleep(0.3)
        if not self.sock:
            log = pathlib.Path(os.environ.get('TMPDIR', '/tmp')) / 'orbit-shot-firefox.log'
            tail = log.read_text()[-1500:] if log.exists() else '(no log)'
            raise RuntimeError(f'Firefox never opened its Marionette port.\n{tail}')
        self.buffer = b''
        self._read()                       # the server's hello
        self.send('WebDriver:NewSession', {})

    def _read(self):
        while b':' not in self.buffer:
            self.buffer += self.sock.recv(65536)
        length, _, rest = self.buffer.partition(b':')
        need = int(length)
        while len(rest) < need:
            rest += self.sock.recv(65536)
        self.buffer = rest[need:]
        return json.loads(rest[:need])

    def send(self, command, params=None):
        message = json.dumps([0, self.next_id, command, params or {}]).encode()
        self.next_id += 1
        self.sock.sendall(str(len(message)).encode() + b':' + message)
        while True:
            reply = self._read()
            if reply[0] == 1:
                if reply[2]:
                    raise RuntimeError(f'{command}: {reply[2]}')
                return reply[3]

    def script(self, source, *args):
        return self.send('WebDriver:ExecuteScript',
                         {'script': source, 'args': list(args), 'newSandbox': False})['value']

    def element(self, selector):
        found = self.send('WebDriver:FindElement', {'using': 'css selector', 'value': selector})
        return next(iter(found['value'].values()))

    def shot(self, selector=None):
        request = {'full': False, 'hash': False}
        if selector:
            request['id'] = self.element(selector)
        return base64.b64decode(self.send('WebDriver:TakeScreenshot', request)['value'])

    def content_height(self):
        """The bottom of the widget's own content. Everything below it is transparent desktop."""
        return self.script("""
          const parts = [...document.querySelectorAll('.robot-stage, .pill, .panel')];
          return Math.ceil(Math.max(...parts.map(p => p.getBoundingClientRect().bottom)));
        """)


def real_workspace():
    import sqlite3
    db = pathlib.Path.home() / '.local/share/md.tekt.orbit/orbit.sqlite'
    copy = pathlib.Path(os.environ.get('TMPDIR', '/tmp')) / 'orbit-shot-copy.sqlite'
    shutil.copy(db, copy)
    with sqlite3.connect(copy) as conn:
        raw = conn.execute('SELECT json FROM workspace WHERE id = 1').fetchone()[0]
    copy.unlink()
    return json.loads(raw)


def build_harness(workspace, view=None, service=None, nonce=None):
    """Write dist/harness.html — the built index with the bridge stub injected ahead of the app."""
    index = (DIST / 'index.html').read_text()
    marker = '<script type="module"'
    if marker not in index:
        sys.exit('dist/index.html has no module script — run pnpm build first')
    (DIST / 'harness-stub.js').write_text(stub_source(workspace, view, service))
    # A new query so a second navigation does not keep the previous stub. Firefox caches the script.
    src = './harness-stub.js' + (f'?{nonce}' if nonce else '')
    harness = index.replace(marker, f'<script src="{src}"></script>\n    ' + marker, 1)
    (DIST / 'harness.html').write_text(harness)


def stub_source(workspace, view=None, service=None):
    prefix = 'window.__ORBIT_WORKSPACE__ = ' + json.dumps(workspace, separators=(',', ':')) + ';\n'
    if view:
        prefix += 'window.__ORBIT_VIEW__ = ' + json.dumps(view) + ';\n'
    if service is not None:
        prefix += 'window.__ORBIT_SERVICE__ = ' + json.dumps(service) + ';\n'
    return prefix + (HERE / 'stub.js').read_text()


# name, caption, and the script that puts the UI in that state.
STEPS = [
    ('01-resting', 'Resting: the robot and its pill', ''),
    ('02-find', '1081 saved chats and projects', """
      document.querySelector('.robot-button').click();
      document.querySelector('.pill button[aria-label="Find"]').click();
    """),
    ('03-search', 'Search by title', """
      const input = document.querySelector('.search-box input');
      const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
      setter.call(input, 'tauri');
      input.dispatchEvent(new Event('input', { bubbles: true }));
    """),
    ('04-filter', 'Filter by tool', """
      const input = document.querySelector('.search-box input');
      const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
      setter.call(input, '');
      input.dispatchEvent(new Event('input', { bubbles: true }));
      [...document.querySelectorAll('.filters button')].find(b => b.textContent === 'Claude').click();
    """),
    ('05-projects', 'Projects', """
      [...document.querySelectorAll('.filters button')].find(b => b.textContent === 'All tools').click();
      document.querySelector('.pill button[aria-label="Projects"]').click();
    """),
    ('06-project', 'A project and the chats filed under it', """
      document.querySelectorAll('.result-row .result-main')[2].click();
    """),
    ('07-new', 'Start a chat', """
      document.querySelector('.project-detail .text-button').click();
      document.querySelector('.pill button[aria-label="New chat"]').click();
    """),
    ('08-preferences', 'Preferences', """
      [...document.querySelectorAll('.panel-footer button')].find(b => b.textContent === 'Settings').click();
    """),
    ('09-flat-expanded', 'The 3D robot turned off', """
      document.querySelector('button[aria-label="3D robot"]').click();
    """),
    ('10-flat-find', 'Flat mode gives the panel its height back', """
      document.querySelector('.pill button[aria-label="Find"]').click();
    """),
    ('11-flat-resting', 'Resting, without the renderer', """
      document.querySelector('.robot-button').click();
    """),
]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--real', action='store_true', help='use the live SQLite workspace')
    parser.add_argument('--keep', action='store_true', help='keep the per-frame PNGs')
    parser.add_argument('--readme', action='store_true',
                        help='capture the current README screens without rewriting the older stills')
    parser.add_argument('--out', default=None, help='directory for the output (default docs/screenshots)')
    args = parser.parse_args()
    if args.readme:
        capture_readme(pathlib.Path(args.out) if args.out else OUT)
        return

    sys.path.insert(0, str(HERE))
    import workspace as workspace_module
    data = real_workspace() if args.real else workspace_module.build()
    print(f'{len(data["items"])} entries ({"live" if args.real else "demo"})')

    out = pathlib.Path(args.out) if args.out else OUT
    frames_dir = out / ('frames-real' if args.real else 'frames')
    frames_dir.mkdir(parents=True, exist_ok=True)
    build_harness(data)

    server = subprocess.Popen([sys.executable, '-m', 'http.server', str(PORT)], cwd=DIST,
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    # Firefox refuses to make a normal window narrower than about 500 css px, which is wider than
    # the compact layout the widget uses, so the harness pins the viewport the app sees instead.
    # The display only has to be ROOMIER than the widget: an element taller than the viewport is
    # scrolled into view before it is captured, which silently crops the top off the robot.
    screen = f'{600 * DPR}x{(TALLEST + 160) * DPR}x24'
    xvfb = subprocess.Popen(['Xvfb', DISPLAY, '-screen', '0', screen, '-nolisten', 'tcp'],
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    profile = pathlib.Path(os.environ.get('TMPDIR', '/tmp')) / 'orbit-shot-profile'
    shutil.rmtree(profile, ignore_errors=True)
    profile.mkdir(parents=True)
    (profile / 'user.js').write_text('\n'.join(f'user_pref({k}, {v});' for k, v in [
        ('"marionette.port"', MARIONETTE),
        ('"layout.css.devPixelsPerPx"', f'"{DPR}"'),
        ('"webgl.force-enabled"', 'true'),
        ('"webgl.disabled"', 'false'),
        ('"gfx.webrender.software"', 'true'),
        ('"browser.shell.checkDefaultBrowser"', 'false'),
        ('"browser.startup.homepage_override.mstone"', '"ignore"'),
        ('"datareporting.policy.dataSubmissionEnabled"', 'false'),
        ('"toolkit.telemetry.enabled"', 'false'),
        ('"browser.aboutwelcome.enabled"', 'false'),
        ('"browser.sessionstore.resume_from_crash"', 'false'),
        ('"dom.disable_beforeunload"', 'true'),
    ]))
    env = {**os.environ, 'DISPLAY': DISPLAY, 'MOZ_ENABLE_WAYLAND': '0'}
    log = pathlib.Path(os.environ.get('TMPDIR', '/tmp')) / 'orbit-shot-firefox.log'
    firefox = subprocess.Popen(['firefox', '--kiosk', '--marionette', '--no-remote', '--new-instance',
                                '--profile', str(profile), 'about:blank'],
                               env=env, stdout=log.open('wb'), stderr=subprocess.STDOUT)
    shots = []
    try:
        time.sleep(2)
        client = Marionette(MARIONETTE)
        client.send('WebDriver:Navigate', {'url': f'http://127.0.0.1:{PORT}/harness.html'})
        for _ in range(80):
            if client.script("return !!document.querySelector('.app.native');"):
                break
            time.sleep(0.25)
        else:
            raise RuntimeError('the native layout never appeared — is the stub reaching isTauri()?')
        root = client.script("""
          const node = document.querySelector('.app.native');
          const box = node.getBoundingClientRect();
          return [Math.round(box.width), Math.round(box.height), window.innerWidth,
                  node.classList.contains('compact')];
        """)
        real_viewport = client.script('return [window.visualViewport.width, window.visualViewport.height];')
        print(f'  widget {root[0]}x{root[1]} css px in a {real_viewport[0]:.0f}x{real_viewport[1]:.0f} '
              f'window, app sees {root[2]}, compact={root[3]}, captured at {DPR}x')
        if real_viewport[1] < TALLEST:
            raise RuntimeError(f'the window is {real_viewport[1]:.0f}px tall but the widget is '
                               f'{TALLEST}px; it would be scrolled and cropped')
        if root[0] != WIDTH or not root[3]:
            raise RuntimeError(f'widget is {root[0]}px wide, compact={root[3]} — expected '
                               f'{WIDTH}px and the compact layout')
        time.sleep(5.0)                                  # let the robot's first frames render
        for name, caption, script in STEPS:
            if script.strip():
                client.script(script)
                time.sleep(1.2)
            time.sleep(1.4)
            height = client.content_height()
            png = frames_dir / f'{name}.png'
            png.write_bytes(crop(client.shot('.app.native'), height))
            shots.append((png, caption, height))
            print(f'  {name:18} {height:>4}px  {caption}')
        notices = client.script("return [...document.querySelectorAll('.toast')].map(t => t.textContent);")
        if notices:
            print(f'  ! toast visible during capture: {notices}')
    finally:
        for process in (firefox, xvfb, server):
            process.send_signal(signal.SIGTERM)
        for process in (firefox, xvfb, server):
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                process.kill()
        for leftover in ('harness.html', 'harness-stub.js'):
            (DIST / leftover).unlink(missing_ok=True)

    animate(shots, out / ('demo-real.gif' if args.real else 'demo.gif'))
    for name in ('01-resting', '02-find', '06-project', '11-flat-resting'):
        source = frames_dir / f'{name}.png'
        if source.exists() and not args.real:
            still(source, out / f'{name.split("-", 1)[1]}.png')
    if not args.keep:
        shutil.rmtree(frames_dir, ignore_errors=True)
    print(f'wrote {out}')


def crop(png_bytes, css_height):
    """Trim the transparent desktop below the widget. The capture is DPR times the CSS size."""
    Image = pillow()
    image = Image.open(io.BytesIO(png_bytes))
    return to_png(image.crop((0, 0, image.width, min(image.height, css_height * DPR))))


def to_png(image):
    buffer = io.BytesIO()
    image.save(buffer, format='PNG')
    return buffer.getvalue()


def pillow():
    from PIL import Image
    return Image


def still(source, target, width=360):
    Image = pillow()
    image = Image.open(source).convert('RGB')
    image = image.resize((width, round(image.height * width / image.width)), Image.LANCZOS)
    image.save(target, optimize=True)


def animate(shots, target, width=360, hold=1900, tail=2600):
    """One canvas as tall as the tallest state. The widget is top-anchored, as the window is."""
    Image = pillow()
    frames = []
    opened = [(Image.open(p).convert('RGB'), caption) for p, caption, _ in shots]
    scale = width / opened[0][0].width
    sized = [(im.resize((width, round(im.height * scale)), Image.LANCZOS), caption)
             for im, caption in opened]
    canvas_h = max(im.height for im, _ in sized)
    for image, _ in sized:
        canvas = Image.new('RGB', (width, canvas_h), (13, 19, 23))
        canvas.paste(image, (0, 0))
        frames.append(canvas)
    durations = [hold] * len(frames)
    durations[-1] = tail
    first, *rest = [f.convert('P', palette=Image.ADAPTIVE, colors=128) for f in frames]
    first.save(target, save_all=True, append_images=rest, duration=durations, loop=0,
               optimize=True, disposal=2)
    size = target.stat().st_size / 1024
    print(f'{target.name}: {len(frames)} frames, {width}x{canvas_h}, {size:.0f} KB')


# A first-run companion has the service up and no browser paired yet, so Pair a browser and the
# MCP URL are both live. The port is the first one the real service tries.
UNPAIRED = {'port': 41479, 'pairing_seconds': 0, 'paired': []}
# Wide enough that Find is not compact: below 480 the row hides the provider name, and a shot of
# "results across providers" has to say Claude, ChatGPT and Grok on the rows. 510×820 is the size
# the window uses on a large display.
WIDE = {'width': 510, 'height': 820}
# Preferences from Install Orbiter Link through Copy MCP URL is taller than the panel at the
# design height when the robot is on. A slightly taller window keeps the robot and shows the
# whole setup block. The flat mark also fits, but an element-or-viewport crop of that layout
# drops the panel.
SETUP = {'width': 510, 'height': 940}
POPUP_PORT = PORT + 1


def capture_readme(out: pathlib.Path):
    """The screens the README added for alpha.3: setup, import, search, and Orbiter Link.

    Rename approval is not built (#76). The popup only counts queued renames, and that count is
    what `rename-approval.png` shows.
    """
    sys.path.insert(0, str(HERE))
    import workspace as workspace_module
    data = workspace_module.readme_build()
    print(f'{len(data["items"])} synthetic entries')
    out.mkdir(parents=True, exist_ok=True)
    scratch = pathlib.Path(os.environ.get('TMPDIR', '/tmp')) / 'orbit-readme-shots'
    shutil.rmtree(scratch, ignore_errors=True)
    scratch.mkdir(parents=True)
    popup_root = scratch / 'popup'
    popup_root.mkdir()

    # The wide widget is 510×820 css px. The popup document is taller than a browser action popup
    # because this captures the whole page, not the clipped popup viewport. The display has to be
    # roomier than either or Firefox scrolls the element into view and crops the top.
    screen = f'{1600 * DPR}x{2000 * DPR}x24'
    session = None
    try:
        session = start_session(screen)
        client = Marionette(MARIONETTE)
        show_widget(client, data, SETUP, UNPAIRED)
        wait_robot(client)
        open_settings(client)
        placed = fit_setup(client)
        if not setup_visible(placed):
            raise RuntimeError(f'setup controls are not all in view: {placed}')
        first = scratch / 'first-run.png'
        shoot_widget(client, first)
        require_text(client, 'body', ['Preferences.', 'Install Orbiter Link', 'Pair a browser',
                                       'Copy MCP URL', 'http://127.0.0.1:41479/mcp', 'Orbiter'],
                     where='first run')

        show_widget(client, data, WIDE, UNPAIRED)
        wait_robot(client)
        open_find(client)
        saved = scratch / 'saved.png'
        shoot_widget(client, saved)
        require_text(client, 'body', ['Find your work.', 'Claude', 'ChatGPT', 'Grok',
                                       'Debugging Tauri transparent windows',
                                       'SQLite WAL mode in practice', 'Notes on MV3 service workers'],
                     where='imported chats')

        type_search(client, 'index')
        time.sleep(0.4)
        search = scratch / 'search.png'
        shoot_widget(client, search)
        require_text(client, 'body', ['Find your work.', 'Planning a local index',
                                       'Search ranking for the index', 'Notes on index pagination',
                                       'Claude', 'ChatGPT', 'Grok'],
                     where='search')

        write_popup(popup_root, popup_state('ready'), 'ready')
        show_popup(client, 'ready')
        wait_popup(client, 'connected')
        popup = scratch / 'popup.png'
        shoot_popup(client, popup)
        require_text(client, 'body', ['Orbiter', 'LINK', 'Save this chat',
                                       'Import existing chats and projects',
                                       'Planning a local index', 'claude', 'chatgpt', 'grok'],
                     where='Orbiter Link popup')

        write_popup(popup_root, popup_state('renames'), 'renames')
        show_popup(client, 'renames')
        wait_popup(client, 'renames')
        queued = scratch / 'renames.png'
        shoot_popup(client, queued)
        require_text(client, 'body', ['3 renames are queued for this browser. '
                                       'Nothing has been renamed yet.', 'Orbiter'],
                     where='queued renames')

        write_popup(popup_root, popup_state('importing'), 'importing')
        show_popup(client, 'importing')
        wait_popup(client, 'importing')
        running = scratch / 'importing.png'
        shoot_popup(client, running)
        require_text(client, 'body', ['Import existing chats and projects', 'Reading grok:', 'Orbiter'],
                     where='import')

        forbid_bare_orbit(client)
    finally:
        if session:
            stop_session(session)

    flatten_png(first, out / 'first-run.png')
    flatten_png(search, out / 'search.png')
    flatten_png(popup, out / 'orbiter-link-popup.png')
    flatten_png(queued, out / 'rename-approval.png')
    # One file for the import bullet: the popup while it is reading, beside the chats that import
    # saved. Both are captures; the gap is only so they read as two screens.
    beside(running, saved, out / 'import.png')
    print(f'wrote {out}')


def popup_state(kind):
    matches = [
        {'title': 'Planning a local index', 'provider': 'claude', 'type': 'chat',
         'url': 'https://claude.ai/chat/demo00002'},
        {'title': 'Search ranking for the index', 'provider': 'chatgpt', 'type': 'chat',
         'url': 'https://chatgpt.com/c/demo00002'},
        {'title': 'Notes on index pagination', 'provider': 'grok', 'type': 'chat',
         'url': 'https://grok.com/c/demo00002'},
    ]
    state = {
        'query': 'index' if kind == 'ready' else '',
        # Already-saved chats stay in the list while a later provider is still being read.
        'matches': matches,
        'renames': [{}, {}, {}] if kind == 'renames' else [],
        'tab': {'url': 'https://claude.ai/chat/demo00001', 'title': 'Debugging Tauri transparent windows'},
    }
    if kind == 'importing':
        # Grok is last in the scan, so a running import that has reached it has already listed the
        # others. The progress line only names the list it is on.
        state['import'] = {'running': True, 'provider': 'grok', 'found': 3, 'sent': 2}
    return state


def write_popup(root, state, kind):
    extension = ROOT / 'browser-extension'
    for name in ('popup.js', 'popup.css', 'orbit.js', 'providers.js', 'renames.js'):
        shutil.copy(extension / name, root / name)
    stub = 'window.__ORBIT_POPUP_STATE__ = ' + json.dumps(state) + ';\n' + (HERE / 'popup-stub.js').read_text()
    (root / 'popup-stub.js').write_text(stub)
    html = (extension / 'popup.html').read_text()
    marker = '<script type="module"'
    if marker not in html:
        sys.exit('popup.html has no module script')
    # The stub holds this shot's state. A stable script URL would keep the previous shot's copy.
    html = html.replace(marker, f'<script src="./popup-stub.js?{kind}"></script>\n' + marker, 1)
    (root / 'popup.html').write_text(html)


def start_session(screen):
    server = subprocess.Popen([sys.executable, '-m', 'http.server', str(PORT)], cwd=DIST,
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    popup_dir = pathlib.Path(os.environ.get('TMPDIR', '/tmp')) / 'orbit-readme-shots' / 'popup'
    popup_server = subprocess.Popen([sys.executable, '-m', 'http.server', str(POPUP_PORT)], cwd=popup_dir,
                                    stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    xvfb = subprocess.Popen(['Xvfb', DISPLAY, '-screen', '0', screen, '-nolisten', 'tcp'],
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    profile = pathlib.Path(os.environ.get('TMPDIR', '/tmp')) / 'orbit-shot-profile'
    shutil.rmtree(profile, ignore_errors=True)
    profile.mkdir(parents=True)
    (profile / 'user.js').write_text('\n'.join(f'user_pref({k}, {v});' for k, v in [
        ('"marionette.port"', MARIONETTE),
        ('"layout.css.devPixelsPerPx"', f'"{DPR}"'),
        ('"webgl.force-enabled"', 'true'),
        ('"webgl.disabled"', 'false'),
        ('"gfx.webrender.software"', 'true'),
        ('"browser.shell.checkDefaultBrowser"', 'false'),
        ('"browser.startup.homepage_override.mstone"', '"ignore"'),
        ('"datareporting.policy.dataSubmissionEnabled"', 'false'),
        ('"toolkit.telemetry.enabled"', 'false'),
        ('"browser.aboutwelcome.enabled"', 'false'),
        ('"browser.sessionstore.resume_from_crash"', 'false'),
        ('"dom.disable_beforeunload"', 'true'),
    ]))
    env = {**os.environ, 'DISPLAY': DISPLAY, 'MOZ_ENABLE_WAYLAND': '0'}
    log = pathlib.Path(os.environ.get('TMPDIR', '/tmp')) / 'orbit-shot-firefox.log'
    firefox = subprocess.Popen(['firefox', '--kiosk', '--marionette', '--no-remote', '--new-instance',
                                '--profile', str(profile), 'about:blank'],
                               env=env, stdout=log.open('wb'), stderr=subprocess.STDOUT)
    return (server, popup_server, xvfb, firefox)


def stop_session(session):
    for process in session:
        process.send_signal(signal.SIGTERM)
    for process in session:
        try:
            process.wait(timeout=10)
        except subprocess.TimeoutExpired:
            process.kill()
    for leftover in ('harness.html', 'harness-stub.js'):
        (DIST / leftover).unlink(missing_ok=True)


def show_widget(client, data, view, service):
    build_harness(data, view, service, nonce=time.time_ns())
    client.send('WebDriver:Navigate', {'url': f'http://127.0.0.1:{PORT}/harness.html?{time.time_ns()}'})
    if not wait_for(client, "return !!document.querySelector('.app.native');"):
        raise RuntimeError('the native layout never appeared — is the stub reaching isTauri()?')
    size = client.script("""
      const node = document.querySelector('.app.native');
      const box = node.getBoundingClientRect();
      return [Math.round(box.width), Math.round(box.height), node.classList.contains('compact')];
    """)
    view_px = client.script("const v = window.visualViewport; return [Math.round(v.width), Math.round(v.height)];")
    print(f'  widget {size[0]}x{size[1]} compact={size[2]} viewport {view_px[0]}x{view_px[1]}')
    if size[0] != view['width']:
        raise RuntimeError(f'widget is {size[0]}px wide — expected {view["width"]}')
    if view_px[1] < view['height'] + 4:
        raise RuntimeError(f'viewport is {view_px[1]}px tall and the widget is {view["height"]}px')


def show_popup(client, kind):
    # A fresh query so Firefox does not reuse the previous popup document.
    client.send('WebDriver:Navigate', {'url': f'http://127.0.0.1:{POPUP_PORT}/popup.html?{kind}'})


def wait_popup(client, kind):
    if kind == 'importing':
        source = """
          const button = document.querySelector('#import');
          const progress = document.querySelector('#progress');
          return !!(button && !button.hidden && progress && !progress.hidden
                    && progress.textContent.includes('Reading grok'));
        """
    elif kind == 'renames':
        source = """
          const hint = document.querySelector('#renames');
          return !!(hint && !hint.hidden && hint.textContent.includes('queued'));
        """
    else:
        source = """
          const button = document.querySelector('#import');
          const text = document.querySelector('#status-text');
          return !!(button && !button.hidden && text && text.textContent.includes('Connected'));
        """
    if not wait_for(client, source, tries=40):
        text = client.script("return document.body ? document.body.innerText : ''")
        raise RuntimeError(f'Orbiter Link popup did not reach {kind}.\n{text[:800]}')


def open_settings(client):
    # The footer, and Settings, exist only once the panel is open. The robot opens it on a timer.
    client.script("document.querySelector('.robot-button').click();")
    if not wait_for(client, "return !!document.querySelector('.panel-footer button');"):
        raise RuntimeError('the panel never opened')
    client.script("""
      const button = [...document.querySelectorAll('.panel-footer button')]
        .find(item => item.textContent.trim() === 'Settings');
      if (!button) throw new Error('no Settings button');
      button.click();
    """)
    if not wait_for(client, "return document.body.innerText.includes('Install Orbiter Link');"):
        text = client.script("return document.body.innerText.slice(0, 500);")
        raise RuntimeError(f'Preferences never showed Install Orbiter Link\n{text}')


def open_find(client):
    # Find's own handler opens the panel, so the robot click is not what gets there.
    client.script("document.querySelector('.pill button[aria-label=\"Find\"]').click();")
    if not wait_for(client, "return document.body.innerText.includes('Find your work.');"):
        text = client.script("return document.body.innerText.slice(0, 500);")
        raise RuntimeError(f'Find never opened\n{text}')
    time.sleep(0.4)


def type_search(client, query):
    literal = json.dumps(query)
    client.script(f"""
      const input = document.querySelector('.search-box input');
      const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
      setter.call(input, {literal});
      input.dispatchEvent(new Event('input', {{ bubbles: true }}));
    """)


def setup_visible(placed):
    return isinstance(placed, dict) and placed.get('install') and placed.get('pair') and placed.get('url')


def wait_robot(client):
    # The flat mark is the robot turned off. The 3D robot has to finish a frame or the stage is empty.
    if client.script("return document.querySelector('.app').classList.contains('flat');"):
        time.sleep(0.4)
        return
    if not wait_for(client, "return !!document.querySelector('.robot-render canvas');", tries=40):
        raise RuntimeError('the robot never drew')
    time.sleep(1.6)


def fit_setup(client):
    """Scroll Preferences so Install Orbiter Link, Pair a browser and Copy MCP URL are in view."""
    placed = client.script("""
      const body = document.querySelector('.panel-body');
      const rows = [...document.querySelectorAll('.setting')];
      const row = label => rows.find(item => item.querySelector('strong')?.textContent === label);
      const first = row('Install Orbiter Link');
      const last = row('Copy MCP URL');
      const heading = document.querySelector('#pref-connect-link');
      if (!body || !first || !last) return 'missing';
      const span = () => last.getBoundingClientRect().bottom - (heading || first).getBoundingClientRect().top;
      const anchor = heading || first;
      const delta = anchor.getBoundingClientRect().top - body.getBoundingClientRect().top;
      body.scrollTop += delta - 4;
      const room = body.clientHeight;
      const overflow = Math.ceil(span() - room);
      const box = body.getBoundingClientRect();
      const visible = label => {
        const node = row(label);
        const rect = node.getBoundingClientRect();
        return rect.top >= box.top - 1 && rect.bottom <= box.bottom + 1;
      };
      return { overflow, room, span: Math.ceil(span()),
               install: visible('Install Orbiter Link'), pair: visible('Pair a browser'),
               url: visible('Copy MCP URL') };
    """)
    print(f'  preferences fit {placed}')
    return placed


def shoot_widget(client, path):
    """Crop the viewport shot to the widget.

    An element screenshot drops the panel: the node is there, and the viewport shows it, but the
    element bitmap is only the robot. Backdrop-filter on a transparent window is the likely cause.
    """
    dismiss_toast(client)
    box = client.script("""
      const node = document.querySelector('.app.native');
      const rect = node.getBoundingClientRect();
      const view = window.visualViewport;
      return [rect.x, rect.y, rect.width, rect.height, view.width, view.height,
              document.querySelector('.app').className];
    """)
    Image = pillow()
    image = Image.open(io.BytesIO(client.shot())).convert('RGBA')
    scale_x = image.width / box[4]
    scale_y = image.height / box[5]
    crop_box = (
        max(0, round(box[0] * scale_x)),
        max(0, round(box[1] * scale_y)),
        min(image.width, round((box[0] + box[2]) * scale_x)),
        min(image.height, round((box[1] + box[3]) * scale_y)),
    )
    cropped = image.crop(crop_box)
    print(f'  {path.name:18} {cropped.width}x{cropped.height}  {box[6]}  scale {scale_x:.2f}')
    if cropped.width < 100 or cropped.height < 100:
        raise RuntimeError(f'widget crop is {cropped.size} from viewport {image.size} and box {box}')
    path.write_bytes(to_png(cropped))


def shoot_popup(client, path):
    height = client.script("""
      const body = document.body;
      const box = body.getBoundingClientRect();
      return Math.ceil(box.height);
    """)
    path.write_bytes(crop(client.shot('body'), height))
    print(f'  {path.name:18} {height:>4}px')


def dismiss_toast(client):
    client.script("""
      const button = document.querySelector('.toast button[aria-label="Dismiss message"]');
      if (button) button.click();
    """)


def wait_for(client, source, tries=80):
    for _ in range(tries):
        if client.script(source):
            return True
        time.sleep(0.25)
    return False


def require_text(client, selector, phrases, where):
    text = client.script("return document.body.innerText")
    missing = [phrase for phrase in phrases if phrase not in text]
    bare = bare_orbit(text)
    if missing or bare:
        raise RuntimeError(f'{where} is missing {missing or "nothing"}'
                           f'{"; says Orbit" if bare else ""}\n{text[:1200]}')


def forbid_bare_orbit(client):
    text = client.script("return document.body.innerText")
    if bare_orbit(text):
        raise RuntimeError(f'visible text says Orbit rather than Orbiter\n{text[:800]}')


def bare_orbit(text):
    import re
    return bool(re.search(r'\bOrbit\b', text))


def flatten_png(source, target):
    """GitHub draws a transparent pixel as white. The widget's own backdrop is the dark page."""
    Image = pillow()
    image = Image.open(source).convert('RGBA')
    flat = Image.new('RGB', image.size, (13, 19, 23))
    flat.paste(image, mask=image.split()[-1])
    flat.save(target, optimize=True)


def beside(left_path, right_path, target, gap=36):
    Image = pillow()
    left = Image.open(left_path).convert('RGBA')
    right = Image.open(right_path).convert('RGBA')
    height = max(left.height, right.height)
    canvas = Image.new('RGB', (left.width + gap + right.width, height), (13, 19, 23))
    def paint(image, x):
        flat = Image.new('RGB', image.size, (13, 19, 23))
        flat.paste(image, mask=image.split()[-1])
        canvas.paste(flat, (x, 0))
    paint(left, 0)
    paint(right, left.width + gap)
    canvas.save(target, optimize=True)
    print(f'  {target.name}: {canvas.width}x{canvas.height}')


if __name__ == '__main__':
    main()
