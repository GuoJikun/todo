import { createApp } from "vue";
import { createPinia } from "pinia";

import App from "./App.vue";
import { tauriPersist } from "./stores/persist";
import "./style.css";

const pinia = createPinia();
pinia.use(tauriPersist);

createApp(App).use(pinia).mount("#app");
