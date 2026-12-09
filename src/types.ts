export type Item = { id: string; type: 'chat' | 'project'; title: string; provider: string; url: string; folder: string; note: string; pinned: boolean; updated: number; projectId?: string; tags?: string[] };
export type LaunchId = 'claude' | 'chatgpt' | 'grok' | 'gemini';
export type Settings = { grok: boolean; compact: boolean; robot: boolean; windowX?: number; windowY?: number; apps: Record<LaunchId, boolean>; defaultApp: '' | LaunchId };
