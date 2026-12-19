import { createApp } from "vue";
import { createRouter, createMemoryHistory } from "vue-router";
import { routes } from "vue-router/auto-routes";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { invoke } from "@tauri-apps/api/core";
import App from "./App.vue";
import "./styles.css";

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
