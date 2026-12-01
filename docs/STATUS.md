# Technical status

Measured 2026-11-30 on: Windows 10 22H2, RTX 3060 12 GB, Ryzen 5 5600X, 32 GB RAM. Series S profile (`--series-s`), launcher defaults.

## Summary

- The ScarlettPort runtime boots, gets through the menus, saves and legal screens and reaches the lit open world at **16 to 17 fps** standing still and **11 to 13 fps** walking on an RTX 3060 12 GB + Ryzen 5 5600X. The processor is the limit, not the graphics card.
- The **tile-grid overlay is fixed** (rectangle-list pipelines decode right). **Streaming freezes** remain.
- Shadowed areas were too dark in the RTX 3060 run. In a later test on an RX 7900 XTX, enabling ray tracing restored bounce light in the opening cell.
- The **intro cutscene is very slow** unless it is skipped.
- **Not yet verified playable.**

## What works
- Executable maps, all imports bind, the title's console DLLs load and run.
- Intro, first-boot setup and menus at 30 fps; audio plays. No Xbox Live: sign-in fails cleanly and the title carries on offline.
- World data streams in through DirectStorage; the open world loads.
- ScarlettPort runtime: the world is drawn with the title's own lighting. Autosave and reload of a checkpoint are reported working by the base (`engine/README.md`).
- XCL: world-start GPU crash fixed (the title survives 7+ minutes in the world), pipeline journal and offline build, launcher.
- With ray tracing enabled (`-RayTracing` or the launcher option; off by default), the opening cell has bounced light and local lamp shadows on an RX 7900 XTX. [Ray-tracing test notes](../engine/docs/fork-ray-tracing.md)

## What does not
- The back of the inmate shirt sometimes renders black before the lighting pass.
- 11 to 17 fps in the open world. 30 fps is not reached. About a third of frames are longer than 100 ms while walking. The intro cutscene is very slow unless skipped.
- Some HUD text is cut off in captures.
- Some cards lose the first room's walls and roof with certain switches.
- Memory use is high: the game can commit about 48 GB (RAM plus page file) during play.
- XCL: the final image is black; first-run shader compiles stall the world; two-pass mesh draws (`XCL_TWO_PASS_INDIRECT=1`) can reset the GPU.

## Notes on measurement
- The figures above were taken with the launcher's defaults (Stable preset, Series S profile) on the RTX 3060 12 GB + Ryzen 5 5600X: 16 to 17 fps standing, 11 to 13 walking. AMD FSR 3 frame generation showed 29 to 32 frames a second on screen standing. DLSS did not start on the test PC because the NVIDIA driver install lacked `nvngx.dll`, so the DLSS modes were not measured.
- Other numbers (shader coverage, per-feature timings) are in `engine/README.md`; they were measured by their authors on their own machines, not on the reference machine above.

## Shader coverage
- ScarlettPort runtime translator: all **26,084** programs translate. **26,013** pass DXIL validation on their own; the other **71** are oversized mesh shaders (outputs past the host's 32 KiB) that validate only when linked with their pixel shader (`engine/crates/scarlett-shader/src/emit/mesh_link.rs`). So "100% translated" is true; "100% validate on their own" is not.
- The launcher's Prepare shaders step runs `scarlett shaders` and then `scarlett warm`: about 20 minutes, estimated. On the old engine (before the 2026-11-29 rebase) translating 25,889 distinct shaders took about 171 s on the reference machine.
- The engine makes pipelines as a run needs them and keeps them in its library. `scarlett warm` rebuilds the recorded ones. History: on the old engine (before the 2026-11-29 rebase) 25,200 of 25,471 graphics pipelines were prebuilt ahead of play.
- XCL counts differently: its precompile walks the 26,503 records of the shader pack and goes through its own HLSL and DXC path, so its translated and compiled numbers are not the ScarlettPort ones above. Its last ~4,000 records (from about 83%) are large compute shaders whose driver compiles take 6 to 190 s each.

## Known gaps
- Ray tracing: structure builder and trace programs are partly translated and off by default.
- On 32-lane GPUs, wave64 compute groups larger than 64 threads and whole-wave sections.
