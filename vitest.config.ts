import vue from "@vitejs/plugin-vue";
import { defineConfig } from "vitest/config";

/**
 * 单测以 store 的纯逻辑为主，也用 @vue/test-utils 覆盖几处「点下去必须真的生效」
 * 的开关。既然要加载 `.vue`，就得挂 vue 插件；环境默认仍是 node，
 * 需要 DOM 的文件自己在首行写 `// @vitest-environment happy-dom`。
 */
export default defineConfig({
  plugins: [vue()],
  define: {
    // 组件里用到的构建期常量，测试里给个固定值即可
    __APP_VERSION__: JSON.stringify("0.0.0-test"),
  },
  test: {
    environment: "node",
    include: ["src/**/*.spec.ts"],
  },
});
