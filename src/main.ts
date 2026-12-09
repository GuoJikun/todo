import { createApp } from "vue";
import { createPinia } from "pinia";

import App from "./App.vue";
import { tauriPersist } from "./stores/persist";
import { initAppearance } from "./theme";
import "./style.css";

// 首屏配色已由 index.html 的内联脚本定好，这里补上「跟随系统」的后续监听
initAppearance();

const pinia = createPinia();
pinia.use(tauriPersist);

createApp(App).use(pinia).mount("#app");
