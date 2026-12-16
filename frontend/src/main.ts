import { createApp } from "vue";
import App from "./App.vue";
import "./styles/index.css";
import { applyAppearance } from "./lib/actions/view";

applyAppearance();

createApp(App).mount("#app");
