# BubbleIn

Live: https://bubblein.aliflab.org/

Visual knowledge mapping: information as bubbles (central and connected nodes) with free-form relationships, organised into boards.
Written in Rust with [Leptos](https://leptos.dev), compiled to WebAssembly, and run entirely in the browser. Data autosaves to `localStorage`; the Save button (Ctrl+S) saves on demand.

## Run

```sh
rustup target add wasm32-unknown-unknown
trunk serve --release             # then open http://bubblein.localhost:8080 (or http://localhost:8080)
trunk build --release             # static site in dist/
cargo test                        # model, CSV and layout tests
```

On Windows without the Visual Studio C++ build tools, use the GNU toolchain (`rustup override set stable-x86_64-pc-windows-gnu`) and put a mingw-w64 `bin` folder (for example WinLibs) on `PATH`. The Leptos macros need `dlltool`.

## Using it

| Action | How |
|---|---|
| New central bubble | Double-click the canvas, press `C`, or use the toolbar's **Central** button |
| Add connected bubble | Select a bubble, then press `Tab`, use the hover `+`, or the toolbar's **Connected** button |
| Edit text | Double-click, `Enter` or `F2`. `Shift+Enter` adds a new line, `Esc` cancels |
| Connect | Drag the ● handle onto another bubble, or press **Connect** / `L` and click two bubbles |
| Disconnect | Click a line, then press `Del` or click the × |
| Label a relationship | Select a line and type in the panel |
| Move | Drag bubbles. Shift-drag or Ctrl-click selects several |
| Pan / zoom | Drag the background / scroll wheel, `+` `-`, `F` fit, `0` reset |
| Delete | `Del` |
| Share | **Share** asks for 1, 3 or 7 days, then copies a link holding the whole board. Whoever opens it sees the board read-only (pan, zoom, select), and it isn't added to their boards. After the chosen time the link stops opening. The board is still inside the link, so this keeps casual viewers out, not determined ones |
| Export | **Export CSV**: one row per node and connection, UTF-8 with BOM for Excel |

## Code map

- `src/model.rs`: Board, Node and Edge, plus pure graph operations
- `src/store.rs`: reactive app state and every user action
- `src/storage.rs`: persistence; swap this file to move to IndexedDB or a backend
- `src/csv.rs`, `src/layout.rs`: CSV export and free-spot placement for new bubbles
- `src/components/`: canvas (SVG edges plus HTML bubbles), sidebar, toolbar, panel
