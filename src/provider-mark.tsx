const PATHS: Record<string, string> = {
  claude: 'M12 2.4 13.7 9.1 20.6 12 13.7 14.9 12 21.6 10.3 14.9 3.4 12 10.3 9.1Z',
  chatgpt: 'M5 5.5h14a2 2 0 0 1 2 2v7.2a2 2 0 0 1-2 2H10l-4.2 3.6v-3.6H5a2 2 0 0 1-2-2V7.5a2 2 0 0 1 2-2Z',
  grok: 'M12 3.2 19.2 7.4 19.2 16.6 12 20.8 4.8 16.6 4.8 7.4Z',
  'grok-bot': 'M8 7.2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2ZM9.2 11.2h1.6v1.6H9.2ZM13.2 11.2h1.6v1.6H13.2Z',
  gemini: 'M12 2.2 13.6 9.4 20.8 12 13.6 14.6 12 21.8 10.4 14.6 3.2 12 10.4 9.4Z M12 9.2 12.6 11.2 14.6 12 12.6 12.8 12 14.8 11.4 12.8 9.4 12 11.4 11.2Z',
  copilot: 'M12 4.5a7.5 7.5 0 1 0 5.6 12.6l-1.7-1.7A5.3 5.3 0 1 1 16.8 8l1.8-1.6A7.5 7.5 0 0 0 12 4.5Z',
};

const COLORS: Record<string, string> = {
  claude: '#dfaa88',
  chatgpt: '#8fceb7',
  grok: '#ccd4dc',
  'grok-bot': '#ccd4dc',
  gemini: '#9bb7f0',
  copilot: '#e7b3d1',
};

/** The same paths as `MARKS` in browser-extension/providers.js. */
export default function ProviderMark({ id, size = 18 }: { id: string; size?: number }) {
  const d = PATHS[id];
  if (!d) return null;
  return <svg className="provider-glyph" viewBox="0 0 24 24" width={size} height={size} aria-hidden="true" style={{ color: COLORS[id] }}>
    <path fill="currentColor" fillRule="evenodd" d={d} />
  </svg>;
}
