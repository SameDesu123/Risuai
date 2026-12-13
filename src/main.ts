import "./ts/polyfill";
import "core-js/actual"
import "./ts/storage/database.svelte"
import App from "./App.svelte";
import { loadData } from "./ts/bootstrap";
import { initHotkey } from "./ts/hotkey";
import { preLoadCheck } from "./preload";
import { mount } from "svelte";

window.addEventListener('vite:preloadError', (event) => {
    console.error("Chunk load error detected:", event);
    alert("The server has been updated or the network connection has been lost. Please refresh the page.");
});

preLoadCheck()
let app = mount(App, {
    target: document.getElementById("app"),
});
loadData()
initHotkey()
if ((globalThis as any).__RISU_GPUI__) {
    // Desktop wrapper with a native chat screen: connect it to the engine.
    import('./ts/gpui/bridge.svelte').catch((error) => {
        console.error('Failed to load the native UI bridge', error)
    })
}
document.getElementById('preloading').remove()

export default app;