// Offline, unpaired and signed-out are three different problems. Collapsing them into
// "Pair this browser" hid a closed desktop behind a pairing prompt.

export const PROVIDER_SIGN_IN = [
  { id: 'claude', name: 'Claude', host: 'claude.ai', url: 'https://claude.ai/login', path: /\/(login|logout|sign-?in)\b/i },
  { id: 'chatgpt', name: 'ChatGPT', host: 'chatgpt.com', url: 'https://chatgpt.com/auth/login', path: /\/(auth|login|sign-?in)\b/i },
  { id: 'grok', name: 'Grok', host: 'grok.com', url: 'https://grok.com/', path: /\/(login|sign-?in)\b/i },
  { id: 'gemini', name: 'Gemini', host: 'gemini.google.com', url: 'https://gemini.google.com/app', path: /\/(login|sign-?in|signin)\b/i },
  { id: 'copilot', name: 'Copilot', host: 'copilot.com', url: 'https://copilot.com/', path: /\/(login|sign-?in)\b/i },
  { id: 'copilot', name: 'Copilot', host: 'copilot.microsoft.com', url: 'https://copilot.microsoft.com/', path: /\/(login|sign-?in)\b/i },
  { id: 'copilot', name: 'Microsoft 365 Copilot', host: 'm365.cloud.microsoft', url: 'https://m365.cloud.microsoft/chat/', path: /\/(login|sign-?in)\b/i },
];

export const OFFLINE_MESSAGE = "Orbiter isn't running. Open Orbiter to search your saved chats.";
export const UNPAIRED_MESSAGE = 'Pair this browser with Orbiter to search your saved chats.';
export const SIGNED_OUT_MESSAGE = name => `Sign in to ${name} to save or import chats from that site.`;

/** The provider whose login page is open, if this tab is a signed-out provider session. */
export function signedOutProvider(tabUrl) {
  let url;
  try {
    url = new URL(tabUrl);
  } catch {
    return null;
  }
  if (url.protocol !== 'https:') return null;
  if (url.hostname === 'accounts.google.com' && /gemini\.google\.com/i.test(url.search)) {
    return PROVIDER_SIGN_IN.find(entry => entry.id === 'gemini') ?? null;
  }
  const match = PROVIDER_SIGN_IN.find(entry => entry.host === url.hostname && entry.path.test(url.pathname));
  return match ?? null;
}

/** A finished import that asked the person to sign in names that provider. */
export function signedOutFromImport(state) {
  const lines = [...(state?.problems ?? []), state?.error ?? ''].map(String);
  for (const line of lines) {
    if (!/sign in/i.test(line)) continue;
    const lower = line.toLowerCase();
    // Host first: "Copilot chats: Open m365.cloud.microsoft, sign in" must not fall through to consumer Copilot.
    const byHost = PROVIDER_SIGN_IN.find(entry => lower.includes(entry.host));
    if (byHost) return byHost;
    const byName = PROVIDER_SIGN_IN.find(entry => lower.includes(entry.name.toLowerCase()));
    if (byName) return byName;
  }
  return null;
}

/**
 * `kind` is `offline`, `unpaired`, `signed-out` or `ready`.
 * Each blocked kind has one message and one primary action.
 */
export function linkSurfaceState({ port, token, signedOut } = {}) {
  if (!port) {
    return { kind: 'offline', message: OFFLINE_MESSAGE, action: 'retry', actionLabel: 'Retry' };
  }
  if (!token) {
    return { kind: 'unpaired', message: UNPAIRED_MESSAGE, action: 'pair', actionLabel: 'Pair this browser' };
  }
  if (signedOut) {
    return {
      kind: 'signed-out',
      message: SIGNED_OUT_MESSAGE(signedOut.name),
      action: 'sign-in',
      actionLabel: `Sign in to ${signedOut.name}`,
      provider: signedOut,
    };
  }
  return { kind: 'ready', message: '', action: null, actionLabel: '' };
}
