import { useCallback, useEffect, useRef, useState } from "react";
import { check as checkForUpdate, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { errorMessage } from "./api";

export type UpdateState =
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "none" }
  | { kind: "available"; version: string; notes: string | null }
  | { kind: "downloading"; version: string; downloaded: number; total: number | null }
  | { kind: "installing"; version: string }
  | { kind: "error"; message: string };

export interface UpdaterController {
  state: UpdateState;
  check: () => void;
  install: () => void;
}

interface UseUpdaterOptions {
  enabled: boolean;
  /** Called when a newer version is found; `silent` is true for the automatic startup check. */
  onAvailable: (version: string, silent: boolean) => void;
}

/**
 * In-app updates backed by the Tauri updater plugin (reads latest.json from the GitHub release,
 * verifies the signature and installs through the platform updater).
 */
export function useUpdater({ enabled, onAvailable }: UseUpdaterOptions): UpdaterController {
  const [state, setState] = useState<UpdateState>({ kind: "idle" });
  const updateRef = useRef<Update | null>(null);
  const busyRef = useRef(false);
  const mountedRef = useRef(true);
  const autoCheckedRef = useRef(false);
  const onAvailableRef = useRef(onAvailable);
  onAvailableRef.current = onAvailable;

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      const pending = updateRef.current;
      updateRef.current = null;
      if (pending) void pending.close().catch(() => undefined);
    };
  }, []);

  const checkNow = useCallback(async (silent: boolean): Promise<void> => {
    if (busyRef.current) return;
    busyRef.current = true;
    if (!silent) setState({ kind: "checking" });
    try {
      const found = await checkForUpdate({ timeout: 20000 });
      if (!mountedRef.current) {
        if (found) void found.close().catch(() => undefined);
        return;
      }
      const previous = updateRef.current;
      updateRef.current = found;
      if (previous && previous !== found) void previous.close().catch(() => undefined);
      if (found) {
        setState({
          kind: "available",
          version: found.version,
          notes: found.body?.trim() ? found.body.trim() : null,
        });
        onAvailableRef.current(found.version, silent);
      } else {
        setState({ kind: "none" });
      }
    } catch (err) {
      if (!mountedRef.current) return;
      // A failed automatic check (offline, no release yet) stays quiet; manual checks report it.
      if (!silent) setState({ kind: "error", message: errorMessage(err) });
    } finally {
      busyRef.current = false;
    }
  }, []);

  const runInstall = useCallback(async (): Promise<void> => {
    const update = updateRef.current;
    if (!update || busyRef.current) return;
    busyRef.current = true;
    let total: number | null = null;
    let downloaded = 0;
    setState({ kind: "downloading", version: update.version, downloaded: 0, total: null });
    try {
      await update.downloadAndInstall((event) => {
        if (!mountedRef.current) return;
        if (event.event === "Started") {
          total = event.data.contentLength ?? null;
          setState({ kind: "downloading", version: update.version, downloaded: 0, total });
        } else if (event.event === "Progress") {
          downloaded += event.data.chunkLength;
          setState({ kind: "downloading", version: update.version, downloaded, total });
        } else if (event.event === "Finished") {
          setState({ kind: "installing", version: update.version });
        }
      });
      if (!mountedRef.current) return;
      // Windows hands off to the installer and exits the process itself; on Linux the fresh
      // AppImage is in place after install, so relaunching boots the new version.
      setState({ kind: "installing", version: update.version });
      updateRef.current = null;
      await relaunch();
    } catch (err) {
      if (!mountedRef.current) return;
      // The update resource may still be usable for a retry; keep it unless it was consumed.
      setState({ kind: "error", message: errorMessage(err) });
      busyRef.current = false;
    }
  }, []);

  // Quiet startup check a couple of seconds after the window is ready.
  useEffect(() => {
    if (!enabled || autoCheckedRef.current) return;
    const timer = window.setTimeout(() => {
      if (autoCheckedRef.current) return;
      autoCheckedRef.current = true;
      void checkNow(true);
    }, 2200);
    return () => window.clearTimeout(timer);
  }, [enabled, checkNow]);

  const requestCheck = useCallback(() => {
    void checkNow(false);
  }, [checkNow]);

  const requestInstall = useCallback(() => {
    void runInstall();
  }, [runInstall]);

  return { state, check: requestCheck, install: requestInstall };
}
