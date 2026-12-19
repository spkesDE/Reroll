import { defineConfig } from "vite";
import Vue from "@vitejs/plugin-vue";
import VueRouter from "vue-router/vite";
import AutoImport from "unplugin-auto-import/vite";
import Components from "unplugin-vue-components/vite";

export default defineConfig({
  plugins: [
    VueRouter({
      routesFolder: "src/pages",
      dts: "typed-router.d.ts",
      caseSensitive: true,
    }),
    Vue(),
    AutoImport({
      imports: ["vue", "vue-router"],
      dirs: ["src/composables"],
      dts: "auto-imports.d.ts",
    }),
    Components({ dirs: ["src/components"], dts: "components.d.ts" }),
  ],
  clearScreen: false,
  server: {
    port: 16050,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  build: { target: "es2022" },
});
