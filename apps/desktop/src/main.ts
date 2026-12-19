import { createApp } from "vue";
import { createRouter, createMemoryHistory } from "vue-router";
import { routes } from "vue-router/auto-routes";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { invoke } from "@tauri-apps/api/core";
import App from "./App.vue";
import "./styles.css";

// `pnpm dev` in a plain browser: canned snapshots instead of the Tauri backend (src/demo). Left out
// of release builds, where `import.meta.env.DEV` is false and the import is dropped.
if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window)) {
  const { installDemo } = await import("./demo/install");
  installDemo();
}
const label = getCurrentWindow().label;
document.documentElement.dataset.window = label;
const router = createRouter({ routes, history: createMemoryHistory() });
const report = (error: unknown) => {
  console.error(error);
  void invoke("report_frontend_error", {
    message: String(error),
    stack: error instanceof Error ? error.stack : null,
  }).catch(console.error);
};
window.addEventListener("error", (e) => report(e.error ?? e.message));
window.addEventListener("unhandledrejection", (e) => report(e.reason));
const app = createApp(App);
app.config.errorHandler = report;
app.use(router);
void router
  .replace(label === "overlay" ? "/overlay" : "/")
  .then(() => app.mount("#root"));
