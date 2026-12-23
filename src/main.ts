import { createApp } from "vue";
import { createPinia } from "pinia";
import App from "./App.vue";
import { vBackdropClose } from "./directives/backdropClose";
import { installGlobalErrorLogging } from "./utils/logger";
import "lxgw-wenkai-screen-webfont/lxgwwenkaiscreen.css";
import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/modal.css";

const app = createApp(App);
installGlobalErrorLogging(app);
app.use(createPinia());
app.directive("backdrop-close", vBackdropClose);
app.mount("#app");
