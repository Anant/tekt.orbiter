import type { ModelSettings, VoiceSettings } from './settings/voice-contract';
export type Item = { id: string; type: 'chat' | 'project'; title: string; provider: string; url: string; folder: string; note: string; pinned: boolean; updated: number; projectId?: string; tags?: string[]; accountId?: string };
export type LaunchId = 'claude' | 'chatgpt' | 'grok' | 'gemini' | 'copilot';
export type PillPlace = 'cursor' | 'center' | 'top-left' | 'top-right' | 'bottom-left' | 'bottom-right';
export type ChatSort = 'recent' | 'alpha';
export type MicConsent = 'unset' | 'granted' | 'denied';
export type ReleaseChannel = 'stable' | 'dev';
export type DockSide = 'left' | 'right';
export type Settings = { grok: boolean; compact: boolean; robot: boolean; floatingRobot: boolean; dockSide: DockSide; edgeSliver: boolean; insertDraft: boolean; microphoneConsent: MicConsent; windowX?: number; windowY?: number; windowPhysicalX?: number; windowPhysicalY?: number; pillPlace: PillPlace; chatSort: ChatSort; apps: Record<LaunchId, boolean>; defaultApp: '' | LaunchId; defaultBrowser: string; providerBrowsers: Record<string, string>; updateChannel?: ReleaseChannel; voice: VoiceSettings; models: ModelSettings };
