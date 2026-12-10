import { createApp } from "vue";
import { createPinia } from "pinia";

import App from "./App.vue";
import { initMaterial } from "./preferences/material";
import { tauriPersist } from "./stores/persist";
import { initAppearance, migrateLegacyAppearance } from "./preferences/theme";
import { initUpdate } from "./update";
import "./styles/style.css";
import "./styles/dialog.css";

// 首屏配色已由 index.html 的内联脚本定好，initAppearance 里只补「跟随系统」的后续监听

/**
 * 先问清窗口材质再挂载。
 *
 * 挂着再切会看到「不透明 → 玻璃」的两帧跳变；反过来在挂载前切，
 * 这段 await 里 body 还是空的，用户根本看不见。
 *
 * 顺序不能反：initMaterial 要先把明暗变化的订阅挂上，initAppearance
 * 首次触发时材质才会跟着设对深浅。
 */
async function bootstrap(): Promise<void> {
  // 老版本存在 localStorage 的偏好，趁 settings.json 刚生成时搬进去。
  // 放在最前面：它改的是配色，越早生效越不容易被看见。
  migrateLegacyAppearance();

  await initMaterial();
  initAppearance();

  const pinia = createPinia();
  pinia.use(tauriPersist);

  // 不等它：只是取版本号 + 订阅下载进度，晚几百毫秒就绪也不影响首屏
  void initUpdate();

  createApp(App).use(pinia).mount("#app");
}

void bootstrap();
