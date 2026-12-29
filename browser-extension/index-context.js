// Context from the local index, placed in a composer only after a preview and one approval.
// L0 fields only: title, link, note. Message text is not a field here, so it cannot leave by
// accident (principle 2). Approval is for this use. It is not stored.

import { PROMPT_LIMIT } from './prime.js';

export const DISCLOSURE = 'These titles, links and notes leave this computer. The destination may keep them under its own terms.';
export const NEED_APPROVAL = 'Nothing was placed. Approve this use to put the context in the composer. Nothing was sent.';
export const TOO_LONG = length => `That prompt with its context is ${length} characters. Orbiter places at most ${PROMPT_LIMIT} and does not shorten one. Nothing was sent.`;

/** A saved row is known by its id, or by its link when a list has not given it an id. */
export function contextKey(item) {
  if (typeof item?.id === 'string' && item.id) return item.id;
  if (typeof item?.url === 'string' && item.url) return item.url;
  return '';
}

/** Title, link and note. Other fields on the row are not context and are not copied. */
export function contextFields(item) {
  return {
    id: contextKey(item),
    title: String(item?.title ?? '').trim(),
    url: typeof item?.url === 'string' ? item.url.trim() : '',
    note: String(item?.note ?? '').trim(),
  };
}

export function contextItems(items, ids, exceptId = '') {
  const wanted = new Set((ids || []).filter(id => id && id !== exceptId));
  return (items || []).flatMap(item => wanted.has(contextKey(item)) ? [contextFields(item)] : []);
}

export function toggleContext(ids, id) {
  if (!id) return ids || [];
  const next = [...(ids || [])];
  const at = next.indexOf(id);
  if (at >= 0) next.splice(at, 1);
  else next.push(id);
  return next;
}

export function togglePicked(picked, item) {
  const id = contextKey(item);
  if (!id) return picked || [];
  const next = [...(picked || [])];
  const at = next.findIndex(row => contextKey(row) === id);
  if (at >= 0) next.splice(at, 1);
  else next.push(item);
  return next;
}

export function pickedContext(picked, exceptId = '') {
  return (picked || []).flatMap(item => {
    const fields = contextFields(item);
    return fields.id && fields.id !== exceptId ? [fields] : [];
  });
}

function line(label, value) {
  return `${label}: ${value || '(none)'}`;
}

/** What the person sees before anything leaves. Every selected title, link and note is named. */
export function previewContext({ items = [], recipient = '', destination = '', prompt = '' } = {}) {
  const rows = (items || []).map(contextFields);
  return {
    recipient: String(recipient || '').trim() || 'the destination',
    destination: String(destination || '').trim(),
    prompt: String(prompt || ''),
    items: rows,
    disclosure: DISCLOSURE,
    submitted: false,
  };
}

export function composeWithContext(prompt, items) {
  const text = String(prompt ?? '').trim();
  const rows = (items || []).map(contextFields);
  if (!rows.length) return text;
  const block = ['Context from the Orbiter index:', ...rows.flatMap(row => [
    `- ${line('Title', row.title)}`,
    `  ${line('Link', row.url)}`,
    `  ${line('Note', row.note)}`,
  ])].join('\n');
  return text ? `${text}\n\n${block}` : block;
}

/**
 * The prompt that may be placed. Index context is refused unless `approved` is true for this call.
 * The original prompt is returned unchanged when nothing from the index was selected.
 */
export function releaseContext({ approved = false, prompt = '', items = [] } = {}) {
  const rows = (items || []).map(contextFields);
  if (!rows.length) return { ok: true, needed: false, prompt: String(prompt ?? '').trim(), submitted: false, report: '' };
  if (approved !== true) {
    return { ok: false, needed: true, prompt: '', submitted: false, report: NEED_APPROVAL };
  }
  const composed = composeWithContext(prompt, rows);
  const length = [...composed].length;
  if (length > PROMPT_LIMIT) {
    return { ok: false, needed: true, prompt: '', submitted: false, report: TOO_LONG(length) };
  }
  return { ok: true, needed: true, prompt: composed, submitted: false, report: '' };
}

export function previewLines(preview) {
  const rows = preview?.items || [];
  return [
    `Recipient: ${preview?.recipient || 'the destination'}`,
    preview?.destination ? `Chat: ${preview.destination}` : '',
    preview?.prompt ? `Prompt: ${preview.prompt}` : '',
    ...rows.flatMap(row => [line('Title', row.title), line('Link', row.url), line('Note', row.note)]),
    preview?.disclosure || DISCLOSURE,
  ].filter(Boolean);
}
