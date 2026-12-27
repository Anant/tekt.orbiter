/** The New chat cue. The count is the whole index, chats and projects together, because a
 *  saved project with no chats is not an empty first run. A count that is not a whole
 *  number is the caller's bug: this screen must not invent a zero. */

export const EMPTY_STATUS = '0 saved conversations yet';
export const START_LABEL = 'Start a new chat';
export const IMPORT_LABEL = 'Import existing chats with Orbiter Link';
/** The import path opens Browser & MCP at pairing. */
export const CONNECT_SECTION = 'pairing';
export const FIND_ACTION = 'Open Find';

/**
 * @param {number} count
 * @param {boolean} [ready]
 * @returns {{
 *   ready: boolean,
 *   empty: boolean,
 *   status: string,
 *   findLabel: string,
 *   paths: { id: string, label: string, view: string, section: string }[],
 * }}
 */
export function firstRunCue(count, ready = true) {
  if (typeof ready !== 'boolean') {
    throw new Error(`Workspace readiness is not true or false: ${ready}`);
  }
  if (!ready) {
    return { ready: false, empty: false, status: '', findLabel: '', paths: [] };
  }
  if (typeof count !== 'number' || !Number.isInteger(count) || count < 0) {
    throw new Error(`Saved conversation count is not a whole number: ${count}`);
  }
  if (count === 0) {
    return {
      ready: true,
      empty: true,
      status: EMPTY_STATUS,
      findLabel: '',
      paths: [
        { id: 'start', label: START_LABEL, view: 'new', section: '' },
        { id: 'import', label: IMPORT_LABEL, view: 'settings', section: CONNECT_SECTION },
      ],
    };
  }
  const noun = count === 1 ? 'saved conversation' : 'saved conversations';
  return {
    ready: true,
    empty: false,
    status: `${count} ${noun}`,
    findLabel: `${count} ${noun}. ${FIND_ACTION}.`,
    paths: [],
  };
}

export const wizardSteps = ['OpenRouter Key (optional)', 'OpenAI Key (optional)', 'Mic & Voice (optional)', 'Pair Browser (optional)'];
export const keyPages = {
  openrouter: 'https://openrouter.ai/keys',
  openai: 'https://platform.openai.com/api-keys',
};
