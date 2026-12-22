import { invoke } from "@tauri-apps/api/core";
import type { InstallMode, UpdateStatus } from "../types";

/** The app update: its status, kept current while the component is up, and the commands. */
export function useUpdates() {
  const status = ref<UpdateStatus>({ state: "idle" });
  const mode = ref<InstallMode | null>(null);
  const error = ref("");
  const busy = computed(() =>
    ["checking", "downloading", "installing"].includes(status.value.state),
  );
  let timer: ReturnType<typeof setTimeout> | undefined;
  let disposed = false;
  const refresh = async () => {
    try {
      status.value = await invoke<UpdateStatus>("get_update_status");
    } catch {
      // The windows load before the backend has registered its state: the next round asks again.
    }
  };
  const poll = async () => {
    await refresh();
    if (!mode.value)
      mode.value = await invoke<InstallMode>("get_install_mode").catch(
        () => null,
      );
    if (!disposed) timer = setTimeout(poll, busy.value ? 500 : 2000);
  };
  void poll();
  onScopeDispose(() => {
    disposed = true;
    clearTimeout(timer);
  });

  async function run(name: string) {
    error.value = "";
    // Follow it from now on, not from the next idle round.
    clearTimeout(timer);
    timer = setTimeout(poll, 500);
    try {
      await invoke(name);
    } catch (e) {
      error.value = String(e);
    }
    await refresh();
  }
  const check = () => {
    status.value = { state: "checking" };
    return run("check_for_updates");
  };
  /** Downloads, verifies and installs the update found, then the app restarts. */
  const install = () => {
    if (status.value.state === "available")
      status.value = {
        state: "downloading",
        version: status.value.version,
        downloaded: 0,
        total: null,
      };
    return run("install_update");
  };
  const openReleases = () => run("open_releases_page");

  const line = computed(() => {
    const v = status.value;
    switch (v.state) {
      case "idle":
        return "Check for a newer signed release.";
      case "checking":
        return "Checking…";
      case "upToDate":
        return `Up to date · ${v.current}`;
      case "available":
        return `Version ${v.version} available`;
      case "downloading":
        return `Downloading ${v.version} · ${v.total ? Math.round((100 * v.downloaded) / v.total) + "%" : "…"}`;
      case "installing":
        return `Installing ${v.version}…`;
      case "failed":
        return v.message;
    }
  });
  return { status, mode, error, busy, line, check, install, openReleases };
}
