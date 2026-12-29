import { api, findOrbit, readApps, searchChats, stored } from './orbit.js';
import { splitFindPrompt } from './prime.js';
import { NEW_CHATS, providerMark } from './providers.js';
import { highlightPattern, readSearchDraft, seedSearchInput, urlWithoutQuery, writeSearchDraft } from './search-query.js';
import { linkSurfaceState, signedOutFromImport, signedOutProvider } from './background/link-state.js';
import { openPanel } from './background/surface.js';
import { SETUP_KEY } from './panel.js';
import {
  HIDE_TITLES_KEY, HOME_ORDER_KEY, continueThreads, homeTiles, isNewTabPage, keyboardAction,
  linkTarget, moveProvider, projectNoun, providerOrder, relativeTime,
} from './search-home.js';

const byId = id => document.getElementById(id);
const input = byId('query');
const mirror = byId('mirror');
const results = byId('results');
const count = byId('count');
const retry = byId('retry');
const pair = byId('pair');
const signIn = byId('sign-in');
const report = byId('report');
const home = byId('home');
const facetsNav = byId('facets');
let matches = [];
let selected = -1;
let currentQuery;
let currentPrompt = '';
let timer;
let revision = 0;
let surface = linkSurfaceState({});
const TYPES = [['all', 'All'], ['chat', 'Chats'], ['project', 'Projects'], ['bot', 'Bots']];
let type = 'all';
let provider = 'all';
let facets = null;
let newtab = false;
let hideTitles = false;
let order = NEW_CHATS.map(entry => entry.id);
let tiles = [];
let continueRows = [];
let homeSelected = -1;
let pane = 'chats';

function element(tag, text) {
  const node = document.createElement(tag);
  if (text != null) node.textContent = text;
  return node;
}

function highlight(node, text, pattern) {
  if (!pattern) return node.append(text);
  text.split(pattern).forEach((part, i) => node.append(i % 2 ? element('mark', part) : part));
}

function chip(label, total, on, pick, markId) {
  const button = element('button', '');
  button.type = 'button';
  if (markId) button.append(providerMark(markId));
  button.append(label);
  if (total != null) button.append(element('small', String(total)));
  button.setAttribute('aria-pressed', on ? 'true' : 'false');
  button.disabled = total === 0 && !on;
  button.addEventListener('click', pick);
  return button;
}

function drawFacets() {
  byId('types').replaceChildren(...TYPES.map(([id, label]) =>
    chip(label, facets?.type?.[id], type === id, () => { type = id; update(true); })));
  const counts = facets?.provider ?? {};
  const ids = [...new Set([...Object.keys(counts), provider])].filter(id => id !== 'all')
    .sort((a, b) => (counts[b] ?? 0) - (counts[a] ?? 0) || a.localeCompare(b));
  byId('providers').replaceChildren(
    chip('All providers', counts.all, provider === 'all', () => { provider = 'all'; update(true); }),
    ...ids.map(id => chip(NEW_CHATS.find(p => p.id === id)?.name || id, counts[id] ?? (facets ? 0 : null),
      provider === id, () => { provider = id; update(true); }, id)),
  );
}

function hideActions() {
  retry.hidden = true;
  if (pair) pair.hidden = true;
  if (signIn) signIn.hidden = true;
}

function showSurface(state) {
  surface = state;
  hideActions();
  if (state.kind === 'ready') return;
  count.textContent = state.message;
  if (state.action === 'retry') retry.hidden = false;
  if (state.action === 'pair' && pair) pair.hidden = false;
  if (state.action === 'sign-in' && signIn) {
    signIn.hidden = false;
    signIn.textContent = state.actionLabel;
    signIn.dataset ??= {};
    signIn.dataset.url = state.provider?.url ?? '';
  }
}

async function paste(item, prompt) {
  report.textContent = 'Placing the prompt…';
  try {
    const { token, port } = await stored(['token', 'port']);
    const settings = await readApps(port, token);
    const result = await api.runtime.sendMessage({
      type: 'prime', url: item.url, provider: item.provider, prompt,
      settingsKnown: typeof settings.insertDraft === 'boolean',
      insertEnabled: settings.insertDraft === true,
    });
    report.textContent = result.report;
  } catch {
    report.textContent = 'Could not place the prompt. Nothing was sent.';
  }
}

function hrefOf(item) {
  return item?.url?.startsWith('https://') ? item.url : '';
}

function applyLink(link, item) {
  const url = hrefOf(item);
  if (!url) return;
  link.href = url;
  link.target = linkTarget(newtab);
  link.rel = 'noopener noreferrer';
}

function openBackground(item) {
  const url = hrefOf(item);
  if (!url) return;
  if (api?.tabs?.create) void api.tabs.create({ url, active: false });
  else window.open(url, '_blank', 'noopener');
}

function searching() {
  return !!(currentQuery || currentPrompt);
}

function showMode() {
  const on = searching();
  if (home) home.hidden = on;
  if (results) results.hidden = !on;
  if (facetsNav) facetsNav.hidden = !on;
  if (byId('continue')) byId('continue').hidden = on;
}

function render() {
  const pattern = highlightPattern(currentQuery);
  results.replaceChildren(...matches.map((item, index) => {
    const row = element('article', '');
    row.className = 'result';
    row.classList.toggle('selected', index === selected);
    const name = NEW_CHATS.find(p => p.id === item.provider)?.name || item.provider;
    const tags = item.tags || [];
    const kind = tags.includes('bot') ? 'Bot' : item.type === 'project' ? 'Project' : 'Chat';
    const url = hrefOf(item);
    const path = url.slice(8).replace('/', ' › ');
    const source = element('div', '');
    source.className = 'source';
    source.append(providerMark(item.provider), name + ' › ' + kind, element('small', path));
    const heading = element('h2', '');
    heading.className = 'title';
    const link = element(url ? 'a' : 'span', '');
    applyLink(link, item);
    highlight(link, item.title || url || name, pattern);
    heading.append(link);
    const snippet = element('p', '');
    highlight(snippet, [item.note, ...tags, name, url].filter(Boolean).join(' · '), pattern);
    row.append(source, heading, snippet);
    if (currentPrompt && url && item.type !== 'project') {
      const button = element('button', 'Open + paste');
      button.addEventListener('click', () => paste(item, currentPrompt));
      row.append(button);
    }
    return row;
  }));
}

function rowLink(item, compact) {
  const row = element('div', '');
  row.className = 'row';
  const link = element(hrefOf(item) ? 'a' : 'span', '');
  applyLink(link, item);
  const title = element('span', item.title || hrefOf(item) || 'Saved');
  title.className = 'title';
  link.append(title);
  const time = element('time', relativeTime(item.updated, Date.now(), compact));
  if (item.updated) time.dateTime = new Date(item.updated).toISOString();
  time.title = item.updated ? new Date(item.updated).toLocaleString() : '';
  row.append(link, time);
  return row;
}

function drawHome(model) {
  tiles = model.tiles;
  continueRows = model.continue;
  const strip = byId('continue');
  const tileRoot = byId('tiles');
  const gone = byId('disconnected');
  if (!strip || !tileRoot || !gone) return;
  strip.replaceChildren();
  if (continueRows.length) {
    const label = element('p', 'Continue');
    label.className = 'continue-label';
    const cards = element('div', '');
    cards.className = 'continue-strip';
    continueRows.forEach((item, index) => {
      const card = element('article', '');
      card.className = 'continue-card' + (index === 0 ? ' primary' : '');
      const head = element('header', '');
      const name = NEW_CHATS.find(p => p.id === item.provider)?.name || item.provider;
      head.append(providerMark(item.provider), element('span', name), element('span', relativeTime(item.updated, Date.now(), false)));
      const heading = element('h2', '');
      heading.className = 'title';
      const link = element(hrefOf(item) ? 'a' : 'span', '');
      applyLink(link, item);
      link.append(element('span', item.title || 'Saved'));
      heading.append(link);
      card.append(head, heading);
      if (index === 0 && item.note) card.append(element('p', item.note));
      cards.append(card);
    });
    strip.append(label, cards);
  }
  const grid = element('div', '');
  grid.className = 'tiles';
  tiles.forEach((tile, index) => {
    const card = element('article', '');
    card.className = 'tile';
    card.dataset.provider = tile.provider.id;
    card.tabIndex = -1;
    const head = element('header', '');
    const title = element('h2', tile.provider.name);
    head.append(providerMark(tile.provider.id), title, element('small', String(index + 1)));
    const cols = element('div', '');
    cols.className = 'cols';
    cols.dataset.pane = pane;
    const chats = element('div', '');
    chats.className = 'chats';
    chats.append(element('h3', 'Chats'));
    if (!tile.chats.length) chats.append(element('p', 'No chats yet'));
    else tile.chats.forEach(item => chats.append(rowLink(item, true)));
    const projects = element('div', '');
    projects.className = 'projects';
    projects.append(element('h3', tile.noun || projectNoun(tile.provider.id)));
    if (!tile.projects.length) projects.append(element('p', `No ${ (tile.noun || 'Projects').toLowerCase() } yet`));
    else tile.projects.forEach(item => projects.append(rowLink(item, true)));
    const toggle = element('div', '');
    toggle.className = 'switch';
    for (const [id, label] of [['chats', 'Chats'], ['projects', tile.noun]]) {
      const button = element('button', label);
      button.type = 'button';
      button.setAttribute('aria-pressed', pane === id ? 'true' : 'false');
      button.addEventListener('click', () => { pane = id; drawHome(model); });
      toggle.append(button);
    }
    cols.append(chats, projects);
    card.append(head, toggle, cols);
    if (tile.signedOut) {
      const banner = element('div', '');
      banner.className = 'banner';
      const when = tile.lastSync ? relativeTime(tile.lastSync, Date.now(), false) : 'an earlier sync';
      banner.append(element('span', `Signed out. Last sync ${when}.`));
      const button = element('button', 'Reconnect');
      button.type = 'button';
      button.className = 'reconnect';
      button.addEventListener('click', () => {
        if (tile.provider.url) void api.tabs?.create?.({ url: tile.provider.url });
      });
      banner.append(button);
      card.append(banner);
    } else if (tile.indexing) {
      const banner = element('div', '');
      banner.className = 'banner';
      banner.append(element('span', 'Indexing… titles appear as they arrive.'));
      card.append(banner);
    }
    grid.append(card);
  });
  tileRoot.replaceChildren(grid);
  gone.replaceChildren();
  if (model.disconnected.length) {
    gone.className = 'disconnected';
    gone.append(element('strong', 'Not connected'));
    for (const provider of model.disconnected) {
      const link = element('a', provider.name);
      link.href = provider.url;
      link.target = linkTarget(newtab);
      link.rel = 'noopener noreferrer';
      gone.append(link);
    }
  }
}

async function loadHome(version) {
  try {
    const port = await findOrbit();
    const saved = await stored(['token', 'import', HOME_ORDER_KEY, HIDE_TITLES_KEY]);
    if (version !== revision) return;
    const state = linkSurfaceState({ port, token: saved.token });
    if (state.kind !== 'ready') {
      showSurface(state);
      return;
    }
    hideActions();
    order = providerOrder(saved[HOME_ORDER_KEY], NEW_CHATS);
    hideTitles = saved[HIDE_TITLES_KEY] === true;
    document.body?.classList?.toggle('hide-titles', hideTitles);
    byId('hide-titles')?.setAttribute('aria-pressed', hideTitles ? 'true' : 'false');
    const chats = {};
    const projects = {};
    const recent = await searchChats(port, saved.token, { q: '', provider: 'all', type: 'chat', limit: 40 });
    await Promise.all(NEW_CHATS.map(async entry => {
      const [chatHits, projectHits] = await Promise.all([
        searchChats(port, saved.token, { q: '', provider: entry.id, type: 'chat', limit: 40 }),
        searchChats(port, saved.token, { q: '', provider: entry.id, type: 'project', limit: 40 }),
      ]);
      chats[entry.id] = chatHits.matches;
      projects[entry.id] = projectHits.matches;
    }));
    if (version !== revision) return;
    const model = homeTiles({
      catalog: NEW_CHATS, order, chats, projects, importState: saved.import,
    });
    model.continue = continueThreads(recent.matches);
    drawHome(model);
    count.textContent = '';
    const sync = byId('sync');
    if (sync) {
      const at = Number(saved.import?.at);
      sync.textContent = saved.import?.running ? 'Indexing…'
        : at ? `Synced ${relativeTime(at, Date.now(), false)}` : '';
    }
    const signedOut = signedOutProvider((await api.tabs?.query?.({ active: true, lastFocusedWindow: true }).catch(() => []))?.[0]?.url)
      ?? signedOutFromImport(saved.import);
    if (signIn) signIn.hidden = true;
  } catch (error) {
    if (version !== revision) return;
    const message = String(error?.message ?? '');
    if (/pair/i.test(message)) {
      showSurface(linkSurfaceState({ port: 1, token: null }));
      return;
    }
    showSurface(linkSurfaceState({ port: null, token: null }));
  }
}

async function search(version) {
  try {
    const port = await findOrbit();
    const { token, import: importState } = await stored(['token', 'import']);
    if (version !== revision) return;
    const state = linkSurfaceState({ port, token });
    if (state.kind !== 'ready') {
      showSurface(state);
      return;
    }
    hideActions();
    const found = await searchChats(port, token, { q: currentQuery, provider, type, limit: 40, facets: true });
    if (version !== revision) return;
    matches = found.matches;
    facets = found.facets;
    drawFacets();
    const all = Math.max(matches.length, facets?.provider?.[provider] ?? 0);
    count.textContent = !matches.length ? 'No results found.'
      : 'Showing ' + matches.length + (all > matches.length ? ' of ' + all : '') + (all === 1 ? ' result' : ' results');
    selected = matches.length ? 0 : -1;
    render();
    const signedOut = signedOutProvider((await api.tabs?.query?.({ active: true, lastFocusedWindow: true }).catch(() => []))?.[0]?.url)
      ?? signedOutFromImport(importState);
    if (signedOut && signIn) {
      signIn.hidden = false;
      signIn.textContent = `Sign in to ${signedOut.name}`;
      signIn.dataset ??= {};
      signIn.dataset.url = signedOut.url ?? '';
    }
  } catch (error) {
    if (version !== revision) return;
    const message = String(error?.message ?? '');
    if (/pair/i.test(message)) {
      showSurface(linkSurfaceState({ port: 1, token: null }));
      return;
    }
    if (/^Unknown type/.test(message)) {
      count.textContent = 'This Orbiter cannot filter by ' + type + ' yet. Update Orbiter.';
      return;
    }
    showSurface(linkSurfaceState({ port: null, token: null }));
  }
}

function stripQueryFromUrl() {
  const next = urlWithoutQuery(location.href);
  if (next.href !== new URL(location.href).href) history.replaceState(null, '', next);
}

function update(immediate = false) {
  const raw = input.value;
  writeSearchDraft(globalThis.sessionStorage, raw);
  const { query, prompt } = splitFindPrompt(raw);
  stripQueryFromUrl();
  const at = raw.indexOf('>');
  mirror.replaceChildren(at < 0 ? raw : raw.slice(0, at));
  if (at >= 0) mirror.append(element('span', raw.slice(at)));
  input.rows = 1;
  input.rows = Math.min(5, Math.ceil((input.scrollHeight - 24) / 24));
  mirror.scrollTop = input.scrollTop;
  byId('cue').textContent = prompt ? 'Prompt primed · paste only (never sends)' : '';
  report.textContent = '';
  const changedMode = !!currentPrompt !== !!prompt;
  currentPrompt = prompt;
  if (!immediate && currentQuery === query) {
    if (changedMode) render();
    return;
  }
  currentQuery = query;
  selected = -1;
  matches = [];
  results.replaceChildren();
  hideActions();
  showMode();
  clearTimeout(timer);
  const version = ++revision;
  if (immediate) drawFacets();
  if (!query && !prompt) {
    count.textContent = '';
    if (immediate) void loadHome(version);
    else timer = setTimeout(() => loadHome(version), 180);
    return;
  }
  count.textContent = 'Searching…';
  if (immediate) void search(version);
  else timer = setTimeout(() => search(version), 180);
}

function currentItem() {
  if (searching()) return matches[Math.max(0, selected)];
  if (homeSelected >= 0 && tiles[homeSelected]) return tiles[homeSelected].chats[0] || tiles[homeSelected].projects[0];
  return continueRows[0];
}

function activate(item, background) {
  if (!item) return;
  if (currentPrompt && hrefOf(item) && item.type !== 'project') {
    void paste(item, currentPrompt);
    return;
  }
  if (background) {
    openBackground(item);
    return;
  }
  const url = hrefOf(item);
  if (!url) return;
  if (newtab) location.href = url;
  else if (api?.tabs?.create) void api.tabs.create({ url });
  else window.open(url, '_blank', 'noopener');
}

function onKey(event) {
  const action = keyboardAction(event, {
    mode: searching() ? 'search' : 'home',
    inField: event.target === input || document.activeElement === input,
    tileCount: tiles.length,
    resultCount: matches.length,
    selected: searching() ? selected : homeSelected,
  });
  if (!action) return;
  if (action.type === 'focus') {
    event.preventDefault();
    input.focus();
    return;
  }
  if (action.type === 'clear') {
    event.preventDefault();
    input.value = input.value.includes('>') ? splitFindPrompt(input.value).query : '';
    update();
    return;
  }
  if (action.type === 'jump') {
    event.preventDefault();
    homeSelected = action.index;
    const tile = document.querySelector?.(`.tile[data-provider="${tiles[action.index]?.provider.id}"]`);
    tile?.focus?.();
    tile?.scrollIntoView?.({ block: 'nearest' });
    return;
  }
  if (action.type === 'move') {
    event.preventDefault();
    if (searching()) {
      results.children[selected]?.classList.remove('selected');
      selected = action.selected;
      const row = results.children[selected];
      row?.classList.add('selected');
      row?.scrollIntoView({ block: 'nearest' });
    } else {
      homeSelected = action.selected;
    }
    return;
  }
  if (action.type === 'resume' || action.type === 'open-background') {
    event.preventDefault();
    if (searching()) {
      const row = results.children[Math.max(0, selected)];
      if (action.type === 'resume' && currentPrompt) {
        const button = row?.querySelector('button');
        if (button) {
          button.click();
          return;
        }
      }
      if (action.type === 'resume') {
        const link = row?.querySelector('a');
        if (link) {
          link.click();
          return;
        }
      }
    }
    activate(currentItem(), action.type === 'open-background');
  }
}

input.addEventListener('scroll', () => { mirror.scrollTop = input.scrollTop; });
input.addEventListener('input', () => update());
retry.addEventListener('click', () => update(true));
let windowId;
void api.windows?.getCurrent?.().then(here => { windowId = here?.id; }, () => {});

pair?.addEventListener('click', async () => {
  try {
    const opened = openPanel(windowId);
    await api.storage.session.set({ [SETUP_KEY]: true });
    await opened;
    count.textContent = 'Pair this browser in the side panel that just opened, under Settings.';
  } catch {
    void api.storage.session.remove(SETUP_KEY);
    try {
      await api.action.openPopup();
    } catch {
      count.textContent = 'Click the Orbiter Link icon in the toolbar, open Settings there, and pair this browser.';
    }
  }
  pair.hidden = false;
});
signIn?.addEventListener('click', () => {
  const url = signIn.dataset?.url;
  if (typeof url === 'string' && url.startsWith('https://')) void api.tabs.create({ url });
});
input.addEventListener('keydown', event => {
  if (event.shiftKey && event.key !== 'Escape') return;
  onKey(event);
});
document.addEventListener?.('keydown', event => {
  if (event.target === input) return;
  onKey(event);
});

byId('hide-titles')?.addEventListener('click', async () => {
  hideTitles = !hideTitles;
  document.body?.classList?.toggle('hide-titles', hideTitles);
  byId('hide-titles').setAttribute('aria-pressed', hideTitles ? 'true' : 'false');
  await api.storage?.local?.set?.({ [HIDE_TITLES_KEY]: hideTitles });
});

byId('customize')?.addEventListener('click', () => {
  const box = byId('order');
  if (!box) return;
  box.hidden = !box.hidden;
  if (box.hidden) return;
  const draw = () => {
    const list = element('ol', '');
    providerOrder(order, NEW_CHATS).forEach(id => {
      const provider = NEW_CHATS.find(entry => entry.id === id);
      const item = element('li', '');
      item.append(element('span', provider.name));
      const up = element('button', 'Up');
      const down = element('button', 'Down');
      up.type = down.type = 'button';
      up.addEventListener('click', async () => {
        order = moveProvider(order, id, -1);
        await api.storage.local.set({ [HOME_ORDER_KEY]: order });
        draw();
        update(true);
      });
      down.addEventListener('click', async () => {
        order = moveProvider(order, id, 1);
        await api.storage.local.set({ [HOME_ORDER_KEY]: order });
        draw();
        update(true);
      });
      item.append(up, down);
      list.append(item);
    });
    box.replaceChildren(element('strong', 'Tile order'), list);
  };
  draw();
});

async function boot() {
  newtab = isNewTabPage(location, api.runtime?.getManifest?.());
  const saved = await stored(['pendingSearch']);
  const pending = typeof saved.pendingSearch === 'string' ? saved.pendingSearch : '';
  const fromUrl = new URLSearchParams(location.search).get('q') || '';
  input.value = seedSearchInput({
    pending,
    draft: readSearchDraft(globalThis.sessionStorage),
    fromUrl,
  });
  if (pending) await api.storage.local.remove('pendingSearch');
  writeSearchDraft(globalThis.sessionStorage, input.value);
  stripQueryFromUrl();
  update(true);
}

void boot();
