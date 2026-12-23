const outsideAction = /^(?:drive|do it in|open|launch|export|send|click|delete|pay|type|switch to|download|upload|scroll|paste|copy|save|print)\b/i;
const browserOpen = /^open (?:.*\b(?:in|using|with) )?(?:google )?(?:chrome|safari|firefox|edge|browser)\b/i;

// "Open project Apollo" and "open my Apollo project" use the same local scope.
function savedSearch(text) {
  const title = text.replace(/^open(?: my)?(?: saved)?\b\s*/i, '');
  const trailing = /^(.+) (chat|project|bot)$/i.exec(title);
  return 'find ' + (trailing ? trailing[2] + ' ' + trailing[1] : title);
}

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

/**
 * Whether the words ask for a provider's page in Chrome. Everything else that says Chrome, from
 * "open Chrome" to a task inside it, is Drive's: a handoff only ever opens a provider's home.
 * @param {string} command
 */
export function chromeHandoff(command) {
  const spoken = command.trim().replace(/\s+/g, ' ');
  const asked = /^(?:please )?(?:drive )?(do|open|launch|show|continue|resume|find|search)\b(.*) in (?:google )?chrome(?:,? please)?[.!?]?$/i.exec(spoken);
  if (!asked) return false;
  return /\b(?:claude|chatgpt|grok(?:bot)?|gemini|copilot|it|this|that|chats?|projects?|bots?)$/i.test(asked[2]);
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
  if (browserOpen.test(text)) return { kind: 'drive' };
  let search = text;
  if (/^open\b/i.test(text)) search = savedSearch(text);
  else if (clarified && /^(chats?|projects?|bots?)\b/i.test(text)) search = 'find ' + text;

  // A conjunction inside a search title is literal. Require an explicit "then"
  // followed by an action before leaving the local index.
  const sequence = /^(find|search)\b/i.test(search) ? /\bthen\s+/i : /\b(?:then|and)\s+/i;
  const steps = search.split(sequence).slice(1);
  if (outsideAction.test(search) || steps.some(step => outsideAction.test(step) || /^(find|search)\b/i.test(step))) {
    return { kind: 'drive' };
  }
  const match = /^(?:find|search)(?: for)?(?: (chats?|projects?|bots?))?(?: (?:on |for )?(.+))?$/i.exec(search);
  if (!match) return { kind: 'local', scope: 'bot', query: text, provider: 'all' };
  let query = match[2] || '';
  const suffix = / in (claude|grok(?:bot)?|chatgpt|gemini|copilot)$/i.exec(query);
  const provider = suffix || /^(claude|grok(?:bot)?|chatgpt|gemini|copilot)(?: on |$)/i.exec(query);
  if (suffix) query = query.slice(0, suffix.index);
  else if (provider) query = query.slice(provider[0].length);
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
