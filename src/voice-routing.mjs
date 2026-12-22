const outsideAction = /^(?:drive|do it in|open|launch|export|send|click|delete|pay|type|switch to|download|upload|scroll|paste|copy|save|print)\b/i;
const sequence = /\b(?:then|and)\s+/i;

// Resolve the destination before adding the search title to the transcript.
export function drawerRequest(command, { query, filter, preferred }) {
  const spoken = command.trim().replace(/\s+/g, ' ').replace(/^please /i, '');
  const target = /\b(chrome|safari|firefox|edge)\b/i.exec(spoken)?.[1].toLowerCase();
  const browser = target ? target[0].toUpperCase() + target.slice(1) : '';
  const named = /\b(claude|chatgpt|grok|gemini|copilot)\b/i.exec(spoken)?.[1].toLowerCase();
  const provider = named || (filter === 'all' ? preferred : filter);
  const text = /^do it in /i.test(spoken) && query ? query + ' · ' + command : command;
  return { browser, provider, text };
}

// The host has already matched the wake word and checked consent.
// Keep this decision independent of result count and model availability.
/**
 * @returns {{kind:'idle'|'guide'|'drive'|'clarify'} |
 *   {kind:'local', scope:'chat'|'project'|'bot', query:string, provider:string}}
 */
export function routeCommand(command, clarified = false) {
  const text = command.trim().replace(/\s+/g, ' ').replace(/^please /i, '');
  if (!text) return { kind: 'idle' };
  if (/^guide( me)?\b/i.test(text)) return { kind: 'guide' };
  const steps = text.split(sequence).slice(1);
  if (outsideAction.test(text) || steps.some(step => outsideAction.test(step) || /^(find|search)\b/i.test(step))) {
    return { kind: 'drive' };
  }
  const search = clarified && /^(chats?|projects?|bots?)\b/i.test(text) ? 'find ' + text : text;
  const match = /^(?:find|search)(?: for)?(?: (chats?|projects?|bots?))?(?: (?:on |for )?(.+))?$/i.exec(search);
  if (!match) return { kind: 'local', scope: 'bot', query: text, provider: 'all' };
  let query = match[2] || '';
  const provider = /^(claude|grok(?:bot)?|chatgpt|gemini|copilot)(?: on |$)/i.exec(query);
  if (provider) query = query.slice(provider[0].length);
  if (!query && !provider) return { kind: clarified ? 'guide' : 'clarify' };
  return {
    kind: 'local',
    scope: /^project/i.test(match[1]) ? 'project' : /^bot/i.test(match[1]) ? 'bot' : 'chat',
    provider: provider ? provider[1].toLowerCase().replace('grokbot', 'grok') : 'all',
    query,
  };
}

export function voiceFrame(size, extra, available) {
  return { width: size.width, height: Math.min(size.height + extra, available || Infinity) };
}
