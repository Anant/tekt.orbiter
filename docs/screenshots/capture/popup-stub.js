// Stand-in for the browser extension APIs, so popup.html renders in Firefox the way the popup does.
// The popup is not modified: it still talks to `browser` / `chrome` and to loopback. This page has
// no extension, so those calls are answered here with the synthetic workspace the shot asked for.
(function () {
  const STATE = window.__ORBIT_POPUP_STATE__ || {};
  const store = { token: 'ab'.repeat(32), port: 41479, queue: [] };
  if (STATE.import) store.import = STATE.import;

  function pick(keys) {
    if (keys == null) return { ...store };
    const names = Array.isArray(keys) ? keys : [keys];
    const out = {};
    for (const name of names) {
      if (Object.prototype.hasOwnProperty.call(store, name)) out[name] = store[name];
    }
    return out;
  }

  const api = {
    storage: {
      local: {
        get: async keys => pick(keys),
        set: async values => Object.assign(store, values),
        remove: async key => { delete store[key]; },
      },
    },
    permissions: {
      contains: async () => true,
      request: async () => true,
    },
    tabs: {
      query: async () => [STATE.tab || {
        url: 'https://claude.ai/chat/demo00001',
        title: 'Debugging Tauri transparent windows',
      }],
      create: async () => ({}),
    },
    runtime: { sendMessage: async () => ({}) },
  };
  globalThis.browser = api;
  globalThis.chrome = api;

  const nativeFetch = window.fetch.bind(window);
  window.fetch = async input => {
    const url = typeof input === 'string' ? input : (input && input.url) || '';
    const json = body => new Response(JSON.stringify(body), {
      status: 200, headers: { 'Content-Type': 'application/json' },
    });
    if (url.includes('/health')) return json({ orbit: true });
    if (url.includes('/search')) return json({ matches: STATE.matches || [] });
    if (url.includes('/renames')) return json({ renames: STATE.renames || [] });
    if (url.includes('/pair')) return json({ token: store.token });
    return nativeFetch(input);
  };

  const find = document.querySelector('#find');
  if (find && STATE.query) find.value = STATE.query;
})();
