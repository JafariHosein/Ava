export type OverlaySize = "compact" | "medium" | "large";
export type OverlayPosition = "bottom" | "top" | "left" | "right";
export type HotkeyMode = "hold" | "toggle";

export interface Settings {
  hotkey: string;
  hotkeyMode: HotkeyMode;
  microphoneId: string | null;
  microphoneName: string | null;
  typeEnabled: boolean;
  appendSpace: boolean;
  launchAtStartup: boolean;
  overlaySize: OverlaySize;
  overlayPosition: OverlayPosition;
}

export interface PreferencesPatch {
  hotkeyMode: HotkeyMode;
  microphoneId: string | null;
  microphoneName: string | null;
  typeEnabled: boolean;
  appendSpace: boolean;
  launchAtStartup: boolean;
  overlaySize: OverlaySize;
  overlayPosition: OverlayPosition;
}

export interface HotkeyStatus {
  registered: boolean;
  accelerator: string | null;
  error: string | null;
}

export interface EngineStatus {
  state: "loading" | "ready" | "error" | string;
  message: string | null;
  loadMs: number | null;
  threads: number;
  model: string;
  language: string;
}

export interface PlatformInfo {
  os: string;
  session: string;
  hotkeySupported: boolean;
  typingSupported: boolean;
  typingMethod: string;
  notes: string[];
}

export interface PathsInfo {
  configDir: string;
  modelsDir: string;
  settingsFile: string;
  historyFile: string;
}

export interface HistoryEntry {
  id: string;
  text: string;
  createdAt: number;
  durationMs: number;
  elapsedMs: number | null;
  source: "dictation" | "test" | string;
}

export interface LabClipInfo {
  name: string;
  origin: "record" | "file" | string;
  durationMs: number;
}

export interface Bootstrap {
  settings: Settings;
  hotkeyStatus: HotkeyStatus;
  engineStatus: EngineStatus;
  platform: PlatformInfo;
  paths: PathsInfo;
  labClip: LabClipInfo | null;
  version: string;
}

export interface MicrophoneInfo {
  id: string;
  name: string;
  isDefault: boolean;
  isAvailable: boolean;
  channels: number | null;
  sampleRate: number | null;
  sampleFormat: string | null;
  deviceType: string | null;
  connection: string | null;
  manufacturer: string | null;
}

export interface ActiveMicrophone {
  id: string;
  name: string;
  sampleRate: number;
  channels: number;
  sampleFormat: string;
}

export interface LevelFrame {
  levels: number[];
  rms: number;
  db: number;
}

export interface Transcript {
  text: string;
  elapsedMs: number;
  durationMs: number;
  beam: number;
}

export interface OverlayPayload {
  state: string;
  title: string;
  detail: string | null;
}

export type TabId = "hotkey" | "overlay" | "microphone" | "history" | "lab" | "about";
