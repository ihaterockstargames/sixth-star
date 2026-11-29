<p align="center">
  <img src="docs/brand/hero.jpg" alt="Sixth Star — a Windows compatibility layer for Xbox Series X|S titles" width="100%">
</p>

<p align="center">
  <img alt="status: experimental" src="https://img.shields.io/badge/status-experimental-e8590c?style=flat-square">
  <img alt="platform: Windows 10/11" src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0ea5e9?style=flat-square">
  <a href="https://rustup.rs"><img alt="Rust 1.98.1" src="https://img.shields.io/badge/rust-1.98.1-dea584?style=flat-square&amp;logo=rust&amp;logoColor=white"></a>
  <img alt="graphics: D3D12 + DXR" src="https://img.shields.io/badge/graphics-D3D12%20%2B%20DXR-7c3aed?style=flat-square">
  <a href="LICENSE"><img alt="license: GPL-3.0-or-later" src="https://img.shields.io/badge/license-GPL--3.0--or--later-555?style=flat-square"></a>
  <a href="docs/asset-policy.md"><img alt="game files: none" src="https://img.shields.io/badge/game%20files-none-16a34a?style=flat-square"></a>
</p>

<p align="center">
  <b>Run Xbox Series X|S titles on Windows — from your own dump, on your own PC.</b><br>
  <sub>No game files. No downloads. No decryption.</sub>
</p>

---

Sixth Star is a Windows compatibility layer for Xbox Series X|S titles built with the Microsoft GDK. The title's own x86-64 code runs natively on the PC. Sixth Star supplies everything around it:

- the console's system libraries, as high-level replacements;
- the console GPU's shaders, translated to DXIL;
- the console's Direct3D 12 variant, mapped onto desktop Direct3D 12, with DXR for ray tracing.

> [!IMPORTANT]
> **No game is included, and none ever will be.** This repository contains only code and documentation written for it. To run anything you need your own dump of a title you own, made from your own console. Sixth Star never downloads, unlocks or decrypts anything.

> [!WARNING]
> **Experimental.** Expect crashes, missing effects and low frame rates. The design is described in [docs/architecture.md](docs/architecture.md) and [docs/adr/0001-gen2-architecture.md](docs/adr/0001-gen2-architecture.md).

## How it fits together

```mermaid
flowchart TD
    DUMP["Your dump<br/>(outside this repo)"] --> LOADER["Sixth Star loader"]
    LOADER --> CODE["Title x86-64 code"]
    CODE --> HLE["Console API layer"]
    CODE --> GPU["D3D12 layer"]
    CODE --> SHADER["Shader translator<br/>Xbox → DXIL"]
    HLE --> HOST["Windows APIs"]
    GPU --> D3D12["Desktop D3D12 / DXR"]
    SHADER --> D3D12
```

The title is loaded as a normal Windows PE image. Every import is resolved in this order: Sixth Star's own implementation, an allowed host DLL, a DLL shipped beside the title, or a named stub. Shaders are translated when the title creates a pipeline, from the bytes it passes; the cache makes later runs faster. The full design is in [docs/architecture.md](docs/architecture.md).

## Status

| Area | State | What that means |
|---|---|---|
| Loader and PE mapping | ✅ Implemented | Maps the title, binds imports, handles static TLS, and reports faults as `module+rva`. |
| Console APIs | 🟡 Broad, incomplete | Kernel, files, `xgameruntime`; online services answer as an offline console. Title-specific gaps remain. |
| Shader translation | 🟡 Experimental | Xbox shader containers → DXIL, descriptor tracing, content-addressed cache. Unsupported instructions are listed by the translator. |
| D3D12.X → desktop D3D12 | 🟡 Experimental | Command lists, memory and pipelines; some title-specific behaviour is still missing. |
| DXR | 🟡 Prototype | `apps/dxr-proto` explores ray tracing; not yet a complete title path. |
| Stability and performance | 🔴 Expect issues | Crashes, missing effects and low frame rates are expected. |

### Current results: GTA VI (the test title)

At a glance (the experimental runtime, [`exp/vnv-runtime`](https://github.com/ihaterockstargames/sixth-star/tree/exp/vnv-runtime); self-reported, measured by the maintainer on the machine below, from the maintainer's own dump of GTA VI for Xbox Series X|S; nothing of the game is in this repository):

| Milestone | State | Evidence |
|---|---|---|
| Executable runs | ✅ | the title's own x86-64 code runs natively, its imports bound by the loader |
| First frame | ✅ | rendered through the D3D12 layer and the shader translator |
| Main menu | ✅ | the title's menus, navigated with a pad |
| In the world | ✅ | the world loads and is drawn: lit scenes, faces and textures right in the opening part |
| Player in control | ✅ | the player moves the character in the world (low frame rate, drops while the camera turns) |
| Performance | 🟡 **19.6 FPS** | median of gameplay frames, 50.9 ms/frame, 3,787 draws/frame (`ab.bat`, 5-minute run) |
| Stability | 🟡 | two 5-minute sessions without a crash; crash causes found since: memory exhausted by pipelines made during play (fixed in the launcher) and the title's own 30 s watchdog during long stalls (a fix in testing) |
| Tests | ✅ | `cargo test --workspace`: more than 1,000 tests passing (loader, console APIs, D3D12 layer, shader translator, formats) |

Two runtimes, measured on the same machine on 2026-11-29 with `ab.bat` (rendered frames only, no frame generation, no upscaler from NVIDIA or AMD; gameplay = frame lines with 200 or more draws, from 120 s into the run, median):

| | Experimental runtime ([`exp/vnv-runtime`](https://github.com/ihaterockstargames/sixth-star/tree/exp/vnv-runtime)) | Main runtime (`main`) |
|---|---|---|
| Stage | **In the world**, the player in control; not comfortable to play yet (below 20 FPS, drops) | In the world; not playable |
| Gameplay frame rate | **19.6 FPS** (50.9 ms/frame), 3,787 draws/frame; 16.9 FPS (59.0 ms) earlier that day | 1.8 FPS (541.5 ms/frame), 4,157 draws/frame |
| Picture | lit scenes, faces and textures right in the opening part; frame drops when the camera moves | washed-out or dark, banded lighting |
| Stability | two 5-minute sessions ended by the script, no crash; an earlier run crashed after 93 s while loading (system commit nearly exhausted; fixed in `exp/vnv-runtime` by holding pipeline compiles back when commit runs short) | a 4-minute session, no crash |
| What limits it | the CPU: preparing the console's command lists 36.5 ms/frame (17.7 ms of it copies), copying GPU writes back 15.3 ms; the GPU waits only 0.7 ms. Worst frame 157.5 ms (5.05 s on the first start, while pipelines are made) | CPU preparation, GPU and copy-back one after the other; texture memory past the 8 GB card's budget |

| | |
|---|---|
| Test machine | NVIDIA GeForce RTX 3070 8 GB (driver 610.88, Resizable BAR on), AMD Ryzen 7 5800X, 32 GB RAM, Windows 11 Pro 26100, 1920x1080 output, Series S profile |
| The experimental runtime | the VIctory-NVIDIA / foxhound runtime (GPL-3.0; credits in its `docs/credits-runtime.md`) with every title-specific part taken out and Sixth Star's own work on top: write-watched big allocations, copy sources read from host copies, targeted fence waits, a complete shader-cache key, a package layout (`run --package`) and the commit guard. Title-specific shader lists, where needed, stay in the user's local settings |
| Earlier results | main runtime: 4.59 FPS on 2026-11-26 and ~0.7 FPS on 2026-11-27 (see STATUS.md) |

What was found on this machine, and what is left before 30 FPS: [docs/findings-rtx3070.md](docs/findings-rtx3070.md).

#### Running the experimental runtime

```powershell
git clone -b exp/vnv-runtime https://github.com/ihaterockstargames/sixth-star sixth-star-exp
cd sixth-star-exp
cargo build --release -p victory
```

That gives `target\release\sixth-star.exe`. The easiest way to start it is the launcher window on that branch:

```powershell
cargo build --release --manifest-path tools\launcher\Cargo.toml
copy tools\launcher\target\release\sixth-star-launcher.exe target\release\
target\release\sixth-star-launcher.exe
```

Choose the title's executable (and its package folder, if the DLLs and data are elsewhere), Series S or X, a frame rate cap, DLSS upscaling or frame generation (frame generation shows more frames than are rendered: the title still reacts at the rendered rate), and the runtime's settings; it suggests them from your graphics card, memory and threads. "Prepare shaders" builds shaders and pipelines ahead (once per translator and driver; long the first time), "Play" starts the title. DLSS and FSR need NVIDIA's Streamline files and AMD's FidelityFX DLLs: the launcher's Download buttons fetch them from NVIDIA's and AMD's own GitHub releases, only when you press them, and keep them only when they carry the vendor's signature. Nothing of theirs is in this repository.

With `main`'s launcher, set `RUNTIME_EXE` to it in your `run.config.bat`, or measure it the way the figures above were measured: `ab.bat -Configs victorynv` from a `main` checkout, with `VICTORYNV_EXE` naming the new build (`scripts\ab.ps1` lists every setting it uses: Series S, no frame cap). Directly: `sixth-star.exe run --package <package folder> --console series-s --execute <title executable>`.

What the public code does not hold: lists of one title's shader programs (passes the title's ray tracing leaves without the structures it never builds, baked passes, wave-wide programs). They are read from settings (`VICTORY_LEAVE_OUT`, `VICTORY_DEFRAG_SHADERS`, `VICTORY_BAKE_*_SHADERS`, `VICTORY_WAVE_WIDE_DIGESTS` and others, empty by default), and the measured runs set them from the maintainer's local settings. Without them the runtime runs every pass the title sends.

Every figure above was measured on this one machine. Nothing here was measured by anyone else. Full report, settings and history: [STATUS.md](STATUS.md).

This is a research project, not a finished emulator. Test reports are useful even when they are negative: include the GPU, driver, Windows version and the relevant log lines.

## What you need

| | |
|---|---|
| Windows 10 or 11, x64 | |
| A Direct3D 12 GPU with a current driver | developed on an NVIDIA RTX 3070 |
| [Git](https://git-scm.com/download/win) | to get the code |
| [Rust](https://rustup.rs) | rustup installs the pinned version (1.98.1) by itself |
| [Visual Studio 2022 Build Tools](https://visualstudio.microsoft.com/vs/community/) | workload "Desktop development with C++", including a Windows 10/11 SDK (its `dxil.dll` is used by the shader tests) |
| Your own dump of a GDK title | the package folder, with `MicrosoftGame.config` and the executable |

## Quick start

1. **Get the code.**

   ```powershell
   git clone https://github.com/ihaterockstargames/sixth-star.git
   cd sixth-star
   ```

2. **Create the settings file.** Double-click `run.bat` in the `sixth-star` folder. The first time, it creates `run.config.bat` and stops.

3. **Point it at your dump.** Open `run.config.bat` and fill in two lines:

   ```bat
   set "GAME_DIR=D:\Dumps\MyTitle"
   set "TITLE_EXE=MyTitle.exe"
   ```

   `GAME_DIR` is the folder of your dump: the one with `MicrosoftGame.config`. It must be **outside** the `sixth-star` folder (the launcher refuses otherwise, so your files can never be committed by accident). `TITLE_EXE` is the executable, relative to `GAME_DIR`; it may also be in a subfolder, such as `bin\MyTitle.exe`.

4. **Check the setup without starting anything.**

   ```powershell
   .\run.bat doctor
   ```

5. **Start the title.**

   ```powershell
   .\run.bat
   ```

   The first start builds Sixth Star, which takes a few minutes. Later starts rebuild only what changed. Every run writes a log to `logs\`, and the console window stays open at the end so you can read what happened.

> [!NOTE]
> **Texture tables (BCPack).** Many titles store textures with BCPack compression. Decoding it needs the format's constant tables, which are not our work and so are **not** in this repository. If you have `bcpack-tables.bin`, put it in `crates\victory-formats\src\` (git ignores it there) or next to `target\release\sixth-star.exe`, or set `BCPACK_TABLES` in `run.config.bat` to its path. It is read when the title starts, so no rebuild is needed. Without the tables everything else still works, and the log says when a texture needed them.

## Commands

| Command | What it does |
|---|---|
| `run.bat` | build what changed, then run the title |
| `run.bat nobuild` | run the last build without building |
| `run.bat check` | build, then load and link the title without starting it |
| `run.bat doctor` | check the settings and the tools only |
| `run.bat rebar` | report whether Resizable BAR is active, with the BIOS steps if it is off |
| `run.bat pipelines` | pre-build every pipeline once from `SHADER_ARCHIVE` (saves stutter later) |
| `run.bat selftest` | test the launcher on synthetic files; no title needed |
| `run.bat tests` | the full test suite (`SIXTH_REQUIRE_GPU=1`: GPU tests must run) |
| `run.bat membench`, `vkbench`, `dxr-proto`, `vkrt` | GPU benchmarks; CSV results go to the log folder |
| `ab.bat` | A/B of your own runs: one run per configuration (default: `baseline`, `resid`, `best`, `hot1024`, `cardbuf1`), each stopped after 5 minutes, and one report (`logs\ab_<time>\ab-report.md`) with the frame time, CPU preparing, GPU and copy-back times, VRAM, cores, incomplete frames and errors of each. Your `run.config.bat` is not changed. `ab.bat -Stability` is one 33-minute run for the session length (the report says whether it ran without a crash). Options: see `scripts\ab.ps1` |
| `autotest.bat` | The autonomous test runner, which needs no game. Each cycle builds, runs the workspace's tests and synthetic benchmarks, then runs a stand-in title written for this project (`tests\fixtures\test-title`) through `sixth-star.exe` in several configurations. Every run is watched (a hang is killed, a crash is noticed and run again), and every saved frame is checked pixel by pixel against the known picture. The cycle is then compared with the previous one. Reports and the state that lets an interrupted cycle resume are kept in `autotest\` next to the repository. `autotest.bat -Cycles 0 -PauseMinutes 30` runs until stopped. Options: see `scripts\autotest.ps1` |
| `run.bat help` | this list |

`run.bat` exits with the title's own exit code, or 1 when a check or the build fails. `NOPAUSE=1` stops it from waiting for a key at the end.

## Project layout

| Path | Role |
|---|---|
| `apps/victory` | command-line front end: `run`, `census`, `inspect`, `translate`, `prebuild` |
| `apps/membench`, `apps/vkbench`, `apps/dxr-proto`, `apps/vkrt` | GPU benchmarks and ray-tracing prototypes |
| `crates/victory-loader` | maps, binds and starts the title image |
| `crates/victory-hle` | console API implementations and host pass-through policy |
| `crates/victory-gpu` | D3D12.X objects, command lists and GPU memory → host D3D12 |
| `crates/victory-shader` | Xbox shader containers → host shaders |
| `crates/victory-formats` | texture layouts, detiling and audio codecs; BCPack planned |
| `crates/victory-pipeline` | converter trait and content-addressed cache |
| `crates/victory-game` | title-specific formats, build identities and hooks |
| `docs` | architecture, ADRs and the asset policy |
| `xtask` | asset-policy check and git hooks |
| `tests/fixtures/hle-probe` | a stand-in "title" (our own code) for loader tests |

Everything except `victory-game` is platform-level and can be tested with any Xbox Series title. The `victory-*` names are internal crate names inherited from the upstream VIctory fork; the product is Sixth Star.

## Settings

[run.config.example.bat](run.config.example.bat) explains each setting. Paths may be absolute or relative: `GAME_DIR`, `CACHE_DIR`, `DATA_DIR` and `LOG_DIR` are relative to the settings file; `TITLE_EXE`, `WORK_DIR`, `MANIFEST` and `SHADER_ARCHIVE` are relative to `GAME_DIR`.

<details>
<summary><b>All settings</b></summary>

| Setting | Default | Meaning |
|---|---|---|
| `GAME_DIR` | (required) | the package root: the console's `G:` drive, where the manifest is |
| `TITLE_EXE` | (required) | the executable |
| `WORK_DIR` | `GAME_DIR` | the title's working directory |
| `MANIFEST` | `GAME_DIR\MicrosoftGame.config` | another manifest |
| `CONSOLE` | `series-x` | `series-s` renders at 720p with FSR and needs `FFX_DIR` |
| `OUTPUT_MODE` | empty | window and swap chain size (`WxH`); empty follows the title's image |
| `RENDER_SCALE` | `1.0` | 0.1 to 2.0: the title renders at `OUTPUT_MODE` (or 1920x1080) times this, and the image is scaled to the window |
| `DISPLAY_MODE` | empty | display size reported to the title outright; wins over `OUTPUT_MODE` x `RENDER_SCALE` |
| `BCPACK_TABLES` | empty | path to `bcpack-tables.bin`; empty uses the copy in `crates\victory-formats\src` or next to `sixth-star.exe` |
| `PRESET` | `safe` | `fast` gives lower latency but can be less stable |
| `SKIP_PIPELINES` / `SKIP_LIST` | none | shader hashes to skip, for a driver that never finishes compiling one |
| `DRED` | `0` | `1`: more detail when the GPU device is removed |
| `LOG_DIR` | `logs` | where logs go |
| `CACHE_DIR` | `%LOCALAPPDATA%\victory\cache` | translated shaders and other caches; grows with play, so put it on a drive with room |
| `DATA_DIR` | `%LOCALAPPDATA%\victory\data` | the title's own data (saves, temporary files); when you change it, move the old folder too |

</details>

To keep the settings somewhere else, set `SIXTH_CONFIG` to that file.

### Resolution scaling

The title is told a display size and picks its render size from it; the runner then scales the image to the window. With nothing set, it is told 1920x1080 and the window follows its image, as before.

| Goal | `OUTPUT_MODE` | `RENDER_SCALE` | The title is told |
|---|---|---|---|
| 1080p native | `1920x1080` | `1.0` | 1920x1080 |
| 720p shown at 1080p | `1920x1080` | `0.6667` | 1280x720 |
| 1080p shown at 1440p | `2560x1440` | `0.75` | 1920x1080 |
| 1080p shown at 4K | `3840x2160` | `0.5` | 1920x1080 |

`run.bat doctor` prints the computed display, output and scale. At start the runner logs `resolution:` and, whenever it changes, `present: source=WxH output=WxH copy|draw|scale`. A title in a borderless fullscreen window keeps its window size; the output is scaled into it.

### How the files are found

The runner keeps four things apart:

- the **executable**;
- the **package root** (`GAME_DIR`, mounted as `G:`, with the manifest);
- the **DLL search path**: the executable's folder first, then the package root;
- the **working directory**.

At startup it prints all four, so a wrong path shows up immediately. The same can be done by hand:

```powershell
target\release\sixth-star.exe run --package D:\Dumps\MyTitle D:\Dumps\MyTitle\bin\MyTitle.exe
```

That loads and links the title but does not start it; add `--execute` to start it. `sixth-star.exe run --help` lists the other options.

## Testing

The test suite runs on synthetic fixtures; no title is needed.

```powershell
.\run.bat doctor
.\run.bat selftest
.\run.bat tests
```

`SIXTH_REQUIRE_GPU=1` makes the GPU tests mandatory instead of skipping them when no suitable adapter is present.

## Troubleshooting

| Symptom | Fix |
|---|---|
| `GAME_DIR is inside the Sixth Star folder` | Move your dump elsewhere. |
| `no cargo on PATH` | Install Rust with rustup, then open a new window. |
| The build fails at linking | Install the C++ build tools and a Windows SDK (see above). |
| Memory grows without end while a shader compiles | Put that shader's hash in `SKIP_PIPELINES`. |
| The GPU device is removed | Run again with `DRED=1` and keep the log. |
| `[gpu upload heap] not measured` in `membench` | The GPU upload-heap benchmark is optional and needs Resizable BAR. Check `run.bat rebar`; if it is off, enable Above 4G Decoding and Re-Size BAR Support in the BIOS and disable CSM. |
| BCPack textures fail or the log says the tables are missing | Put `bcpack-tables.bin` in `crates\victory-formats\src`, next to `sixth-star.exe`, or set `BCPACK_TABLES` to its path. |

Every run writes a log to `logs\`. Read the first error, not the last line: later failures are often consequences of the first one.

## Contributing

Issues and pull requests are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) before you start.

> [!CAUTION]
> Never attach or commit game files, dumps, extracted assets or anything else you did not write. The [asset policy](docs/asset-policy.md) explains the rule. `cargo xtask policy` checks it, and after `cargo xtask install-hooks` git runs that check on every commit.

## Credits and licence

Sixth Star is a fork of [VIctory](https://github.com/Marvisak/VIctory) by Marvisak, through the forks of [fxceless](https://github.com/fxceless) and KLBF Lab. It keeps their copyright notices and, like them, is licensed under the [GPL-3.0](LICENSE). Ideas from other open-source projects (shadPS4, GPURT, vkd3d-proton, D3D12 Memory Allocator and others) are credited where they are used.

Sixth Star is not affiliated with or endorsed by Microsoft or any game publisher. Product names are used only to say what this works with; they belong to their owners.

---

<p align="center"><sub>Built for people who want to understand the machine they own.</sub></p>
