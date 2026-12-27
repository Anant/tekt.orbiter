import type { Microphone } from './voice-contract';

/** The `microphones` command's rows, once it has answered. */
export type Listed = readonly Microphone[] | null;

/** The picker's rows. The system default is the empty value. A picked microphone that is not
 *  connected stays in the list, because dropping it would show a choice nobody made. */
export function microphoneChoices(listed: Listed, picked: Microphone | null) {
  const missing = !!listed && !!picked && !listed.some(({ id }) => id === picked.id);
  const options = [{ value: '', label: 'System default' }, ...(listed ?? []).map(({ id, name }) => ({ value: id, label: name }))];
  if (picked && (missing || !listed)) options.push({ value: picked.id, label: picked.name + (missing ? ' (not connected)' : '') });
  return {
    value: picked?.id ?? '', options, missing,
    note: missing ? picked.name + ' is not connected. Orbiter uses the system default until it is back.' : '',
  };
}

export function pickMicrophone(listed: Listed, picked: Microphone | null, value: string): Microphone | null {
  const found = listed?.find(({ id }) => id === value) ?? (picked?.id === value ? picked : null);
  return found && { id: found.id, name: found.name };
}
