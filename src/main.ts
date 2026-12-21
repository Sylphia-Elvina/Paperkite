import { createApp } from "vue";
import { createPinia } from "pinia";
import App from "./App.vue";
import { vBackdropClose } from "./directives/backdropClose";
import "lxgw-wenkai-screen-webfont/lxgwwenkaiscreen.css";
import "./styles/tokens.css";
import "./styles/base.css";

const app = createApp(App);
app.use(createPinia());
app.directive("backdrop-close", vBackdropClose);
app.mount("#app");
