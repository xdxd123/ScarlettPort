# ScarlettPort launcher

Native Rust launcher (eframe/egui). It embeds no runtime. It runs the engines from a `runtime`
folder beside `ScarlettPort.exe` (the release ZIP has both). It downloads program files in two
cases only, each started by a click and each checked by SHA-256 before it is kept: its own update
from GitHub Releases (the ZIP is unpacked and swapped in at the next start, previous version kept),
and AMD's two FidelityFX frame generation DLLs from AMD's GitHub (each checked against a pinned
SHA-256, saved in `%LOCALAPPDATA%\ScarlettPort\fidelityfx`). For a Local build it copies the bundled
`D3D12` folder beside your `scarlett.exe` if it is missing. Settings live in
`%LOCALAPPDATA%\ScarlettPort\launcher.json`. Network: an optional update check against GitHub
Releases (`src/update.rs`). Discord status over the local IPC pipe
(`src/discord.rs`, `DISCORD_APP_ID`, empty until the project's app exists). One-click hardware
report (`src/report.rs`) opens a prefilled issue.

- **Play**: pick the folder containing `game_scarlett_master.exe`, press Prepare shaders once, then PLAY.
  The header shows your own game's splash art, read from that folder at run time (nothing is shipped).
- **Engines**: World (ScarlettPort runtime, `engine.exe`, default) and Classic (XCL, `runtime\xcl.exe`, when present).
- **Shader build** (`src/shaderbuild.rs`): World runs `scarlett shaders` and then `scarlett warm` (about 20 min, estimated); Classic runs
  `xcl shaders ... --precompile --pipelines --only cs`. Progress per phase with the current step and its
  elapsed time; parallel jobs bounded by CPU count and free RAM; resumable (`<cache>\build-*.json`);
  optional skip of slow steps (Settings, Options).
- **Presets** (`src/presets.rs`): Stable (the engine's own `play` setup), Experimental (unproven
  switches, for a local build) and Custom. **Runtime**: Bundled, or a Local build (any
  `scarlett.exe`; updates never touch it).
- **Settings, Features** (`src/tuning.rs`): full textures, HDR, PlayStation pads, rumble, keyboard
  hints, frame cap, upscaler/FSR/frame generation, Discord. Passed to the runtime on the command line
  (`--set NAME=VALUE`) and in the environment. A copy is kept in
  `%LOCALAPPDATA%\ScarlettPort\scarlett.toml` for reference. The runtime does not read that file.
- **Verify game files** (`src/verify.rs`): archives, a complete `pack\` (flags a missing or split
  one), `dump-manifest.log`, links, empty files. Read-only.
- **Saves** (`scarlett saves`), **Logs and crashes** (`scarlett crashes list`, copy report), a
  performance readout after each run (`src/perf.rs`), and a first-run wizard.
- **Progress notes**, **Links**.

## Build

```
cd launcher
cargo build --release --locked      # -> target\release\ScarlettPort.exe
```

Put `scarlett.exe` and its `D3D12\` folder in `target\release\runtime\`, or set `SCARLETT_RUNTIME_DIR`.
`ScarlettPort.exe --screenshot=FILE.png` renders the window to a PNG and exits; `--page=play|verify|saves|logs|settings`,
`--tab=runtime|features|...` and `--wizard=0..4` pick what it shows.
Releases: `.github/workflows/release.yml` (tag `v*`).