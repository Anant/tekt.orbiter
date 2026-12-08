/** A browser name is a label. `rename_paired` counts Unicode scalar values and trims,
 *  so the field uses that count rather than UTF-16 code units. */

export const BROWSER_NAME_LIMIT = 40;

const CONTROL = /\p{Cc}/u;

export function clampBrowserName(value) {
  const points = [...value];
  return points.length <= BROWSER_NAME_LIMIT ? value : points.slice(0, BROWSER_NAME_LIMIT).join('');
}

/** The sentence the service returns, or null when the name would be accepted. */
export function browserNameError(value) {
  const label = value.trim();
  if ([...label].length < 1 || [...label].length > BROWSER_NAME_LIMIT) {
    return 'Name the browser with 1 to 40 characters.';
  }
  if ([...label].some(character => CONTROL.test(character))) {
    return 'That name has a character a browser name cannot use.';
  }
  return null;
}

/** Tauri rejects a `Result<(), String>` as the string itself, not an Error. */
export function renameNotice(failure) {
  if (typeof failure === 'string' && failure.trim()) return failure;
  if (failure instanceof Error && failure.message.trim()) return failure.message;
  return 'Could not rename that browser.';
}

/** The saved label replaces the field only when the person has not typed past the
 *  submission. Typing the old label again after pressing Rename is still a newer
 *  draft. An untouched submission is replaced by the trimmed name the service saved. */
export function nextBrowserDraft({ draft, saved, previousSaved, submitted, editedAfterSubmit = false }) {
  if (submitted !== null) {
    if (!editedAfterSubmit && draft === submitted) return saved;
    return draft;
  }
  if (draft === previousSaved) return saved;
  return draft;
}
