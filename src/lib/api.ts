import { invoke } from "@tauri-apps/api/core";
import type {
  ActiveMicrophone,
  Bootstrap,
  HistoryEntry,
  LabClipInfo,
  MicrophoneInfo,
  PreferencesPatch,
  Settings,
  Transcript,
} from "./types";

function devicePayload(deviceId: string | null | undefined) {
  return { deviceId: deviceId && deviceId.trim() ? deviceId : null };
}

export const api = {
  bootstrap: () => invoke<Bootstrap>("bootstrap"),
  hideToTray: () => invoke<void>("hide_to_tray"),

  setHotkey: (accelerator: string) => invoke<Settings>("set_hotkey", { accelerator }),
  setHotkeyCapture: (active: boolean) => invoke<void>("set_hotkey_capture", { active }),
  setPreferences: (patch: PreferencesPatch) => invoke<Settings>("set_preferences", { patch }),

  listHistory: () => invoke<HistoryEntry[]>("list_history"),
  deleteHistory: (id: string) => invoke<void>("delete_history", { id }),
  clearHistory: () => invoke<void>("clear_history"),
  copyHistory: (id: string) => invoke<void>("copy_history", { id }),
  retypeHistory: (id: string) => invoke<void>("retype_history", { id }),

  listMicrophones: () => invoke<MicrophoneInfo[]>("list_microphones"),
  startMicTest: (deviceId: string | null) =>
    invoke<ActiveMicrophone>("start_mic_test", devicePayload(deviceId)),
  stopMicTest: () => invoke<void>("stop_mic_test"),

  labRecordStart: (deviceId: string | null) =>
    invoke<ActiveMicrophone>("lab_record_start", devicePayload(deviceId)),
  labRecordStop: () => invoke<LabClipInfo>("lab_record_stop"),
  labCancelRecording: () => invoke<void>("lab_cancel_recording"),
  labImportFile: (path: string) => invoke<LabClipInfo>("lab_import_file", { path }),
  labGetClip: () => invoke<LabClipInfo | null>("lab_get_clip"),
  labClearClip: () => invoke<void>("lab_clear_clip"),
  labTranscribe: () => invoke<Transcript>("lab_transcribe"),

  copyText: (text: string) => invoke<void>("copy_text", { text }),
  openExternal: (url: string) => invoke<void>("open_external", { url }),
  openConfigDir: () => invoke<void>("open_config_dir"),
};

export function errorMessage(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  if (error && typeof error === "object" && "message" in error) {
    return String((error as { message: unknown }).message);
  }
  return "خطای ناشناخته‌ای رخ داد. دوباره تلاش کن.";
}
