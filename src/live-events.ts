export type Transcript = {
  session_id: number;
  text: string;
  is_final: boolean;
  seq: number;
  elapsed_ms: number;
};

/** Keep a live partial even when the window has not yet heard which session is open.
 *  A named session still rejects another capture; a late seq or anything after the final is ignored. */
export function nextTranscript(previous: Transcript | null, incoming: Transcript, session: number | null) {
  if (session != null && incoming.session_id !== session) return previous;
  if (previous && previous.session_id !== incoming.session_id) {
    return incoming.session_id > previous.session_id ? incoming : previous;
  }
  if (previous && (previous.is_final || incoming.seq <= previous.seq)) return previous;
  return incoming;
}

/** Words to paint for this capture. Arming still holds the previous session id, so a newer partial counts. */
export function livePartialText(
  partial: Transcript | null,
  phase: string,
  session: number | null,
  ended: number,
) {
  if (!partial || (phase !== 'arming' && phase !== 'listening' && phase !== 'transcribing')) return '';
  if (partial.session_id <= ended) return '';
  if (session != null && phase !== 'arming' && partial.session_id !== session) return '';
  return partial.text;
}

/** The Voice bar line: live words win over drawer status, and the full text is kept. */
export function voiceBarLine({
  phase,
  liveText,
  drawerMode,
  drawerStatus,
  clarify,
  line,
}: {
  phase: string;
  liveText?: string;
  drawerMode?: boolean;
  drawerStatus?: string;
  clarify?: boolean;
  line?: string;
}) {
  const capturing = phase === 'listening' || phase === 'transcribing' || phase === 'arming';
  if (capturing) {
    if (liveText) return liveText;
    if (line) return line;
    if (phase === 'listening') return 'Listening…';
    if (phase === 'transcribing') return 'Transcribing…';
    return 'Opening the microphone…';
  }
  if (drawerMode) return drawerStatus || '';
  if (clarify) return 'Which chat, project or bot?';
  if (line) return line;
  return '';
}

export type DriveEntry = {
  id: number;
  session_id: number;
  description: string;
  step?: number;
  total?: number;
  phase: 'pending' | 'planning' | 'executing' | 'done' | 'stopped';
  countdown_ms: number | null;
  /** Why this step needs a second look. Absent for routine ones. */
  risk?: string | null;
  /** The step pastes the clipboard, so Cancel is the button Enter presses. */
  paste?: boolean;
  /** Escape twice works from any application, not only while Orbiter has focus. */
  escape?: boolean;
};

export function updateLog(log: DriveEntry[], entry: DriveEntry) {
  const last = log.at(-1);
  if (last && entry.id < last.id) return log;
  if (last?.id === entry.id && (last.phase === 'done' || last.phase === 'stopped' || entry.phase === 'pending')) return log;
  const history = last?.session_id === entry.session_id ? log.filter(row => row.id !== entry.id && row.phase !== 'planning') : [];
  return [...history.slice(-4), entry];
}
