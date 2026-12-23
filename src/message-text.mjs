import { providers } from './providers.mjs';

export const providerName = id => providers.find(provider => provider.id === id)?.name ?? id;

const plural = (count, one) => `${count.toLocaleString('en-US')} ${one}${count === 1 ? '' : 's'}`;

/** "On" alone would read as if the chats had been read. This says how many were. */
export function messageTextLine(row) {
  if (!row.on) return 'Off. No message text is stored.';
  if (!row.messages) return 'On. No message text has been saved yet.';
  return `On. ${plural(row.messages, 'message')} from ${row.chatsWithText.toLocaleString('en-US')} of ${plural(row.chats, 'saved chat')}.`;
}

/** Turning off deletes. It asks first only when there is something to lose. */
export const offNeedsConfirm = row => row.on && row.messages > 0;

export function offWarning(row) {
  return `This deletes ${plural(row.messages, 'message')} of ${providerName(row.provider)} text from this computer. The saved chats stay.`;
}

export const matchedLine = source => source.matchedIn.includes('text')
  ? 'Found in the messages'
  : 'Found in the title, link, note or tags';
