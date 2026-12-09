# OpenBanner

Free, open-source 3D spinning liquid-chrome logo & TikTok banner generator built in Rust (CLI + WebAssembly) and React.

## Workspace Structure

- `crates/openbanner-core` — Pure-Rust 2D silhouette extraction (PNG, SVG, WebP, JPEG), beveled 3D extrusion, studio HDRI liquid-chrome software rasterizer, hand PNG compositor, and animated GIF encoder.
- `crates/openbanner-cli` — Native headless CLI renderer using Rayon and `ffmpeg` for 1080p 60fps H.264 MP4 & GIF export.
- `crates/openbanner-wasm` — WebAssembly bindings (`wasm-bindgen`) powering real-time browser preview and GIF rendering.
- `web/` — Vite + React + TypeScript web studio with WebCodecs (`VideoEncoder`) + `mp4-muxer` browser MP4 export.
- `assets/hands/` — Bundled pointing-hand PNG overlays (`classic` and `chrome`).

## CLI Usage

```bash
cargo run -p openbanner-cli --release -- \
  --logo path/to/logo.svg \
  --output banner.mp4 \
  --width 1920 --height 1080 \
  --fps 60 --duration 3.0 \
  --hands classic
```

Supports `--format mp4|gif|png`, `--material match-logo|liquid-chrome|gold|rose-gold|obsidian|custom`, `--hands classic|chrome|custom|none`, and `--auto-remove-bg` for solid-background logos.

## Web Studio Development

```bash
# 1. Build WASM package
wasm-pack build crates/openbanner-wasm --target web --out-dir pkg

# 2. Run Vite dev server
cd web
npm install
npm run dev
```
