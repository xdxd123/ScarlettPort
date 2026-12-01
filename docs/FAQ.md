# FAQ

Short answers for players. Problems and fixes are in [TROUBLESHOOTING.md](TROUBLESHOOTING.md); the measured state is in [STATUS.md](STATUS.md) and the plan in [ROADMAP.md](ROADMAP.md).

## What should I expect today?

The title boots, gets through the menus, saves and legal screens, loads the open world and starts gameplay. On our test PC (RTX 3060 12 GB, Ryzen 5 5600X, 32 GB RAM, Windows 10, Series S profile, measured 2026-11-30) the open world runs at **16 to 17 fps standing still and 11 to 13 fps walking**. Nothing here promises the same on your hardware. It is **not yet verified playable**: nobody has played a session end to end.

## Why not 30 fps yet?

ScarlettPort is not an emulator. The title's x64 code runs natively, but every GPU program it ships is written for the console's RDNA2 GPU and is translated for your card, and the console's unified memory has to be kept in step with the PC's separate video memory. That work runs on the processor. On our test PC the processor is the limit, not the graphics card: a frame costs about 0.53 core-seconds of processor time. AMD FSR 3 frame generation shows 29 to 32 frames a second on screen standing still, but it only doubles the frames shown, and the game still responds at the real rate. The intro cutscene is very slow unless you skip it.

## What do I need?

- Windows 10 or 11, x64.
- A D3D12 GPU with Shader Model 6.6 and mesh shaders: NVIDIA RTX 20-series or newer, AMD RX 6000 or newer.
- 32 GB RAM recommended. RAM plus page file must reach at least 52 GB. Let Windows manage the page file.
- **Your own dump of your own legally purchased copy** of the title.

## Is this legal? Where do I get the game files?

You must dump your own copy. This repository and its releases contain **no game files, code, assets or keys**, never download game files, and do not link to or help obtain them. Requests for game files are closed. The only downloads are its own updates and the vendor files listed under "Does the launcher go online?" below (Microsoft D3D12, NVIDIA Streamline, AMD FidelityFX, and MFG Unlocker if you turn it on).

## Does it work on AMD? On Windows 10?

NVIDIA (RTX 3060) is the card we test on. AMD RX 6000 and newer meet the requirements and the runtime includes community AMD work, but we have no measured AMD result yet, so a [hardware report](https://github.com/ZigZagBoi1/ScarlettPort/issues/new/choose) helps a lot. Windows 10 is supported: it needs Microsoft's D3D12 Agility SDK runtime (1.614) in a `D3D12` folder beside the runtime executable. The release ZIP already includes it; if you build yourself, `scripts\setup-scarlett.ps1` fetches it.

## Can I use a controller?

- **Xbox controllers** work best: the runtime reads pads through XInput.
- **PlayStation controllers** (DualSense, DualSense Edge, DualShock 4) are read directly over USB or Bluetooth and act as the first pad while no Xbox pad is connected. Rumble, the light bar, the touch pad and motion are not used; for those, map the pad with Steam Input or a similar XInput mapper.
- **Keyboard and mouse:** Press F1 in game and turn on MOUSE AND KEYBOARD, then restart the game. The launcher turns it on for you when no controller is connected (Settings, Keyboard hints: auto or always). Keys and mouse sensitivity are in `bindings.ini` in the ScarlettPort data folder. You can also change keys in F1 under KEY BINDINGS. Prompts show keyboard keys. Set `SCARLETT_MNK_PROMPTS=0` to keep the controller pictures. F2 is the WHAT LIMITS FPS panel.

## Why does my antivirus flag it?

See [Antivirus warnings](TROUBLESHOOTING.md#antivirus-warnings). Short version: the release is not code-signed and the runtime does things a game normally does not, so heuristics react. Check the SHA-256 checksum against the release notes.

## Will the first start be slow?

Yes. Shaders have to be translated and pipelines built once. Press **Prepare shaders** in the launcher before **Play** (with the default World engine, about 20 minutes, estimated). Even then the first run can stall while the rest compile. To make all of them before the game starts, press F1 in game and pick PRELOAD SHADERS.

## The game says my save is broken. Did I lose it?

Probably not, and don't delete anything. See [the save prompt](TROUBLESHOOTING.md#the-save-is-broken-prompt).

## Does the launcher go online?

Only for these things:

- An update check against GitHub Releases, if Updates is on.
- An update download, only when you click it.
- "Get from AMD" for the FSR 3 frame generation files, only when you click it.
- Discord status, over the local pipe to the Discord app on your PC only.

The runtime that the launcher starts can also download vendor files:

- NVIDIA's Streamline from github.com/NVIDIA-RTX/Streamline, after you pick DLSS in the F1 menu.
- MFG Unlocker from github.com/dashdogy/MFG-Unlocker, a third-party mod, after you turn it on in the F1 menu.
- Microsoft's D3D12 Agility SDK from nuget.org, on Windows 10 when it is missing. Under the launcher this one is fetched without a question.

Details are in the [README, section "Troubleshooting and FAQ"](../README.md).
