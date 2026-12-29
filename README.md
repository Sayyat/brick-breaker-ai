# Brick Breaker — 0.01° Perfect Angle AI

A deterministic `480 Hz` Brick Breaker (Ballz) physics engine and **multi-stage `0.01°` precision lookahead AI** written in pure Rust (`tiny-skia` + `minifb`), with a built-in `1080×1920 @ 60fps` Hook-First MP4 + `48 kHz` stereo **D-Major Pentatonic Kalimba/Marimba ASMR** exporter.

Built for [**Sayat Labs**](https://www.youtube.com/@sayatlabs).

## Features
- **Genuine `0.01°` Physics Optimizer (`src/ai.rs`):** Evaluates `2,000+` real substepped (`480 Hz`, exact circle-vs-rounded-brick) multi-ball trajectories across `12.0°..168.0°`, refining top peaks down to `0.01°` precision to thread razor-thin gaps into the ceiling pocket.
- **Obsidian Neon 60fps Renderer (`src/render.rs`):** Solar-orange to mint-emerald HP gradient bricks, impact flashes, multi-bounce AI laser scanner, cyan-to-gold ceiling comet trails, shatter shards, and 160-piece victory confetti.
- **Studio Stereo ASMR Synth (`src/audio.rs`):** Rate-gated D-Major Pentatonic kalimba/marimba pings + crystalline brick-break chimes with true X-position stereo panning, warm stereo reverb, and a D-Major-9 victory harp arpeggio.

## Verified Benchmarks (`cargo run --release -- --bench`)
- **Razor Chimney 1-Shot Showcase (`300` balls, `44` bricks):** AI tested `2,042` angles → locked **`46.80°`** → **`206` ceiling entries**, **`2,464` hits**, **`44/44 = 100%` single-shot wipe** (`0` bricks remaining!).
- **12 Procedural Fortresses:** AI averages **`10.77×` higher damage** than the naive angle average (`3,536` vs `328`).

## Usage
```bash
# Watch the 0.01° AI or aim manually with mouse
cargo run --release

# Run tests & physics benchmark
cargo test --release
cargo run --release -- --bench

# Export a 1080x1920 @ 60fps Hook-First ASMR Short directly to MP4 (requires ffmpeg in PATH)
cargo run --release -- --render-short --preset=razor --theme=obsidian --out=brick_breaker_short.mp4
```

### Interactive Controls
- `Space` — Toggle `0.01°` AI Autopilot / Mouse Aim
- `N` — Generate next procedural fortress
- `T` — Switch Neon color theme (`Obsidian Neon` / `Midnight Prism`)
- `R` — Reset showcase fortress

## License
[MIT](LICENSE)
