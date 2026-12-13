# Risuai desktop app (GPUI)

A desktop app for Risuai written in Rust with [GPUI](https://crates.io/crates/gpui).
It is an alternative to the Tauri app in `src-tauri/`, and it is self-contained: it does
not need Node.js at runtime.

## How it works

- **Window:** GPUI owns the window and the event loop. It draws the splash and
  error screens, and the native chat screen (see below).
- **Web UI:** the Risuai web UI runs in the system webview, via [wry](https://crates.io/crates/wry),
  embedded as a child of the GPUI window. It stays hidden until the page has loaded, and it
  follows the window's size. It always runs, even while the native screen is showing:
  it keeps the data and generates the replies.
- **Local backend:** an embedded HTTP server on `127.0.0.1` serves the built web UI and
  implements the API of the Node server (`server/node/server.cjs`). The UI therefore runs
  in its *Node server* mode, with `globalThis.__NODE__ = true` injected into `index.html`:
  - storage: `/api/read`, `/api/write`, `/api/list` and `/api/remove`;
  - `/api/crypto`;
  - the request proxy: `/proxy` and `/proxy2`;
  - `/hub-proxy/*`.

  Data is saved as files, in the same layout as the Node server's `save` folder.
- **Access control:** each launch makes a random session.
  - The webview signs in once through a one-time link; the session lives in an
    `HttpOnly`, `SameSite=Strict` cookie.
  - Requests with any other `Host`, or from another origin, are refused. Other local
    programs and web pages cannot use the API.
- **Single instance:** one copy runs per data folder.
- **Stable origin:** the backend port is remembered, so the webview origin and its
  browser storage stay the same between launches.

## Native chat screen

By default the window shows a chat screen drawn by GPUI instead of the web UI. The bar
at the top switches between **Native** and **Web**, and the choice is remembered.

- **What it shows:** the character list, the chat list of the open character, and the
  open chat.
  - Messages are rendered from the same HTML the web UI makes, after regex scripts and
    other processing: headings, paragraphs, lists, quotes, code blocks, links (as
    underlined text, not clickable), rules and folding `<details>`. Text colors follow the theme.
  - Streaming replies update as they arrive.
- **What it does:** send, stop, continue, regenerate and go back to an earlier reply,
  copy, edit and remove messages, switch the greeting, and open or start chats.
  - Dialogs the web UI would show for these, such as errors, confirmations and
    progress, are shown natively.
  - In the message box, Enter follows the web UI's *send with Enter* setting. In the
    message editor, Ctrl+Enter (Cmd+Enter on macOS) saves and Escape cancels.
- **When the web UI takes over:** the window switches to the web UI by itself, and the
  bar says why, while:
  - the legal notice is not set up;
  - the first-run setup is not done;
  - the settings or the custom GUI editor are open (**Settings** in the bar opens them);
  - a dialog that only the web UI can show is open, such as the terms of service.

  It switches back when that is over.
- **How it works:** the page posts the app state, the open chat and each message's
  rendered HTML (`src/ts/gpui/`) over wry's IPC channel. GPUI sends the user's actions
  back as script calls. The webview is moved just outside the window rather than hidden,
  so that the page keeps running at full speed.
  - Each launch makes a random IPC token that only the app's own page knows. Messages
    without it are dropped.
- **Limits:**
  - Custom HTML and CSS from character cards or plugins are not drawn: their text is
    kept and their styles are dropped.
  - Images, inlays and embedded media show as placeholders with their alt text.
  - Everything else, such as settings, character editing, lorebooks, plugins and
    group chat options, is in the web UI.

## Running it

Build the web UI once, then start the wrapper:

```bash
pnpm install
pnpm build
pnpm gpui            # cargo run --manifest-path src-gpui/Cargo.toml
pnpm gpui --devtools # options after the script name go to the wrapper
```

For an optimized binary, `pnpm gpui:build` builds the web UI and then
`src-gpui/target/release/risuai-gpui`.

The wrapper looks for the built UI in this order:

1. `dist/` next to the executable;
2. `../Resources/dist` (a macOS bundle);
3. `../share/risuai-gpui/dist`;
4. `./dist`;
5. the repository's `dist/`.

To ship it, copy `dist/` next to the binary, or pass `--dist`.

### Options

| Option | Environment variable | Meaning |
| --- | --- | --- |
| `--dist <DIR>` | `RISU_GPUI_DIST` | Built web UI to serve |
| `--data-dir <DIR>` | `RISU_GPUI_DATA_DIR` | Wrapper state and webview profile. Default: the platform's app data folder, e.g. `~/.local/share/risuai-gpui` on Linux |
| `--save-dir <DIR>` | `RISU_GPUI_SAVE_DIR` | Risuai data. Default: `<data-dir>/save`. A Node server `save` folder can be used as is |
| `--port <PORT>` | `RISU_GPUI_PORT` | Backend port. Default: the one picked on first launch |
| `--devtools` | | Enable the webview's developer tools (always on in debug builds) |
| `--server-only` | | Run only the backend and print a one-time link that opens it in a browser |

`RUST_LOG` controls logging, for example `RUST_LOG=debug`. With `RISU_GPUI_DIAG` set,
the log also says every 5 seconds how many frames and timer ticks the page ran in the
last second, to check that it keeps running while the native screen is showing.

Like the Node server, the wrapper only marks the legal notice as handled when you set
`VITE_RISU_LEGAL_CONFIGURED=true` in its environment. Read `src/lib/Others/Legal.svelte`
before you do.

## Requirements

- **Rust:** a recent stable toolchain. GPUI 0.3 does not build with Rust 1.97 or older; it
  was tested with 1.100.
- **Linux:** X11, or XWayland on a Wayland desktop. wry can only embed a webview into an
  X11 window, so the wrapper sets `GDK_BACKEND=x11` itself.
  - It needs WebKitGTK 4.1 and GTK 3.
  - On Debian or Ubuntu, building needs:

    ```bash
    sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev \
      libxkbcommon-x11-dev libxcb1-dev libx11-xcb-dev libfontconfig-dev \
      libfreetype-dev libvulkan1
    ```

    A Vulkan driver is also needed, for example `mesa-vulkan-drivers`.
- **Windows:** the WebView2 runtime, which comes with Windows 11.
- **macOS:** nothing extra (it uses WKWebView).

## Limitations

- **Testing:** only Linux (X11) has been tested so far. The Windows and macOS code paths
  build on the same crates but have not been run.
- **Existing data:** data from the Tauri app is not imported. Point `--save-dir` at a Node
  server `save` folder to reuse that data.
- **Streaming relay:** `/proxy-stream-jobs` (the Node server's WebSocket streaming relay)
  is not implemented. The UI then falls back to `/proxy2`, which still streams responses.
- **Streaming and CORS:** as with the Node server, the page fetches streamed replies
  itself, so the provider must allow cross-origin requests. Hosted APIs do. For a
  model server on your own machine or network that does not, turn on **Local Network
  Mode** in the advanced settings: requests then go through the app's proxy.
- **Not included:** the Node server's password login and OAuth endpoints. The desktop app
  does not need them.
