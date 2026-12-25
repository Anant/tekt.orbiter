// Orbiter Link's edge handle on a chat site (#368): 4 by 48 at rest, 24 by 48 under the pointer.
//
// background/sliver.js puts this on the sites the person allowed, once they turned the handle on. A
// content script cannot import, so the robot and the storage keys are written out here again, and
// tests/sliver-extension.test.mjs holds them to the originals. It reads nothing from the page but where
// a scrollbar is.
(() => {
  const api = globalThis.browser ?? globalThis.chrome;
  const REST = 4, HOVER = 24, HEIGHT = 48, TRAVEL = 4;
  // The desktop forgets a handle it has not heard of for 45 seconds.
  const BEAT_MS = 20000;
  const PANEL_GONE_MS = 1000;
  const ON = 'edgeSliver';
  const SITE = `sliver:${location.origin}`;
  const TAG = 'orbiter-link-edge';
  const GLYPH = 'M11 2h2v3h-2ZM5 5h14v7H5ZM8 7.5h2.5V10H8ZM13.5 7.5H16V10h-2.5ZM7 13h10v7H7ZM11 15h2v3h-2ZM3 14h3v7H3ZM18 14h3v7h-3Z';
  const PANEL = '#182126', LINE = '1px solid #39484e', ACCENT = '#9be6d5';

  // Put here again by an update, or by the handle being turned off and on. The last copy wins.
  globalThis.orbiterSliverStop?.();
  document.querySelectorAll(TAG).forEach(left => left.remove());

  const gone = new AbortController();
  const { signal } = gone;
  let on = false, site = {}, panel = false, wide = false, drag = null, dragged = false, menu = null, told = null;

  const style = (node, rules) => {
    // The site's own stylesheet reaches the host, and `important` in a style attribute outranks it.
    for (const [name, value] of Object.entries(rules)) node.style.setProperty(name, String(value), 'important');
    return node;
  };
  const make = (tag, rules) => style(document.createElement(tag), { all: 'initial', 'box-sizing': 'border-box', ...rules });

  const host = make(TAG, { display: 'none' });
  const root = host.attachShadow({ mode: 'closed' });
  const handle = make('div', { position: 'absolute', inset: 0, display: 'grid', 'place-items': 'center', background: PANEL, cursor: 'pointer', 'touch-action': 'none', 'user-select': 'none' });
  handle.setAttribute('role', 'button');
  handle.setAttribute('aria-label', 'Open Orbiter Link');
  const bar = make('div', { width: '2px', height: '20px', background: ACCENT });
  const robot = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  for (const [name, value] of Object.entries({ viewBox: '0 0 24 24', width: 18, height: 18, 'aria-hidden': 'true' })) robot.setAttribute(name, value);
  for (const [name, value] of Object.entries({ fill: ACCENT, 'fill-rule': 'evenodd', d: GLYPH })) path.setAttribute(name, value);
  robot.append(path);
  handle.append(bar, robot);
  root.append(handle);

  const side = () => site.side === 'left' ? 'left' : 'right';
  const room = () => Math.max(0, innerHeight - HEIGHT);
  const top = () => Math.round((Number.isFinite(site.y) ? Math.min(1, Math.max(0, site.y)) : .5) * room());

  /** The page's own scrollbar is outside what `fixed` measures from. Chat sites scroll a box inside
   *  the page instead, and its scrollbar is not. */
  function scrollbar() {
    const x = side() === 'left' ? 0 : document.documentElement.clientWidth - 1;
    let widest = 0;
    for (const y of [top(), top() + HEIGHT - 1]) {
      for (const node of document.elementsFromPoint(x, y)) {
        if (node === host || node === document.documentElement) continue;
        const css = getComputedStyle(node);
        if (!/auto|scroll/.test(css.overflowY)) continue;
        const left = node.clientLeft - parseFloat(css.borderLeftWidth);
        const both = node.offsetWidth - node.clientWidth - parseFloat(css.borderLeftWidth) - parseFloat(css.borderRightWidth);
        widest = Math.max(widest, side() === 'left' ? left : both - left);
      }
    }
    return Math.max(0, widest);
  }

  const wanted = () => on && !site.hidden;

  function draw() {
    const shown = wanted() && !panel && !document.fullscreenElement;
    if (shown && !host.isConnected) document.documentElement.append(host);
    if (!shown) {
      closeMenu();
      // Taken away from under the pointer, it is never told that the pointer left.
      wide = false;
    }
    const open = wide || !!drag || !!menu;
    const [edge, other] = side() === 'left' ? ['left', 'right'] : ['right', 'left'];
    style(host, {
      display: shown ? 'block' : 'none', position: 'fixed', 'z-index': 2147483647,
      top: `${top()}px`, width: `${open ? HOVER : REST}px`, height: `${HEIGHT}px`,
      [edge]: `${shown ? scrollbar() : 0}px`, [other]: 'auto',
    });
    style(handle, { border: LINE, [`border-${edge}`]: '0' });
    style(bar, { display: open ? 'none' : 'block' });
    style(robot, { display: open ? 'block' : 'none' });
  }

  function save(patch) {
    site = { ...site, ...patch };
    draw();
    tell();
    void api.storage.local.set({ [SITE]: site });
  }

  /** Whether this tab has a handle of its own, for the desktop, whose handle would be the second one.
   *  Full screen and an open panel leave it standing: the browser still has Orbiter in hand. */
  function tell(again = false) {
    // The extension was updated or removed, and this copy can no longer reach it.
    if (!api.runtime?.id) return stop();
    const up = wanted() && document.visibilityState === 'visible';
    if (up === told && !(again && up)) return;
    told = up;
    api.runtime.sendMessage({ type: 'sliver-up', up }).then(answer => {
      if (!answer || answer.panel === panel) return;
      panel = answer.panel;
      draw();
    }).catch(() => { /* The worker is being replaced. The next beat finds the new one. */ });
  }

  function closeMenu() {
    menu?.remove();
    menu = null;
  }

  function openMenu() {
    closeMenu();
    const away = side() === 'left' ? 'right' : 'left';
    menu = make('div', {
      position: 'absolute', [side()]: `${HOVER}px`, [top() > room() / 2 ? 'bottom' : 'top']: 0, display: 'grid',
      background: PANEL, border: LINE, padding: '4px 0',
    });
    menu.setAttribute('role', 'menu');
    for (const [label, act] of [
      [`Move to the ${away} edge`, () => save({ side: away })],
      ['Hide on this site', () => save({ hidden: true })],
    ]) {
      const item = make('div', { padding: '7px 14px', color: '#e8eeee', font: '13px system-ui, sans-serif', 'white-space': 'nowrap', cursor: 'pointer' });
      item.setAttribute('role', 'menuitem');
      item.textContent = label;
      item.addEventListener('pointerenter', () => style(item, { background: '#26343a' }));
      item.addEventListener('pointerleave', () => style(item, { background: 'transparent' }));
      item.addEventListener('click', event => {
        if (!event.isTrusted) return;
        wide = false;
        closeMenu();
        act();
      });
      menu.append(item);
    }
    root.append(menu);
    draw();
  }

  handle.addEventListener('pointerenter', () => { wide = true; draw(); });
  handle.addEventListener('pointerleave', () => { wide = false; draw(); });
  handle.addEventListener('pointerdown', event => {
    if (event.button !== 0) return;
    dragged = false;
    drag = { from: event.clientY, top: top(), moved: false };
    handle.setPointerCapture(event.pointerId);
  });
  handle.addEventListener('pointermove', event => {
    if (!drag) return;
    const by = event.clientY - drag.from;
    drag.moved ||= Math.abs(by) >= TRAVEL;
    if (!drag.moved) return;
    site = { ...site, y: room() ? Math.min(1, Math.max(0, (drag.top + by) / room())) : 0 };
    draw();
  });
  handle.addEventListener('lostpointercapture', () => {
    // The click that ends a drag comes after this.
    dragged = drag?.moved === true;
    drag = null;
    if (dragged) save({});
    else draw();
  });
  handle.addEventListener('click', event => {
    if (!event.isTrusted || dragged) return;
    closeMenu();
    // Sent from inside the click. Chrome carries the click to the worker, and the panel opens on that.
    void api.runtime.sendMessage({ type: 'sliver-open' });
  });
  handle.addEventListener('contextmenu', event => { event.preventDefault(); openMenu(); });
  // A press here is not a press on the page: the composer keeps its focus and its menus stay open.
  root.addEventListener('mousedown', event => event.preventDefault());
  for (const type of ['pointerdown', 'mousedown', 'mouseup', 'click', 'contextmenu']) host.addEventListener(type, event => event.stopPropagation());

  addEventListener('pointerdown', event => { if (menu && event.target !== host) { closeMenu(); draw(); } }, { capture: true, signal });
  addEventListener('keydown', event => {
    if (!menu || event.key !== 'Escape') return;
    event.stopPropagation();
    closeMenu();
    draw();
  }, { capture: true, signal });
  // Closing the panel resizes the page. Nothing else says that it closed, and Chrome lets it go on
  // answering for a moment after.
  let settled;
  addEventListener('resize', () => {
    draw();
    clearTimeout(settled);
    settled = setTimeout(() => tell(true), PANEL_GONE_MS);
  }, { signal });
  document.addEventListener('fullscreenchange', draw, { signal });
  document.addEventListener('visibilitychange', () => tell(), { signal });
  addEventListener('pageshow', () => tell(), { signal });
  addEventListener('pagehide', () => {
    if (told && api.runtime?.id) void api.runtime.sendMessage({ type: 'sliver-up', up: false }).catch(() => {});
    told = null;
  }, { signal });

  const changed = (changes, area) => {
    if (area !== 'local' || !(changes[ON] || changes[SITE])) return;
    if (changes[ON]) on = changes[ON].newValue === true;
    if (changes[SITE] && !drag) site = changes[SITE].newValue ?? {};
    draw();
    tell();
  };
  const heard = message => {
    if (message?.type !== 'sliver-panel') return;
    panel = true;
    draw();
  };
  api.storage.onChanged.addListener(changed);
  api.runtime.onMessage.addListener(heard);
  const beat = setInterval(() => { tell(true); if (host.isConnected) draw(); }, BEAT_MS);

  function stop() {
    gone.abort();
    clearInterval(beat);
    clearTimeout(settled);
    host.remove();
    try {
      api.storage.onChanged.removeListener(changed);
      api.runtime.onMessage.removeListener(heard);
    } catch { /* The extension this came from has gone, and its listeners with it. */ }
  }
  globalThis.orbiterSliverStop = stop;

  void api.storage.local.get([ON, SITE]).then(saved => {
    on = saved[ON] === true;
    site = saved[SITE] ?? {};
    draw();
    tell();
  });
})();
