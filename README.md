# Brick Breaker AI — Native 60fps Game & Soft Marimba ASMR

A clean, authentic 60fps Brick Breaker (Ballz) game and deterministic `480 Hz` physics AI written in pure Rust (`tiny-skia` + `minifb`), with a built-in `1080×1920 @ 60fps` MP4 + `48 kHz` stereo **soft wooden marimba ASMR** exporter.

Built for [**Sayat Labs**](https://www.youtube.com/@sayatlabs).

## Features
- **Authentic Native Game UI (`src/render.rs`):** Full mobile-style `SCORE / STAGE / BEST` header, 3-star stage progress bar, pulsing green `+1` extra-ball pickup orbs, clean white dotted aim assist, pearl-white balls with subtle trails, shatter shards, and native 3-star `STAGE CLEAR` celebration.
- **Deterministic `480 Hz` Physics & AI (`src/physics.rs`, `src/ai.rs`):** Exact circle-vs-rounded-brick collision shared bit-for-bit between live physics and aim-line preview, plus a multi-stage lookahead AI (`10.77×` higher average damage than naive shots across procedural stages).
- **Soft Velvety Wooden Marimba ASMR (`src/audio.rs`):** Warm `C4–G5` (`261–784 Hz`) felt-mallet rosewood marimba tones, gentle bubble-pop brick clears, low-pass filtered warm stereo room ambiance, and a lush `C-Maj9` victory chord.

## Usage
```bash
# Play manually with mouse or watch Auto-Play AI interactively
cargo run --release

# Run physics, ray-alignment, and AI tests + benchmark
cargo test --release
cargo run --release -- --bench

# Export a 1080x1920 @ 60fps pure-gameplay ASMR Short directly to MP4 (requires ffmpeg in PATH)
cargo run --release -- --render-short --preset=razor --theme=obsidian --out=brick_breaker_short.mp4
```

### Interactive Controls
- `Space` — Toggle AI Auto-Play / Mouse Aim
- `N` — Next procedural stage
- `T` — Switch color palette (`Obsidian Neon` / `Midnight Prism`)
- `R` — Reset Stage 47 showcase

## License
[MIT](LICENSE)
