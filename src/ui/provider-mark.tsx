import { MARKS } from '../../browser-extension/providers/marks.js';

const PATHS: Record<string, string> = MARKS;

const COLORS: Record<string, string> = {
  claude: '#dfaa88',
  chatgpt: '#8fceb7',
  grok: '#ccd4dc',
  'grok-bot': '#ccd4dc',
  gemini: '#9bb7f0',
  copilot: '#e7b3d1',
};

export default function ProviderMark({ id, size = 18 }: { id: string; size?: number }) {
  const d = PATHS[id];
  if (!d) return null;
  return <svg className="provider-glyph" viewBox="0 0 24 24" width={size} height={size} aria-hidden="true" style={{ color: COLORS[id] }}>
    <path fill="currentColor" fillRule="evenodd" d={d} />
  </svg>;
}
