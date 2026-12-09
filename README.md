# OpenBanner

[Open OpenBanner](https://smitp.cc/openbanner)

Free, open-source 3D spinning liquid-chrome logo & TikTok banner generator built in Rust (CLI + WebAssembly) and React.

<table>
  <tr>
    <td align="center"><video src="https://raw.githubusercontent.com/smit4k/openbanner/main/static/half-life.mp4" width="320" autoplay loop muted playsinline></video><br />Half-Life</td>
    <td align="center"><video src="https://raw.githubusercontent.com/smit4k/openbanner/main/static/nvidia.mp4" width="320" autoplay loop muted playsinline></video><br />NVIDIA</td>
  </tr>
  <tr>
    <td align="center"><video src="https://raw.githubusercontent.com/smit4k/openbanner/main/static/claude-code.mp4" width="320" autoplay loop muted playsinline></video><br />Claude Code</td>
    <td align="center"><video src="https://raw.githubusercontent.com/smit4k/openbanner/main/static/obsidian.mp4" width="320" autoplay loop muted playsinline></video><br />Obsidian</td>
  </tr>
</table>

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
