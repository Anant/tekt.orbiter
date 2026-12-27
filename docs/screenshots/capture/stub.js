// A stand-in for Tauri's bridge, so the real built bundle renders its NATIVE layout in a browser.
// Nothing in the app is modified or aware of this: `isTauri()` only looks for this global, and the
// @tauri-apps/api functions route every call through `invoke`.
(function () {
  const WORKSPACE = window.__ORBIT_WORKSPACE__;
  const SCALE = 2;
  const LABEL = window.__ORBIT_LABEL__ || 'main';
  // The reporter's own display: 2560x1440 at scale 2, work area 2560x1360 physical.
  const monitor = {
    name: 'demo',
    scaleFactor: SCALE,
    position: { x: 0, y: 0 },
    size: { width: 2560, height: 1440 },
    workArea: { position: { x: 0, y: 0 }, size: { width: 2560, height: 1360 } },
  };
  let next = 1;
  const handlers = {};
  const answers = {
    load_data: () => JSON.stringify(WORKSPACE),
    save_data: () => undefined,
    capabilities: () => ({ os: 'linux', shortcut: true, shortcut_label: 'Ctrl + Shift + Space' }),
    service_info: () => window.__ORBIT_SERVICE__ || ({
      port: 41479, pairing_seconds: 0,
      paired: [{ origin: 'browser:firefox', label: 'Firefox' }, { origin: 'browser:chrome', label: 'Chrome' }],
    }),
    'plugin:event|listen': ({ event, handler } = {}) => {
      const id = next++;
      (handlers[event] ||= new Map()).set(id, handler);
      return id;
    },
    fetch_update_manifest: ({ url } = {}) => ({ status: 200, url, body: JSON.stringify({ version: '0.0.0', extensionVersion: '0.0.0' }) }),
    check_channel_update: () => null,
    'plugin:event|unlisten': () => undefined,
    'plugin:window|current_monitor': () => monitor,
    'plugin:window|primary_monitor': () => monitor,
    'plugin:window|scale_factor': () => SCALE,
    'plugin:window|outer_position': () => ({ x: 120, y: 120 }),
    'plugin:window|inner_size': () => ({ width: window.innerWidth * SCALE, height: window.innerHeight * SCALE }),
    'plugin:window|outer_size': () => ({ width: window.innerWidth * SCALE, height: window.innerHeight * SCALE }),
  };
  // The app asks GitHub for a newer Orbiter Link on launch. A real answer would cover the panel
  // with a toast, and a hanging request would make the shot wait on the network.
  const nativeFetch = window.fetch.bind(window);
  window.fetch = (input, init) => {
    const url = typeof input === 'string' ? input : (input && input.url) || '';
    if (url.includes('/releases/download/updater/latest.json') || url.includes('/releases/download/updater-dev/latest.json')) {
      return Promise.resolve(new Response(JSON.stringify({ version: '0.0.0', extensionVersion: '0.3.2' }), {
        status: 200, headers: { 'Content-Type': 'application/json' },
      }));
    }
    return nativeFetch(input, init);
  };
  // What the Rust side would say. A shot sends the same events the app listens for.
  window.__ORBIT_EMIT__ = (event, payload) => {
    for (const [id, handler] of handlers[event] || []) window[`_${handler}`]?.({ event, id, payload });
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: (event, id) => handlers[event]?.delete(id) };
  window.isTauri = true;          // what isTauri() actually looks at
  window.__TAURI_INTERNALS__ = {
    metadata: {
      currentWindow: { label: LABEL },
      currentWebview: { label: LABEL, windowLabel: LABEL },
    },
    transformCallback(callback) {
      const id = next++;
      window[`_${id}`] = callback;
      return id;
    },
    unregisterCallback(id) { delete window[`_${id}`]; },
    convertFileSrc(path) { return path; },
    invoke(cmd, args) {
      const answer = (window.__ORBIT_ANSWERS__ || {})[cmd] || answers[cmd];
      // Everything else — set_size, set_position, start_dragging, open_url — is a no-op here.
      return Promise.resolve(typeof answer === 'function' ? answer(args) : answer);
    },
  };
  // Firefox will not make a window narrower than about 500 css px, and the widget's compact
  // layout appears below 430. So the viewport is reported as the real widget's size instead, and
  // the root is pinned to it — the app's own layout is driven by that size, so what renders is
  // what the desktop window renders.
  const VIEW = window.__ORBIT_VIEW__ || { width: 330, height: 529 };
  for (const [axis, value] of [['innerWidth', VIEW.width], ['innerHeight', VIEW.height]]) {
    try {
      Object.defineProperty(window, axis, { get: () => value, configurable: true });
    } catch (error) {
      console.warn(`could not pin ${axis}`, error);
    }
  }
  // The desktop behind the widget. The real window is transparent, so without this the captures
  // would sit on the browser's white.
  const style = document.createElement('style');
  style.textContent = `html,body{background:#0d1317!important;margin:0}
    html:has(.native),body:has(.native){background:#0d1317!important}
    .app.native{width:${VIEW.width}px!important;height:${VIEW.height}px!important}`;
  document.addEventListener('DOMContentLoaded', () => document.head.appendChild(style));
  if (document.head) document.head.appendChild(style);
})();
