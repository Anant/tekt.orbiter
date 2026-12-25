/** L0 index export and JSON restore. Message text never enters these files. */

const FORMAT = 'orbiter-backup';
const VERSION = 1;

const text = value => (typeof value === 'string' ? value : '');
const accountOf = item => text(item?.accountId).trim();

export function csvCell(value) {
  // A spreadsheet runs a cell that opens like a formula, and a title can come from a shared project.
  const raw = typeof value === 'string' && /^[=+\-@\t\r]/.test(value) ? `'${value}` : value == null ? '' : String(value);
  if (/[",\r\n]/.test(raw)) return `"${raw.replace(/"/g, '""')}"`;
  return raw;
}

export function markdownText(value) {
  return text(value).replace(/\\/g, '\\\\').replace(/([`*_{}[\]()#+\-.!|<>])/g, '\\$1');
}

function tagsOf(item) {
  return Array.isArray(item?.tags) ? item.tags.filter(tag => typeof tag === 'string' && tag.trim()).map(tag => tag.trim()) : [];
}

function itemsOf(data) {
  return Array.isArray(data?.items) ? data.items.filter(item => item && typeof item.id === 'string' && item.id) : [];
}

function iso(updated) {
  const ms = Number(updated);
  if (!Number.isFinite(ms) || ms <= 0) return '';
  const date = new Date(ms);
  return Number.isNaN(date.getTime()) ? '' : date.toISOString();
}

/** Versioned JSON. `items` and `settings` stay at the top so an older restore still reads it. */
export function exportJson(data, exportedAt = Date.now()) {
  const items = itemsOf(data).map(item => {
    const row = {
      id: item.id,
      type: item.type === 'project' ? 'project' : 'chat',
      title: text(item.title),
      provider: text(item.provider),
      url: text(item.url),
      folder: text(item.folder),
      note: text(item.note),
      pinned: !!item.pinned,
      updated: Number.isFinite(item.updated) ? item.updated : 0,
      projectId: text(item.projectId),
      tags: tagsOf(item),
      accountId: accountOf(item),
    };
    if (text(item.origin)) row.origin = item.origin;
    if (item.titleEditedByUser === true) row.titleEditedByUser = true;
    if (Number.isFinite(item.missingSince)) row.missingSince = item.missingSince;
    return row;
  });
  return `${JSON.stringify({
    format: FORMAT,
    version: VERSION,
    exportedAt,
    items,
    settings: data?.settings && typeof data.settings === 'object' ? data.settings : {},
  }, null, 2)}\n`;
}

export function exportCsv(data) {
  const header = ['id', 'type', 'title', 'provider', 'url', 'folder', 'note', 'pinned', 'updated', 'updatedIso', 'projectId', 'accountId', 'tags'];
  const lines = [header.join(',')];
  for (const item of itemsOf(data)) {
    lines.push([
      csvCell(item.id),
      csvCell(item.type === 'project' ? 'project' : 'chat'),
      csvCell(item.title),
      csvCell(item.provider),
      csvCell(item.url),
      csvCell(item.folder),
      csvCell(item.note),
      csvCell(item.pinned ? 'true' : 'false'),
      csvCell(Number.isFinite(item.updated) ? item.updated : 0),
      csvCell(iso(item.updated)),
      csvCell(item.projectId),
      csvCell(accountOf(item)),
      csvCell(tagsOf(item).join('|')),
    ].join(','));
  }
  return `${lines.join('\n')}\n`;
}

export function exportMarkdown(data, exportedAt = Date.now()) {
  const items = itemsOf(data);
  const projects = new Map(items.filter(item => item.type === 'project').map(item => [item.id, item]));
  const byProvider = new Map();
  for (const item of items) {
    const provider = text(item.provider) || 'unknown';
    if (!byProvider.has(provider)) byProvider.set(provider, []);
    byProvider.get(provider).push(item);
  }
  const lines = [
    '# Orbiter index',
    '',
    `Exported ${iso(exportedAt) || exportedAt}. Titles, links, notes and tags. Message text is not included.`,
    '',
  ];
  for (const provider of [...byProvider.keys()].sort()) {
    lines.push(`## ${markdownText(provider)}`, '');
    const rows = byProvider.get(provider);
    for (const kind of ['project', 'chat']) {
      const group = rows.filter(item => (item.type === 'project' ? 'project' : 'chat') === kind);
      if (!group.length) continue;
      lines.push(`### ${kind === 'project' ? 'Projects' : 'Chats'}`, '');
      for (const item of group) {
        const title = markdownText(item.title) || item.id;
        const link = text(item.url) ? `[${title}](${text(item.url).replace(/\(/g, '%28').replace(/\)/g, '%29')})` : title;
        const bits = [link];
        if (item.pinned) bits.push('pinned');
        if (accountOf(item)) bits.push(`account \`${accountOf(item)}\``);
        if (kind === 'chat' && text(item.projectId)) {
          const parent = projects.get(item.projectId);
          bits.push(`project ${markdownText(parent?.title || item.projectId)}`);
        }
        if (iso(item.updated)) bits.push(iso(item.updated));
        lines.push(`- ${bits.join(' · ')}`);
        if (text(item.note)) lines.push(`  - Note: ${markdownText(item.note)}`);
        if (tagsOf(item).length) lines.push(`  - Tags: ${tagsOf(item).map(markdownText).join(', ')}`);
        if (text(item.folder)) lines.push(`  - Folder: ${markdownText(item.folder)}`);
      }
      lines.push('');
    }
  }
  if (!items.length) lines.push('No saved chats or projects.', '');
  return lines.join('\n');
}

export function exportIndex(data, format, exportedAt = Date.now()) {
  if (format === 'csv') return { name: 'orbiter-index.csv', mime: 'text/csv', body: exportCsv(data) };
  if (format === 'markdown' || format === 'md') return { name: 'orbiter-index.md', mime: 'text/markdown', body: exportMarkdown(data, exportedAt) };
  if (format === 'json') return { name: 'orbiter-backup.json', mime: 'application/json', body: exportJson(data, exportedAt) };
  throw Error('Choose Markdown, CSV or JSON.');
}

export function parseBackup(raw) {
  const data = typeof raw === 'string' ? JSON.parse(raw) : raw;
  if (!data || typeof data !== 'object' || !Array.isArray(data.items)) throw Error('Choose an Orbiter backup.');
  if (data.format && data.format !== FORMAT) throw Error('Choose an Orbiter backup.');
  return data;
}

function sameIdentity(left, right) {
  if (!left || !right) return false;
  if (left.id && right.id && left.id === right.id) return true;
  if ((left.type === 'project' ? 'project' : 'chat') !== (right.type === 'project' ? 'project' : 'chat')) return false;
  if (text(left.provider) !== text(right.provider)) return false;
  if (!text(left.url) || text(left.url) !== text(right.url)) return false;
  return accountOf(left) === accountOf(right);
}

function keptTags(tags) {
  const seen = new Set();
  const kept = [];
  for (const tag of tagsOf({ tags })) {
    if ([...tag].length > 40 || /[\u0000-\u001f]/.test(tag) || seen.has(tag)) continue;
    seen.add(tag);
    kept.push(tag);
  }
  return kept;
}

function cleanItem(item) {
  if (!item || typeof item.id !== 'string' || !item.id || typeof item.title !== 'string' || typeof item.provider !== 'string' || typeof item.url !== 'string') return null;
  if (item.type !== 'chat' && item.type !== 'project') return null;
  if (item.type === 'chat' && !item.url) return null;
  const tags = keptTags(item.tags);
  const next = {
    id: item.id,
    type: item.type,
    title: item.title,
    provider: item.provider,
    url: item.url,
    folder: text(item.folder),
    note: text(item.note),
    pinned: !!item.pinned,
    updated: Number.isFinite(item.updated) ? item.updated : 0,
    projectId: text(item.projectId),
    accountId: accountOf(item),
  };
  if (tags.length) next.tags = tags;
  return next;
}

/** Merge a backup into the live index. Rows the backup does not mention stay. */
export function restoreItems(live, backup) {
  const incoming = (Array.isArray(backup?.items) ? backup.items : []).map(cleanItem).filter(Boolean);
  if (Array.isArray(backup?.items) && backup.items.length && !incoming.length) {
    throw Error('No valid chat or project entries were found.');
  }
  const merged = (Array.isArray(live) ? live : []).map(item => ({ ...item, tags: tagsOf(item) }));
  const remap = new Map();
  let added = 0;
  let filled = 0;
  const apply = item => {
    // The backup's own id first: two saved chats can share a link and an account.
    const own = merged.findIndex(existing => existing.id === item.id);
    const at = own >= 0 ? own : merged.findIndex(existing => sameIdentity(existing, item));
    if (at < 0) {
      if (merged.some(existing => existing.id === item.id)) return;
      merged.push(item);
      added += 1;
      if (item.type === 'project') remap.set(item.id, item.id);
      return;
    }
    const current = merged[at];
    if (item.type === 'project') remap.set(item.id, current.id);
    if (current.id === item.id && accountOf(current) && accountOf(item) && accountOf(current) !== accountOf(item)) return;
    let changed = false;
    const next = { ...current };
    if (!text(next.note) && text(item.note)) { next.note = item.note; changed = true; }
    if (!next.pinned && item.pinned) { next.pinned = true; changed = true; }
    if (!accountOf(next) && accountOf(item)) { next.accountId = item.accountId; changed = true; }
    if (!text(next.folder) && text(item.folder)) { next.folder = item.folder; changed = true; }
    if (!text(next.projectId) && text(item.projectId)) { next.projectId = item.projectId; changed = true; }
    const tags = [...tagsOf(next)];
    for (const tag of tagsOf(item)) if (!tags.includes(tag)) { tags.push(tag); changed = true; }
    if (tags.length) next.tags = tags;
    else delete next.tags;
    if (changed) {
      merged[at] = next;
      filled += 1;
    }
  };
  for (const item of incoming.filter(row => row.type === 'project')) apply(item);
  for (const item of incoming.filter(row => row.type !== 'project')) {
    const projectId = remap.get(item.projectId) || item.projectId;
    apply({ ...item, projectId });
  }
  return { items: merged, added, filled, kept: merged.length - added };
}

export function restoreNotice(report) {
  const added = report?.added ?? 0;
  const filled = report?.filled ?? 0;
  if (!added && !filled) return 'Restore complete. Existing entries were kept.';
  const parts = [];
  if (added) parts.push(`added ${added}`);
  if (filled) parts.push(`filled ${filled}`);
  return `Restore complete. ${parts.join(', ')}. Existing entries were kept.`;
}
