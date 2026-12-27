import { browserMark } from './source-browser.mjs';

/** The small mark on an index row. The name sits beside it; this only distinguishes the browser. */
export default function BrowserMark({ name, size = 11 }: { name: string; size?: number }) {
  const mark = browserMark(name);
  if (!mark) return null;
  return <svg className="browser-glyph" viewBox="0 0 24 24" width={size} height={size} aria-hidden="true" style={{ color: mark.color }}>
    <circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" strokeWidth="1.7" />
    <text x="12" y={mark.letter.length > 1 ? 15.5 : 16} textAnchor="middle" fontSize={mark.letter.length > 1 ? 8 : 11} fontFamily="Manrope, sans-serif" fill="currentColor">{mark.letter}</text>
  </svg>;
}
