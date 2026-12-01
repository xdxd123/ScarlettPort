# The two runtimes

Both runtimes run a title from your own dump. Each currently gets further at something different.

| | ScarlettPort runtime (`engine`) | XCL (`runtime/xcl`) |
|---|---|---|
| Shader path | RDNA2 to DXIL directly | RDNA2 to HLSL to DXC to DXIL |
| Menus and loading | 30 fps | 30 fps |
| Open world | world reached and gameplay starts on an RTX 3060, Series S profile | world reached, survives 7+ minutes |
| Speed in the world | 11 to 17 fps in the open world (RTX 3060 12 GB + Ryzen 5 5600X, Series S profile, 2026-11-30), processor-bound | not rendering the final image |
| Final image | lit; shadowed areas too dark; the tile-grid overlay is fixed | black |
| Extras | F1 settings menu, F2 and F3 panels, DLSS and frame generation, mouse and keyboard mode, launcher (default engine) | launcher (Classic engine), pipeline journal and offline build, profiles, achievements, crash reports |
| Shader build | `scarlett shaders <dump>` (a few minutes) then `scarlett warm` (the pipelines earlier runs recorded) | `xcl shaders --precompile`: 45 min to hours (slow tail from 83%) |
| Scripts | `setup-scarlett.ps1`, `play-scarlett.ps1`, launcher | `setup.ps1`, `play.ps1`, launcher |

Neither is verified playable.

## ScarlettPort runtime

The source lives in `engine/`. Its fork point is in `engine/UPSTREAM.md`; upstream forks, community pull requests, our speed branches and our changes merged in. It includes the `image_bvh_intersect_ray` / `image_bvh64_intersect_ray` emulation (`crates/scarlett-shader/src/emit/intersect.rs`), so ray-tracing compute programs translate. Credits and the full lineage: [`CREDITS.md`](../CREDITS.md).

```powershell
.\scripts\setup-scarlett.ps1
.\scripts\play-scarlett.ps1 -Game "D:\path\to\your\dump"
```

Manual equivalent: build with `cargo rustc --release -p scarlett --bin scarlett --features diagnostics --locked -- -C link-arg=/EXPORT:D3D12SDKVersion,DATA -C link-arg=/EXPORT:D3D12SDKPath,DATA`, put the Agility SDK 1.614 DLLs in a `D3D12` folder next to `scarlett.exe`, then `scarlett.exe play "<dump>\game_scarlett_master.exe" --series-s`.

`--series-s` (the profile the measurements here were taken on) is the recommended default. Series X is the runtime's own default.

Every switch is a `SCARLETT_*` environment variable. With `scarlett play`, every `SCARLETT_` variable in the environment is cleared except the paths and input names on its kept list. Pass a switch as `--set NAME=VALUE`. The F1 menu's saved file wins over launcher arguments.

Switch names from before the 2026-11-29 engine rebase (the old "verified speed settings" and the old experimental list) are not read by the current engine and are no longer listed here. The lists below are taken from `engine/apps/scarlett/src/play.rs` and `engine/crates/scarlett-gpu/src/host/menu.rs`.

### Kept from the environment

| Variable | Effect |
|---|---|
| `SCARLETT_GAME_DIR` | the dump folder |
| `SCARLETT_HOME` | the folder for settings, logs, saves and caches. Default: `%LOCALAPPDATA%\scarlett`. The launcher sets `%LOCALAPPDATA%\ScarlettPort` |
| `SCARLETT_CACHE_DIR`, `SCARLETT_DATA_DIR` | the cache folder and the data folder (saves) |
| `SCARLETT_ADAPTER` | the graphics card to use: its number in the run log, or a piece of its name |
| `SCARLETT_STREAMLINE_DIR`, `SCARLETT_FIDELITYFX_DIR` | where NVIDIA's Streamline files and AMD's FidelityFX files are |
| `SCARLETT_MOUSE_SENS`, `SCARLETT_MOUSE_INVERT_Y`, `SCARLETT_WHEEL_SENS`, `SCARLETT_WHEEL_SCROLL_INVERT`, `SCARLETT_NATIVE_MOUSE` | mouse and wheel settings |
| `SCARLETT_VEHICLE_AUTO_CENTER`, `SCARLETT_PROMPTS`, `SCARLETT_MENU_PAD` | input and prompt settings |
| `SCARLETT_LOG`, `SCARLETT_CONFIG`, `SCARLETT_ALLOW_MODDED` | also kept |

### What `play` sets

| Group | Switches and values |
|---|---|
| Submission and copies | `SCARLETT_THIN=1`, `SCARLETT_JOIN_PARTS=8`, `SCARLETT_RELAY=2`, `SCARLETT_RELAY_COPY=1`, `SCARLETT_WIDE_BACK=1`, `SCARLETT_CARD_REHASH_RUNS=1`, `SCARLETT_JOIN_COPIES=1`, `SCARLETT_CARD_STEPS=2`, `SCARLETT_CARD_BUFFERS_MIN_KB=64`, `SCARLETT_INDIRECT_WINDOW=1`, `SCARLETT_INDIRECT_BATCH=2`, `SCARLETT_UPLOAD_AHEAD=1`, `SCARLETT_SHOW_AFTER=1`, `SCARLETT_MAP_THREADS=1`, `SCARLETT_TEXSPK_PASS_MS=8`, `SCARLETT_PASSES_HOT=1`, `SCARLETT_HELPER_PRIORITY=1`, `SCARLETT_WC_NO_BACK=1`, `SCARLETT_WC_NO_BACK_MIN_KB=1024`, `SCARLETT_SOFT_VIEWS=copies` |
| Textures | `SCARLETT_TEXTURE_POOL=1`, `SCARLETT_RIPE_BLOCKS=0`, `SCARLETT_TEXTURE_NO_WAIT=1`, `SCARLETT_TEXTURE_CATCHUP=1`, `SCARLETT_TEXTURE_STAGE_MS=24`, `SCARLETT_LEVELS_ON_DEMAND=0`, `SCARLETT_PRELUDE_UPLOADS=1`, `SCARLETT_SHOW_NEW_LATER=1`, `SCARLETT_POOL_SMALL=0`, `SCARLETT_TABLED_REREAD=1`, `SCARLETT_QUEUE_HOST_TEXTURES=0` |
| Descriptor heaps | `SCARLETT_HEAP_SYNC_FIRST=1`, `SCARLETT_SYNC_IN_PLACE=1`, `SCARLETT_SPANS_QUICK=1`, `SCARLETT_SYNC_FINE=1`, `SCARLETT_HEAP_SYNC_AT_SUBMIT=1` |
| Light without ray tracing | `SCARLETT_AMBIENT=0.8`, `SCARLETT_AMBIENT_AIR=1`, `SCARLETT_BVH_MISS=1`, `SCARLETT_NAN_SCRUB=1` |
| Shaders and pipelines | `SCARLETT_EARLY_DEPTH=1`, `SCARLETT_LEAVE_OUT=02384a60fda6f2d0,731a39171b568298` (the face relocation compute and the heat haze pass), `SCARLETT_PIPELINE_BOOK=1` (pipelines are written down for `scarlett warm`) |
| Memory | `SCARLETT_SLOT_EVICT=1`, `SCARLETT_SAMPLED_MARKS=1`, `SCARLETT_SAMPLED_EVICT=0`, `SCARLETT_ALLOCATOR_TRIM=1`, `SCARLETT_BUDGET_PACK=1` |

Left off on purpose: `SCARLETT_CARD_AWAKE` (slower when measured) and `SCARLETT_AMBIENT_SPECULAR` (wrong colours; F1 REFLECTION ESTIMATE turns it on).

### F1 menu

Press F1 in the game. The main rows:

| Row | What it changes |
|---|---|
| WHAT LIMITS FPS (F2) | a panel that says what holds the frame rate back |
| DLSS | off, DLAA, Quality, Balanced, Performance, Ultra Performance (needs an NVIDIA RTX card and NVIDIA's files) |
| FRAME GENERATION, FRAME GEN TYPE | off or 2x and more; Auto, DLSS, FSR 3 or FSR 4 (experimental) |
| FRAME RATE CAP | none, 120, 60 or 30 |
| FPS AT THE TOP, STATS PANEL (F3) | the fps line and the stats panel |
| FULLSCREEN (NO BORDER) | borderless full screen (Alt+Enter does the same) |
| CONTROLS, MOUSE CAPTURE, MOUSE AND KEYBOARD, KEY BINDINGS | input |
| GPU, CONSOLE, SERIES X PICTURE, SERIES S PICTURE | the card, the console profile and the render size |
| LIGHT ESTIMATE, GRAY SHADOW LIFT, REFLECTION ESTIMATE, FOG CAP, RAY TRACING | light without the title's ray tracing, and the ray tracing switch |
| PRELOAD SHADERS | makes every shader before the game starts (restarts the game) |

### Other switches the engine reads

| Variable | Effect |
|---|---|
| `SCARLETT_MNK=1` | mouse and keyboard mode (same as F1, MOUSE AND KEYBOARD; off by default; keys in `bindings.ini` in the data folder; `SCARLETT_MNK_BINDINGS` names another file) |
| `SCARLETT_MNK_PROMPTS=0` | keep the controller pictures in prompts in mouse and keyboard mode |
| `SCARLETT_PIPELINE_WAIT_MS=<ms>` | how long a frame may wait for pipelines still being made |
| `SCARLETT_SHADER_OPT=on` | opt-in shader clean-up passes (off by default; they can drop walls and roofs on some cards) |
| `SCARLETT_SHADER_LOOP_LIMIT=<n>` | cap on translated shader loop iterations (can smear hair; unset by default) |
| `SCARLETT_SKIP_BINK=1\|all` | skip the movies that play once (logos, intro); `all` also the looping ones, which then stay dark. Off by default |
| `SCARLETT_THREAD_TICKET=0` | the old thread numbering for shaders with console lanes in groups of several host waves |
| `SCARLETT_RAW_VIEW_CLAMP=1` | keep raw buffer views inside their buffer (off by default) |
| `SCARLETT_INDIRECT_MERGE=1` | join consecutive indirect calls on one window (needs `SCARLETT_INDIRECT_WINDOW=1`, which `play` sets) |
| `SCARLETT_SAMPLED_EVICT=1` | let go of textures no draw sampled lately. Off in `play` because foliage flickered with it |

### Shader build (launcher)

The launcher's **Prepare shaders** runs two steps from the `runtime` folder beside it. Together they take about 20 minutes, estimated.

1. `scarlett shaders "<dump>" --jobs N` translates every shader into the cache (`SCARLETT_CACHE_DIR=<cache>\scarlett`). `N` is set from the CPU count and free RAM.
2. `scarlett warm --jobs N` makes the pipelines earlier runs recorded, at low priority. It makes none on a first run. The rest are made in play and by the launcher's idle fill.

Resuming: progress is recorded in `<cache>\build-world.json`, and translated shaders are read back from the cache, so a restarted build skips what is done. The translation cache is keyed by the translator's source, so only a translator change makes every shader translate again. Play runs use the same `SCARLETT_CACHE_DIR`.

With **Skip slow shaders** (Settings, Options; on, 60 s by default) the Classic precompile is stopped when it prints nothing for that long, and its shaders compile on demand in game.

Classic engine: `xcl shaders shaders.rpf --precompile --pipelines --only cs` with `XCL_PIPELINE_THREADS` set from the CPU count and free RAM (1.5 GB per driver compile, at most 8). It gets to about 22,400 of 26,503 (83 to 85%) quickly; the rest are huge compute shaders the driver compiles in 6 to 190 s each, during which the count does not move. It resumes from its DXIL and driver caches.

## XCL

Our modified XCL tree (ivall/xcl): console OS layer, D3D12.X, RDNA2 to HLSL to DXIL recompiler. Run it through `play.ps1`, or through the launcher's Classic engine when `xcl.exe` is in its `runtime` folder. Our changes against upstream are in `patches/xcl-stack.patch`.

| Variable | Effect |
|---|---|
| `XCL_DXC_THREADS=N` | shader compile threads (`play.ps1` uses 4) |
| `XCL_PIPELINE_THREADS=N` | pipeline build threads (`setup.ps1` uses 3) |
| `XCL_NO_WATCHDOG=1` | disable the title's 30 s stall watchdog |
| `XCL_PRESS_FILE=<file>` | live input from a file |
| `XCL_PRESS_AT=20:A,23:DOWN` | scripted presses (second:button) |
| `XCL_LAZY_PSO=0` | compile every pipeline up front |
| `XCL_FLAT=1` | tiny flat stand-in for the big lighting shaders |
| `XCL_TWO_PASS_INDIRECT=1` | draw two-pass mesh calls (off by default; can reset the GPU) |

Offline path: the runtime journals every pipeline the title creates; `xcl pipelines <game>` builds them ahead of time, and `setup.ps1 -Game <dump>` precompiles the whole shader pack.

## Patches

`patches/` holds our changes to XCL as a plain diff. The ScarlettPort runtime is not a patch stack: `engine/` is its source of truth (fork point and merge policy in [`engine/UPSTREAM.md`](../engine/UPSTREAM.md)).

| Patch | Base |
|---|---|
| `xcl-stack.patch` | upstream XCL `main` |
