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
  if (/^(drive\b|do it in |open |launch |export\b|send\b|click\b|delete\b|pay\b|type |switch to |download |upload |scroll |paste |copy |save |print )/i.test(text)
      || /\bthen\b|\band (?:open|send|click|delete|export|pay|find)\b/i.test(text)) {
    return { kind: 'drive' };
  }
  const match = /^(?:find|search)(?: for)?(?: (chats?|projects?|bots?))?(?: (?:on |for )?(.+))?$/i.exec(text);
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
