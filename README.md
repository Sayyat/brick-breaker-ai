# Endless Brick Breaker AI — Native 60fps Game & Soft Marimba ASMR

An authentic endless 60fps Brick Breaker (Ballz) game and deterministic `480 Hz` physics AI written in pure Rust (`tiny-skia` + `minifb`), with a built-in `1080×1920 @ 60fps` MP4 + `48 kHz` stereo **soft wooden marimba ASMR** exporter.

Built for [**Sayat Labs**](https://www.youtube.com/@sayatlabs).

## Features
- **Authentic Endless Ballz Rules (`src/physics.rs`):**
  - After each turn, the number of new rows dropping from the top depends on remaining occupied rows (`0` left → `4` rows, `1` left → `3` rows, `2` left → `2` rows, `3+` left → `1` row).
  - For the next single shot, your ball count multiplies by the exact number of newly added rows (`×4`, `×3`, `×2`, or `×1`)!
  - Smooth magnetic ball return to the floor when the board clears or when recalling balls (`C`).
- **Bit-Exact Physics & Lookahead AI (`src/ai.rs`):** Exact `480 Hz` circle-vs-rounded-brick collision shared bit-for-bit between live physics and the white dotted aim assist line, plus a multi-stage physics AI optimizer.
- **Soft Velvety Wooden Marimba ASMR (`src/audio.rs`):** Warm `C4–G5` (`261–784 Hz`) felt-mallet rosewood marimba tones, gentle bubble-pop brick breaks, low-pass filtered warm stereo room ambiance, and a plush `C-Maj9` chord on All Clear.

## Usage
```bash
# Play endless mode from Turn 1 (mouse aim or AI Auto-Play)
cargo run --release

# Run physics, ray-alignment, and All-Clear x4 tests + benchmark
cargo test --release
cargo run --release -- --bench

# Export a 1080x1920 @ 60fps back-to-back All-Clear ASMR Short to MP4 (requires ffmpeg)
cargo run --release -- --render-short --theme=obsidian --out=brick_breaker_short.mp4
```

### Interactive Controls
- **Left Click** — Shoot along the white dotted aim line
- `Space` — Toggle AI Auto-Play / Mouse Aim
- `C` — Recall flying balls immediately
- `D` — Jump to high-wave `All Clear → ×4` showcase board
- `T` — Switch color palette (`Obsidian Neon` / `Midnight Prism`)
- `R` — Restart endless run from Turn 1

## License
[MIT](LICENSE)
