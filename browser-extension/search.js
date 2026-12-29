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

const byId = id => document.getElementById(id);
const input = byId('query');
const mirror = byId('mirror');
const results = byId('results');
const count = byId('count');
const retry = byId('retry');
const pair = byId('pair');
const signIn = byId('sign-in');
const report = byId('report');
const filtersButton = byId('filters');
const advanced = byId('advanced');
const filterCount = byId('filter-count');
const applyButton = byId('apply-filters');
const pinnedBox = byId('pinned');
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

function element(tag, text) {
  const node = document.createElement(tag);
  node.textContent = text;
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
  // No number from an Orbiter that does not count; a zero that is not the one in use cannot be chosen.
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

function matchRow(item, index, pattern) {
  const row = element('article', '');
  row.className = 'ui-result-row ui-result-row--borderless';
  row.classList.toggle('selected', index === selected);
  const provider = NEW_CHATS.find(p => p.id === item.provider)?.name || item.provider;
  const tags = item.tags || [];
  const kind = tags.includes('bot') ? 'Bot' : item.type === 'project' ? 'Project' : 'Chat';
  const url = item.url?.startsWith('https://') ? item.url : '';
  const path = url.slice(8).replace('/', ' › ');
  const source = element('div', '');
  source.className = 'source';
  source.append(providerMark(item.provider), provider + ' › ' + kind, element('small', path));
  const heading = element('h2', '');
  const link = element(url ? 'a' : 'span', '');
  if (url) {
    link.href = url;
    link.target = '_blank';
    link.rel = 'noopener noreferrer';
  }
  highlight(link, item.title || url || provider, pattern);
  heading.append(link);
  const snippet = element('p', '');
  highlight(snippet, [item.note, ...tags, provider, url].filter(Boolean).join(' · '), pattern);
  row.append(source, heading, snippet);
  const context = element('button', contextPicked.some(picked => contextKey(picked) === contextKey(item)) ? 'Remove from context' : 'Use as context');
  context.addEventListener('click', () => {
    contextPicked = togglePicked(contextPicked, item);
    hidePreview();
    drawContext();
    render();
  });
  row.append(context);
  if ((currentPrompt || pickedContext(contextPicked, contextKey(item)).length) && url && item.type !== 'project') {
    const button = element('button', 'Open + paste');
    button.addEventListener('click', () => paste(item, currentPrompt));
    row.append(button);
  }
  return row;
}

function shelfRow(shelf, index, pattern) {
  const row = element('article', '');
  row.className = 'ui-result-row ui-result-row--borderless';
  row.classList.toggle('selected', index === selected);
  const source = element('div', '');
  source.className = 'source';
  for (const id of shelf.providers) source.append(providerMark(id));
  source.append(shelf.providers.map(id => NEW_CHATS.find(p => p.id === id)?.name || id).join(' · ') + ' › Project');
  const heading = element('h2', '');
  highlight(heading, shelf.title || 'Saved', pattern);
  const snippet = element('p', '');
  snippet.append(...shelf.members.map(member => {
    const url = member.url?.startsWith('https://') ? member.url : '';
    const name = NEW_CHATS.find(p => p.id === member.provider)?.name || member.provider;
    const link = element(url ? 'a' : 'span', name);
    if (url) {
      link.href = url;
      link.target = '_blank';
      link.rel = 'noopener noreferrer';
    }
    return link;
  }));
  const open = element('button', 'Open shelf');
  open.addEventListener('click', () => { void showShelf(shelf); });
  row.append(source, heading, snippet, open);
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

async function search(version) {
  try {
    const port = await findOrbit();
    const { token, import: importState } = await stored(['token', 'import']);
    if (version !== revision) return;
    // Saved-chat search only needs Orbiter and a pairing token. A provider sign-in warning
    // from the last import is a notice, not a reason to skip the local index.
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
    // The service total counts the entire library, including unrelated rows. The facet count is
    // this search under both filters, so it says how many the page of forty left out.
    const all = Math.max(matches.length, (!filters.pinned && !filters.tag && facets?.provider?.[filters.provider]) || 0);
    count.textContent = !matches.length ? 'No results found.'
      : 'Showing ' + matches.length + (all > matches.length ? ' of ' + all : '') + (all === 1 ? ' result' : ' results');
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
    // An Orbiter from before the Bots scope answers 400. That is not "Orbiter isn't running".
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
  // Keep textarea wrapping and scroll offsets aligned with the cyan text behind it.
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
  viewingShelf = null;
  shelfChats = [];
  matches = [];
  results.replaceChildren();
  hideActions();
  count.textContent = 'Searching…';
  clearTimeout(timer);
  const version = ++revision;
  if (immediate) drawFacets();
  if (immediate) void search(version);
  else timer = setTimeout(() => search(version), 180);
}

function applyDraft() {
  if (pinnedBox) draft.pinned = pinnedBox.checked === true;
  filters = { ...draft };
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
pinnedBox?.addEventListener('change', () => { draft.pinned = pinnedBox.checked === true; });
// Asked for ahead of the click: opening the panel after an await has lost the gesture it needs.
let windowId;
void api.windows?.getCurrent?.().then(here => { windowId = here?.id; }, () => {});

pair?.addEventListener('click', async () => {
  // Pairing lives in the side panel's Settings. The toolbar opens the panel by default, so there
  // may be no popup to open (#394).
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
  if (event.isComposing || event.shiftKey) return;
  if (event.key === 'Escape') {
    event.preventDefault();
    if (advanced && advanced.hidden === false) return showAdvanced(false);
    input.value = input.value.includes('>') ? splitFindPrompt(input.value).query : '';
    update();
  } else if (event.key === 'Enter') {
    event.preventDefault();
    const row = results.children[Math.max(0, selected)];
    const paste = [...(row?.children || [])].find(child => child.tagName === 'BUTTON' && child.textContent === 'Open + paste')
      || [...(row?.children || [])].find(child => child.tag === 'button' && child.textContent === 'Open + paste');
    const action = paste || row?.querySelector('a');
    action?.click();
  } else if (results.children.length && ['ArrowUp', 'ArrowDown'].includes(event.key)) {
    event.preventDefault();
    results.children[selected]?.classList.remove('selected');
    const last = results.children.length - 1;
    selected = event.key === 'ArrowDown' ? Math.min(last, selected + 1)
      : selected < 0 ? last : Math.max(0, selected - 1);
    const row = results.children[selected];
    row.classList.add('selected');
    row.scrollIntoView({ block: 'nearest' });
  }
});

async function boot() {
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
