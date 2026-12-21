import { api, findOrbit, readApps, searchChats, stored } from './orbit.js';
import { splitFindPrompt } from './prime.js';
import { NEW_CHATS, providerMark } from './providers.js';

const byId = id => document.getElementById(id);
const input = byId('query');
const mirror = byId('mirror');
const results = byId('results');
const count = byId('count');
const retry = byId('retry');
const report = byId('report');
let matches = [];
let selected = -1;
let currentQuery;
let currentPrompt = '';
let timer;
let revision = 0;

function element(tag, text) {
  const node = document.createElement(tag);
  node.textContent = text;
  return node;
}

function highlight(node, text, pattern) {
  if (!pattern) return node.append(text);
  text.split(pattern).forEach((part, i) => node.append(i % 2 ? element('mark', part) : part));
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

function render() {
  const terms = currentQuery.trim().split(/\s+/).filter(Boolean)
    .map(term => term.replace(/[.*+?^$()|[\]\\]/g, '\\$&'));
  const pattern = terms.length ? new RegExp('(' + terms.join('|') + ')', 'iu') : null;
  results.replaceChildren(...matches.map((item, index) => {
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
    if (currentPrompt && url && item.type !== 'project') {
      const button = element('button', 'Open + paste');
      button.addEventListener('click', () => paste(item, currentPrompt));
      row.append(button);
    }
    return row;
  }));
}

async function search(version) {
  try {
    const port = await findOrbit();
    if (!port) throw Error();
    const { token } = await stored('token');
    if (version !== revision) return;
    if (!token) {
      count.textContent = 'Pair this browser in the Orbiter Link popup to search.';
      retry.hidden = false;
      return;
    }
    const found = await searchChats(port, token, { q: currentQuery, limit: 40 });
    if (version !== revision) return;
    matches = found.matches;
    // The service total counts the entire library, including unrelated rows.
    count.textContent = matches.length ? 'Showing ' + matches.length +
      (matches.length === 1 ? ' result' : ' results') : 'No results found.';
    render();
  } catch (error) {
    if (version !== revision) return;
    count.textContent = error?.message?.includes('Pair it again') ? error.message :
      'Orbiter not running or unavailable. Open the desktop app and try again.';
    retry.hidden = false;
  }
}

function update(immediate = false) {
  const raw = input.value;
  const { query, prompt } = splitFindPrompt(raw);
  const url = new URL(location.href);
  url.searchParams.set('q', raw);
  history.replaceState(null, '', url);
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
  matches = [];
  results.replaceChildren();
  retry.hidden = true;
  count.textContent = 'Searching…';
  clearTimeout(timer);
  const version = ++revision;
  if (immediate) void search(version);
  else timer = setTimeout(() => search(version), 180);
}

input.addEventListener('scroll', () => { mirror.scrollTop = input.scrollTop; });
input.addEventListener('input', () => update());
retry.addEventListener('click', () => update(true));
input.addEventListener('keydown', event => {
  if (event.isComposing || event.shiftKey) return;
  if (event.key === 'Escape') {
    event.preventDefault();
    input.value = input.value.includes('>') ? splitFindPrompt(input.value).query : '';
    update();
  } else if (event.key === 'Enter') {
    event.preventDefault();
    const row = results.children[Math.max(0, selected)];
    const action = row?.querySelector('button') || row?.querySelector('a');
    action?.click();
  } else if (matches.length && ['ArrowUp', 'ArrowDown'].includes(event.key)) {
    event.preventDefault();
    results.children[selected]?.classList.remove('selected');
    selected = event.key === 'ArrowDown' ? Math.min(matches.length - 1, selected + 1)
      : selected < 0 ? matches.length - 1 : Math.max(0, selected - 1);
    const row = results.children[selected];
    row.classList.add('selected');
    row.scrollIntoView({ block: 'nearest' });
  }
});

input.value = new URLSearchParams(location.search).get('q') || '';
update(true);
