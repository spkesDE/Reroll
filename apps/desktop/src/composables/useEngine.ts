import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { AppConfig, Snapshot } from "../types";
import type { InjectionKey, Ref } from "vue";

const key: InjectionKey<EngineContext> = Symbol("engine");
interface EngineContext {
  snapshot: Readonly<Ref<Snapshot | null>>;
  config: Readonly<Ref<AppConfig | null>>;
  error: Ref<string>;
  save: (patch: Partial<AppConfig>) => Promise<void>;
}
/**
 * Invoke once the backend can answer. The windows load before the backend's setup has registered
 * its state, so a command sent in the first moments fails with "state not managed". Those, and only
 * those, are retried for a few seconds; any other error is a real one.
 */
async function invokeAtStart<T>(command: string): Promise<T> {
  for (let attempt = 0; ; attempt++) {
    try {
      return await invoke<T>(command);
    } catch (e) {
      if (attempt >= 40 || !String(e).includes("state not managed")) throw e;
      await new Promise((resolve) => setTimeout(resolve, 150));
    }
  }
}
export function provideEngine(overlay: boolean) {
  const snapshot = shallowRef<Snapshot | null>(null);
  const config = ref<AppConfig | null>(null);
  const error = ref("");
  let disposed = false;
  let received = false;
  const unlisten = listen<Snapshot>("snapshot", (e) => {
    if (!disposed) {
      received = true;
      snapshot.value = e.payload;
    }
  });
  const fetchSnapshot = async () => {
    try {
      const initial = await invokeAtStart<Snapshot>("get_snapshot");
      if (!disposed && !received) snapshot.value = initial;
    } catch (e) {
      error.value = String(e);
    }
  };
  void fetchSnapshot();
  if (!overlay)
    void invokeAtStart<AppConfig>("get_config")
      .then((value) => {
        if (!disposed) config.value = value;
      })
      .catch((e) => (error.value = String(e)));
  onScopeDispose(() => {
    disposed = true;
    void unlisten.then((fn) => fn()).catch(console.error);
  });
  const save = async (patch: Partial<AppConfig>) => {
    error.value = "";
    try {
      await invoke("save_settings", {
        settings:
          "leagueDir" in patch
            ? { ...patch, leagueDir: patch.leagueDir ?? "" }
            : patch,
      });
      config.value = await invoke<AppConfig>("get_config");
    } catch (e) {
      error.value = String(e);
    }
  };
  const context = {
    snapshot: shallowReadonly(snapshot),
    config: readonly(config),
    error,
    save,
  } as EngineContext;
  provide(key, context);
  return context;
}
export function useEngine() {
  const context = inject(key);
  if (!context) throw new Error("Engine context unavailable");
  return context;
}
