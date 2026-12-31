import { api, findOrbit, readApps, searchChats, stored } from './orbit.js';
import { splitFindPrompt } from './prime.js';
import { contextKey, pickedContext, previewContext, previewLines, releaseContext, togglePicked } from './index-context.js';
import { NEW_CHATS, providerMark } from './providers.js';
import { highlightPattern, readSearchDraft, seedSearchInput, urlWithoutQuery, writeSearchDraft } from './search-query.js';
import { chatsOfShelf, groupProjectMatches } from './virtual-projects.js';
import { TYPES, activeFilterCount, applyLocalFilters, emptyFilters, tagsIn } from './search-filters.js';
import { linkSurfaceState, signedOutFromImport, signedOutProvider } from './background/link-state.js';
import { openPanel } from './background/surface.js';
import { SETUP_KEY } from './panel.js';
import {
  HIDE_TITLES_KEY, HOME_ORDER_KEY, continueThreads, defersEnter, homeTiles, isNewTabPage, keyboardAction,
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
const filtersButton = byId('filters');
const advanced = byId('advanced');
const filterCount = byId('filter-count');
const applyButton = byId('apply-filters');
const clearButton = byId('clear-filters');
const pinnedBox = byId('pinned');
if (advanced) advanced.hidden = true;
let matches = [];
let selected = -1;
let currentQuery;
let currentPrompt = '';
let contextPicked = [];
let pendingContext = null;
let timer;
let revision = 0;
let surface = linkSurfaceState({});
let filters = emptyFilters();
let draft = emptyFilters();
let facets = null;
let viewingShelf = null;
let shelfChats = [];
let facetFor = { provider: 'all', type: 'all' };
let facetDraft = 0;
let seenTags = [];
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

function paintFilterCount() {
  const n = activeFilterCount(filters);
  if (!filterCount) return;
  filterCount.hidden = n === 0;
  filterCount.textContent = n === 1 ? '1 filter' : `${n} filters`;
  filtersButton?.setAttribute('aria-label', n ? `Advanced search filters, ${filterCount.textContent} active` : 'Advanced search filters');
}

function showAdvanced(open) {
  if (!advanced || !filtersButton) return;
  advanced.hidden = !open;
  filtersButton.setAttribute('aria-expanded', String(open));
  if (open) {
    draft = { ...filters };
    if (pinnedBox) pinnedBox.checked = draft.pinned;
    drawFacets();
  }
}

function draftCounts() {
  // Counts belong to the last search. A draft that changed provider or type must not disable
  // a choice those old numbers no longer describe.
  if (draft.provider !== facetFor.provider || draft.type !== facetFor.type) return null;
  return facets;
}

async function refreshDraftFacets() {
  const mine = ++facetDraft;
  try {
    const port = await findOrbit();
    const { token } = await stored(['token']);
    if (!port || !token || mine !== facetDraft) return;
    const found = await searchChats(port, token, {
      q: currentQuery, provider: draft.provider, type: draft.type, limit: 40, facets: true,
    });
    if (mine !== facetDraft) return;
    facets = found.facets;
    facetFor = { provider: draft.provider, type: draft.type };
    seenTags = tagsIn(found.matches);
    drawFacets();
  } catch { /* The chips stay choosable; Apply still runs the search. */ }
}

function chooseDraft(patch) {
  Object.assign(draft, patch);
  drawFacets();
  if (draft.provider !== facetFor.provider || draft.type !== facetFor.type) void refreshDraftFacets();
}

function drawFacets() {
  const type = draft.type;
  const provider = draft.provider;
  const counted = draftCounts();
  byId('types').replaceChildren(...TYPES.map(([id, label]) =>
    chip(label, counted?.type?.[id], type === id, () => chooseDraft({ type: id }))));
  const counts = counted?.provider ?? {};
  const ids = [...new Set([...Object.keys(counts), provider])].filter(id => id !== 'all')
    .sort((a, b) => (counts[b] ?? 0) - (counts[a] ?? 0) || a.localeCompare(b));
  byId('providers').replaceChildren(
    chip('All providers', counts.all, provider === 'all', () => chooseDraft({ provider: 'all' })),
    ...ids.map(id => chip(NEW_CHATS.find(p => p.id === id)?.name || id, counts[id] ?? (counted ? 0 : null),
      provider === id, () => chooseDraft({ provider: id }), id)),
  );
  const tags = byId('tags');
  if (tags) {
    tags.replaceChildren(
      chip('Any tag', null, !draft.tag, () => { draft.tag = ''; drawFacets(); }),
      ...seenTags.map(tag => chip(tag, null, draft.tag === tag, () => { draft.tag = tag; drawFacets(); })),
    );
  }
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

function recipientName(provider) {
  return NEW_CHATS.find(entry => entry.id === provider)?.name || provider || 'the destination';
}

function hrefOf(item) {
  return item?.url?.startsWith('https://') ? item.url : '';
}

function hostOf(url) {
  try { return new URL(url).hostname.replace(/^www\./, ''); } catch { return ''; }
}

function stamp(item, compact) {
  const time = element('time', relativeTime(item?.updated, Date.now(), compact));
  if (item?.updated) {
    time.dateTime = new Date(item.updated).toISOString();
    time.title = new Date(item.updated).toLocaleString();
  }
  return time;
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
  return !!(currentQuery || currentPrompt || activeFilterCount(filters));
}

function showMode() {
  const on = searching();
  if (home) home.hidden = on;
  if (results) results.hidden = !on;
}

function drawContext() {
  const bar = byId('context-bar');
  if (!bar) return;
  bar.hidden = !contextPicked.length;
  bar.replaceChildren();
  if (contextPicked.length) bar.append('Context: ' + contextPicked.map(item => item.title || item.url).filter(Boolean).join(', ') + '. Use “Use as context” on a row. Nothing leaves until you approve.');
}

function hidePreview() {
  pendingContext = null;
  const box = byId('context-preview');
  if (box) box.hidden = true;
}

function showPreview(preview, proceed) {
  const box = byId('context-preview');
  const body = byId('context-preview-body');
  if (!box || !body) {
    report.textContent = 'The context preview is missing, so nothing was placed. Nothing was sent.';
    return;
  }
  pendingContext = proceed;
  body.replaceChildren(...previewLines(preview).map(text => element('div', text)));
  box.hidden = false;
}

async function paste(item, prompt) {
  const items = pickedContext(contextPicked, contextKey(item));
  const run = async composed => {
    report.textContent = 'Placing the prompt…';
    try {
      const { token, port } = await stored(['token', 'port']);
      const settings = await readApps(port, token);
      const result = await api.runtime.sendMessage({
        type: 'prime', url: item.url, provider: item.provider, prompt: composed,
        settingsKnown: typeof settings.insertDraft === 'boolean',
        insertEnabled: settings.insertDraft === true,
      });
      report.textContent = result.report;
    } catch {
      report.textContent = 'Could not place the prompt. Nothing was sent.';
    }
  };
  if (!items.length) {
    await run(prompt);
    return;
  }
  showPreview(previewContext({ items, recipient: recipientName(item.provider), destination: item.title || '', prompt }), async () => {
    const released = releaseContext({ approved: true, prompt, items });
    hidePreview();
    if (!released.ok) {
      report.textContent = released.report;
      return;
    }
    await run(released.prompt);
  });
}

function buttonsIn(node) {
  const found = [];
  for (const child of node?.children || []) {
    if (child.tagName === 'BUTTON' || child.tag === 'button') found.push(child);
    else found.push(...buttonsIn(child));
  }
  return found;
}

function pasteButton(row) {
  return buttonsIn(row).find(child => child.textContent === 'Open + paste');
}

function matchRow(item, index, pattern) {
  const row = element('article', '');
  row.className = 'result';
  row.classList.toggle('selected', index === selected);
  const name = NEW_CHATS.find(p => p.id === item.provider)?.name || item.provider;
  const tags = item.tags || [];
  const kind = tags.includes('bot') ? 'Bot' : item.type === 'project' ? 'Project' : 'Chat';
  const url = hrefOf(item);
  const host = hostOf(url);
  const source = element('div', '');
  source.className = 'source';
  source.append(providerMark(item.provider), name + ' › ' + kind);
  if (host) source.append(element('small', host));
  source.append(stamp(item, false));
  const heading = element('h2', '');
  heading.className = 'title';
  const link = element(url ? 'a' : 'span', '');
  applyLink(link, item);
  if (url) link.title = url;
  highlight(link, item.title || name + ' ' + kind, pattern);
  heading.append(link);
  row.append(source, heading);
  const detail = [item.note, ...tags].filter(Boolean);
  if (detail.length) {
    const snippet = element('p', '');
    highlight(snippet, detail.join(' · '), pattern);
    row.append(snippet);
  }
  const actions = element('div', '');
  actions.className = 'actions';
  const context = element('button', contextPicked.some(picked => contextKey(picked) === contextKey(item)) ? 'Remove from context' : 'Use as context');
  context.type = 'button';
  context.addEventListener('click', () => {
    contextPicked = togglePicked(contextPicked, item);
    hidePreview();
    drawContext();
    render();
  });
  actions.append(context);
  if ((currentPrompt || pickedContext(contextPicked, contextKey(item)).length) && url && item.type !== 'project') {
    const button = element('button', 'Open + paste');
    button.type = 'button';
    button.addEventListener('click', () => paste(item, currentPrompt));
    actions.append(button);
  }
  row.append(actions);
  return row;
}

function shelfRow(shelf, index, pattern) {
  const row = element('article', '');
  row.className = 'result';
  row.classList.toggle('selected', index === selected);
  const source = element('div', '');
  source.className = 'source';
  for (const id of shelf.providers) source.append(providerMark(id));
  source.append(shelf.providers.map(id => NEW_CHATS.find(p => p.id === id)?.name || id).join(' · ') + ' › Project');
  const heading = element('h2', '');
  heading.className = 'title';
  highlight(heading, shelf.title || 'Saved', pattern);
  const snippet = element('p', '');
  snippet.append(...shelf.members.map(member => {
    const name = NEW_CHATS.find(p => p.id === member.provider)?.name || member.provider;
    const link = element(hrefOf(member) ? 'a' : 'span', name);
    applyLink(link, member);
    return link;
  }));
  const actions = element('div', '');
  actions.className = 'actions';
  const open = element('button', 'Open shelf');
  open.type = 'button';
  open.addEventListener('click', () => { void showShelf(shelf); });
  actions.append(open);
  row.append(source, heading, snippet, actions);
  return row;
}

async function showShelf(shelf) {
  viewingShelf = shelf;
  selected = -1;
  count.textContent = 'Loading chats…';
  try {
    const port = await findOrbit();
    const { token } = await stored(['token']);
    if (!port || !token) {
      showSurface(linkSurfaceState({ port, token }));
      return;
    }
    const found = await searchChats(port, token, { q: shelf.title, provider: filters.provider, type: 'chat', limit: 40 });
    if (viewingShelf !== shelf) return;
    shelfChats = applyLocalFilters(chatsOfShelf(found.matches, shelf, filters.provider), filters);
    count.textContent = shelfChats.length
      ? shelfChats.length + (shelfChats.length === 1 ? ' chat' : ' chats') + ' on this shelf'
      : 'No chats linked yet.';
    render();
  } catch (error) {
    if (viewingShelf !== shelf) return;
    count.textContent = String(error?.message ?? 'Orbiter could not search.');
  }
}

function renderShelf(pattern) {
  const back = element('button', 'All projects');
  back.type = 'button';
  back.addEventListener('click', () => { viewingShelf = null; shelfChats = []; render(); });
  const rows = [back];
  viewingShelf.members.forEach((member, index) => rows.push(matchRow(member, index, pattern)));
  shelfChats.forEach((item, index) => rows.push(matchRow(item, viewingShelf.members.length + index, pattern)));
  results.replaceChildren(...rows);
}

function render() {
  const pattern = highlightPattern(currentQuery);
  if (viewingShelf) {
    renderShelf(pattern);
    return;
  }
  if (filters.type === 'project') {
    const { shelves, rest } = groupProjectMatches(matches);
    const rows = [];
    let index = 0;
    for (const shelf of shelves) {
      rows.push(shelf.members.length > 1 ? shelfRow(shelf, index, pattern) : matchRow(shelf.members[0], index, pattern));
      index += 1;
    }
    for (const item of rest) {
      rows.push(matchRow(item, index, pattern));
      index += 1;
    }
    results.replaceChildren(...rows);
    return;
  }
  results.replaceChildren(...matches.map((item, index) => matchRow(item, index, pattern)));
}

function rowLink(item, compact) {
  const row = element('div', '');
  row.className = 'row';
  const link = element(hrefOf(item) ? 'a' : 'span', '');
  applyLink(link, item);
  const title = element('span', item.title || hrefOf(item) || 'Saved');
  title.className = 'title';
  link.append(title);
  row.append(link, stamp(item, compact));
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
      head.append(providerMark(item.provider), element('span', name), stamp(item, false));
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
    if (!tile.projects.length) projects.append(element('p', `No ${(tile.noun || 'Projects').toLowerCase()} yet`));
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
    const found = await searchChats(port, token, { q: currentQuery, provider: filters.provider, type: filters.type, limit: 40, facets: true });
    if (version !== revision) return;
    seenTags = tagsIn(found.matches);
    matches = applyLocalFilters(found.matches, filters);
    facets = found.facets;
    facetFor = { provider: filters.provider, type: filters.type };
    drawFacets();
    paintFilterCount();
    const beforeFilters = found.matches.length;
    const all = Math.max(matches.length, (!filters.pinned && !filters.tag && facets?.provider?.[filters.provider]) || 0);
    const noun = matches.length === 1 ? 'result' : 'results';
    count.textContent = !matches.length ? 'No results found.'
      : (filters.pinned || filters.tag) && beforeFilters > matches.length
        ? 'Showing ' + matches.length + ' ' + noun + ' (' + beforeFilters + ' before filters)'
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
      count.textContent = 'This Orbiter cannot filter by ' + filters.type + ' yet. Update Orbiter.';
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
  if (pendingContext) hidePreview();
  stripQueryFromUrl();
  const at = raw.indexOf('>');
  mirror.replaceChildren(at < 0 ? raw : raw.slice(0, at));
  if (at >= 0) mirror.append(element('span', raw.slice(at)));
  input.rows = 1;
  input.rows = Math.min(5, Math.ceil((input.scrollHeight - 24) / 24));
  mirror.scrollTop = input.scrollTop;
  byId('cue').textContent = prompt ? 'Prompt primed · paste only (never sends)' : '';
  report.textContent = '';
  const queryChanged = currentQuery !== query;
  const promptChanged = currentPrompt !== prompt;
  const wasSearching = searching();
  currentPrompt = prompt;
  // Same query and the same home-or-results view: redraw so Open + paste appears or leaves.
  // A prompt with no search terms still has to leave home, and clearing it has to put home back.
  if (!immediate && !queryChanged && wasSearching === searching()) {
    if (promptChanged && wasSearching) render();
    return;
  }
  currentQuery = query;
  selected = -1;
  viewingShelf = null;
  shelfChats = [];
  matches = [];
  results.replaceChildren();
  hideActions();
  showMode();
  clearTimeout(timer);
  const version = ++revision;
  if (immediate) drawFacets();
  if (!searching()) {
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
  if (event.key === 'Escape' && advanced && advanced.hidden === false) {
    event.preventDefault();
    showAdvanced(false);
    return;
  }
  if ((event.key === 'Enter') && defersEnter(event.target, input)) return;
  const action = keyboardAction(event, {
    mode: searching() ? 'search' : 'home',
    inField: event.target === input || document.activeElement === input,
    tileCount: tiles.length,
    resultCount: searching() ? results.children.length : tiles.length,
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
      results.children[selected]?.classList?.remove('selected');
      selected = action.selected;
      const row = results.children[selected];
      row?.classList?.add('selected');
      row?.scrollIntoView?.({ block: 'nearest' });
    } else {
      homeSelected = action.selected;
    }
    return;
  }
  if (action.type === 'resume' || action.type === 'open-background') {
    event.preventDefault();
    if (searching()) {
      const row = results.children[Math.max(0, selected)];
      if (action.type === 'resume') {
        const paste = pasteButton(row);
        if (paste) {
          paste.click();
          return;
        }
        const link = row?.querySelector?.('a');
        if (link) {
          link.click();
          return;
        }
      }
    }
    activate(currentItem(), action.type === 'open-background');
  }
}

function applyDraft() {
  if (pinnedBox) draft.pinned = pinnedBox.checked === true;
  filters = { ...draft };
  paintFilterCount();
  showAdvanced(false);
  update(true);
}

function clearFilters() {
  draft = emptyFilters();
  filters = emptyFilters();
  if (pinnedBox) pinnedBox.checked = false;
  paintFilterCount();
  showAdvanced(false);
  update(true);
}

byId('context-cancel')?.addEventListener('click', () => {
  hidePreview();
  report.textContent = 'Nothing was placed. Nothing was sent.';
});
byId('context-approve')?.addEventListener('click', () => {
  const proceed = pendingContext;
  if (proceed) void proceed();
});

input.addEventListener('scroll', () => { mirror.scrollTop = input.scrollTop; });
input.addEventListener('input', () => update());
retry.addEventListener('click', () => update(true));
filtersButton?.addEventListener('click', () => showAdvanced(advanced.hidden !== false));
applyButton?.addEventListener('click', applyDraft);
clearButton?.addEventListener('click', clearFilters);
pinnedBox?.addEventListener('change', () => { draft.pinned = pinnedBox.checked === true; });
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
  byId('hide-titles')?.setAttribute('aria-pressed', hideTitles ? 'true' : 'false');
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
  paintFilterCount();
  update(true);
}

void boot();
