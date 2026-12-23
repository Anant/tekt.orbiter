// Desktop Find hands a prompt to Orbiter Link. The window cannot type into a page, so it opens
// the chat with a one-time id in the link and Orbiter Link claims the prompt from that tab.
// Every way this can fail still leaves the person in the chat, and says the prompt was not placed.

/** Shorter than the minute the companion service keeps a prompt, so `prime_withdraw` can still tell the cases apart. */
export const HANDOFF_WAIT_MS = 45000;

export const HANDED_OFF = 'Opened in your browser. Orbiter Link types the prompt into the composer and does not send it.';
export const NOT_CLAIMED = 'Orbiter Link did not pick up that prompt, so it was not placed. Check that the browser that opened has the current Orbiter Link, is paired, and allows that site. Paste the prompt instead. Nothing was sent.';
export const NO_ANSWER = 'Orbiter Link took that prompt but did not say whether it was placed. Check the composer. Nothing was sent.';

function reasonOf(failure) {
  const text = typeof failure === 'string' ? failure : failure instanceof Error ? failure.message : '';
  return text.trim() || 'Orbiter could not hand that prompt over.';
}

/**
 * Opens the chat either way. Resolves to whether it opened. `open` shows its own failure.
 * @param {{
 *   url: string, provider: string, prompt: string, native: boolean,
 *   queue: (request: { provider: string, url: string, prompt: string }) => Promise<{ id: string, url: string }>,
 *   withdraw: (id: string) => Promise<string>,
 *   open: (url: string) => Promise<boolean>,
 *   notice: (text: string) => void,
 *   later?: (run: () => Promise<void>, ms: number) => unknown,
 * }} request
 */
export async function handOffPrime({ url, provider, prompt, native, queue, withdraw, open, notice, later = setTimeout }) {
  let queued;
  try {
    if (!native) throw Error('This preview cannot reach Orbiter Link.');
    queued = await queue({ provider, url, prompt });
  } catch (failure) {
    const opened = await open(url);
    if (opened) notice(`${reasonOf(failure)} The chat opened without the prompt. Paste it. Nothing was sent.`);
    return opened;
  }
  if (!await open(queued.url)) {
    await withdraw(queued.id).catch(() => {});
    return false;
  }
  notice(HANDED_OFF);
  later(async () => {
    const state = await withdraw(queued.id).catch(() => 'claimed');
    if (state === 'waiting') notice(NOT_CLAIMED);
    if (state === 'claimed') notice(NO_ANSWER);
  }, HANDOFF_WAIT_MS);
  return true;
}
