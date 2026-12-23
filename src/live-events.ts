export type Transcript = {
  session_id: number;
  text: string;
  is_final: boolean;
  seq: number;
  elapsed_ms: number;
};

export function nextTranscript(previous: Transcript | null, incoming: Transcript, session: number | null) {
  if (incoming.session_id !== session) return previous;
  if (previous?.session_id === session && (previous.is_final || incoming.seq <= previous.seq)) return previous;
  return incoming;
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
