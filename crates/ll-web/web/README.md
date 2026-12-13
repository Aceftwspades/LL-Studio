# LL Studio in the browser

The web build (PLAN M10): pick a style, a built-in wood, a size and a
number of layers, see the whole stack or each layer with the cutting time,
and download the cut files as SVG, LightBurn projects or GRBL G-code.
Everything runs in the page; nothing is uploaded.

## Building

You need the WebAssembly target and `wasm-bindgen` at the version the
workspace locks:

```bash
rustup target add wasm32-unknown-unknown
```

```bash
cargo install wasm-bindgen-cli --version 0.2.130
```

Then, from the repository's root:

```bash
cargo build --release -p ll-web --target wasm32-unknown-unknown
```

```bash
wasm-bindgen --target web --out-dir crates/ll-web/web/pkg target/wasm32-unknown-unknown/release/ll_web.wasm
```

Copy `index.html` next to the generated `ll_web.js` and `ll_web_bg.wasm`
(or change the import path), and serve the folder over HTTP (a browser
won't load WebAssembly from a `file://` page):

```bash
cd crates/ll-web/web/pkg && cp ../index.html . && python3 -m http.server 8000
```

Then open http://localhost:8000.
