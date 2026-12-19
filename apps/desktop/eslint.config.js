import pluginVue from "eslint-plugin-vue";
import tseslint from "typescript-eslint";
export default [
  { ignores: ["dist/**", "src-tauri/**", "**/*.d.ts"] },
  ...pluginVue.configs["flat/essential"],
  {
    files: ["**/*.vue"],
    languageOptions: { parserOptions: { parser: tseslint.parser } },
    rules: { "vue/multi-word-component-names": "off" },
  },
  {
    files: ["**/*.ts"],
    languageOptions: { parser: tseslint.parser },
    rules: { "@typescript-eslint/no-explicit-any": "off" },
    plugins: { "@typescript-eslint": tseslint.plugin },
  },
];
