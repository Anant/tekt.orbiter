// What Orbiter Link says before the first import, and the record that the person agreed to it.
//
// Chrome wants the disclosure and a clear yes inside the product, before anything is read. A
// listing or a policy page does not count. The worker checks the record too, because the popup is
// not the only thing that starts an import: the catch-up after an update has no window at all.
import { api, stored } from '../orbit.js';
import { cancelError } from '../providers/shared.js';
import { setAutoImport } from './auto-import-state.js';

/** Raise this when a line below changes what is read, kept or sent. Everyone is asked again. */
export const DISCLOSURE_VERSION = 1;

/** Releases are cut from main, so this is the policy for the build a store hands out. */
export const PRIVACY_POLICY_URL = 'https://github.com/Anant/tekt.orbiter/blob/main/docs/store/privacy-policy.md';

/** Each line is also in docs/store/privacy-policy.md, word for word. A test holds them together. */
export const DISCLOSURE = {
  title: 'Before your first import',
  lines: [
    {
      name: 'What is read',
      text: 'Import reads your lists of chats, projects and bots on the chat sites you allow: Claude, ChatGPT, Grok, Gemini and Copilot. It uses the session you are already signed in to.',
    },
    {
      name: 'What is kept',
      text: 'It keeps titles, links, ids and dates, which project or bot a chat belongs to, the id of the account it came from, and the name of this browser.',
    },
    {
      name: 'What is not kept',
      text: 'It does not ask for the messages in your chats. If a site includes message text in a list, that text is ignored and not kept.',
    },
    {
      name: 'Where it goes',
      text: 'Orbiter Link sends the list to the Orbiter desktop app on this computer. It does not send it to Anant Corporation or anyone else.',
    },
    {
      name: 'After an update',
      text: 'Orbiter Link may read your Grok lists again by itself after it is updated.',
    },
    {
      name: 'Your choice',
      text: 'If you choose Not now, nothing is imported and the rest of Orbiter Link still works. You can turn import off later in its settings.',
    },
  ],
};

export const NOT_AGREED = 'Open Orbiter Link, choose Import existing chats and projects, and agree to what it reads first.';

/** An answer to an older version of the text is not an answer to this one. */
export function agreedTo(record) {
  return record?.version === DISCLOSURE_VERSION;
}

export async function importAgreed() {
  return agreedTo((await stored('importConsent')).importConsent);
}

export function agreeToImport() {
  return api.storage.local.set({ importConsent: { version: DISCLOSURE_VERSION, at: Date.now() } });
}

/** The automatic switch goes too. Agreeing again later is a yes to importing, not to reading unasked. */
export async function turnImportOff() {
  await api.storage.local.remove('importConsent');
  await setAutoImport(false);
}

export const TURNED_OFF = 'import was turned off. What was already sent stays in Orbiter.';

/**
 * The answer as one import sees it. Once it is no, it stays no for that import: agreeing again
 * starts a new one. The listener is what notices off and on again between two checks.
 */
export function watchAgreement() {
  let off = false;
  const heard = (changes, area) => {
    if (area === 'local' && changes.importConsent && !agreedTo(changes.importConsent.newValue)) off = true;
  };
  api.storage.onChanged?.addListener(heard);
  const agreed = async () => {
    if (!off && !(await importAgreed())) off = true;
    return !off;
  };
  return {
    agreed,
    check: async () => { if (!(await agreed())) throw cancelError(TURNED_OFF); },
    close: () => api.storage.onChanged?.removeListener(heard),
  };
}
