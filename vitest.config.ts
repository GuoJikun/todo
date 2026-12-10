import { defineConfig } from "vitest/config";

/**
 * 单测只覆盖 store 的纯逻辑，不加载 Vue 组件，所以不需要 DOM 环境，
 * 也就不必引 happy-dom。将来要测组件再改 environment 并补上 vue 插件。
 */
export default defineConfig({
  test: {
    environment: "node",
    include: ["src/**/*.spec.ts"],
  },
});
