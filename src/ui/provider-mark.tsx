import { MARKS } from '../../browser-extension/providers/marks.js';

const PATHS: Record<string, string> = MARKS;

export default function ProviderMark({ id, size = 18 }: { id: string; size?: number }) {
  const d = PATHS[id];
  if (!d) return null;
  return <svg className="provider-glyph" viewBox="0 0 24 24" width={size} height={size} aria-hidden="true" data-provider={id}>
    <path fill="currentColor" fillRule="evenodd" d={d} />
  </svg>;
}
