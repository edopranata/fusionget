import { getCurrentWindow } from "@tauri-apps/api/window";
import { createApp } from "vue";
import App from "./App.vue";
import Mini from "./Mini.vue";
import "./style.css";
import "./theme";

const { label } = getCurrentWindow();
document.documentElement.dataset.window = label;
createApp(label === "mini" ? Mini : App).mount("#app");
