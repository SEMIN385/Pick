<p align="right"><a href="README.md">English</a>　·　<a href="README_CN.md">简体中文</a></p>

<img width="100%" src="docs/media/hero.png" alt="Pick — Windows file preview · A/B">

<h2 align="center">Select a file. Press Space to preview. Press again to close.</h2>

<p align="center">Compare designs, turn PDF pages and inspect 3D models from Windows Explorer. No rustyfiles or QuickLook required.</p>

<p align="center">
<a href="https://github.com/SEMIN385/Pick/releases/download/v3.1.0/Pick-v3.1.0-windows-x64.zip"><img height="36" src="https://img.shields.io/badge/Download_ZIP-Windows_x64-145abb?style=for-the-badge" alt="Download for Windows x64"></a>
</p>

<p align="center"><a href="https://github.com/SEMIN385/Pick/releases/tag/v3.1.0">v3.1.0</a>　·　14.88 MiB　·　<a href="https://github.com/SEMIN385/Pick/releases/download/v3.1.0/SHA256SUMS.txt">SHA-256</a>　·　<a href="LICENSE">MIT</a>　·　<a href="https://github.com/SEMIN385/Pick/actions/workflows/ci.yml">Windows CI</a></p>

## First preview

1. On Windows 11 x64 with WebView2, extract the entire ZIP to a writable local folder.
2. Run **Pick.exe**. When the P icon appears in the tray, select one local file in Explorer.
3. Press <kbd>Space</kbd>. Click the preview to use the arrow keys for nearby files or pages.

## From first look to final review

| Fast2D | A/B | HTML |
|---|---|---|
| ![2D](docs/media/demo-fast2d.gif) | ![A/B](docs/media/demo-ab-compare.gif) | ![HTML](docs/media/demo-3d-html.gif) |
| Press **G** for the grid, then **Enter** to inspect a file. | Press **C** to pin A. Switch to B and drag the divider. | Switch between desktop and phone sizes. Press **V** for source. |

_The banner and animations are illustrations. Measured timings follow._

## v3.1.0 resource usage

Memory in MiB, shown as median / sampled peak. Select a workload for its raw samples.

| Workload | Time | Samples | Working set | Private bytes | Mean CPU |
|---|---:|---:|---:|---:|---:|
| [Tray idle](https://github.com/SEMIN385/Pick/blob/main/docs/usage-idle.csv) | 30.0 s | 262 | 1.19 / 1.25 | 10.51 / 10.51 | 0.00% |
| [Continuous preview](https://github.com/SEMIN385/Pick/blob/main/docs/usage-active.csv) | 15.0 s | 121 | 111.06 / 246.50 | 111.66 / 317.99 | 2.99% |

Idle covers the live tray daemon alone. Its CPU counter did not advance during sampling. Continuous preview sums the isolated daemon and headless viewer cycling through the eight files below, including the 26 MP PNG. CPU is normalized across 32 logical processors. Working sets include shared pages and private bytes can include nonresident memory. Do not add the two columns.

## v3.1.0 benchmark · 260 requests

Windows 11 Pro · Intel Core i9-13900KF · local Release build. Timed from pipe write to receipt of the rendered payload digest, including IPC and hashing. This headless peek-viewer test excludes Fast2D display, keyboard input and GPU presentation.

| Request | Input | n | Median | P95 | Max |
|:---|---:|---:|---:|---:|---:|
| First JPEG | 2,765 B | 20 | 47.81 ms | 50.98 ms | 802.61 ms |
| photo.jpg | 2,765 B | 30 | 1.44 ms | 1.66 ms | 2.52 ms |
| rgb.psd | 2,864 B | 30 | 0.95 ms | 1.10 ms | 1.32 ms |
| vector.pdf | 567 B | 30 | 1.66 ms | 3.04 ms | 3.21 ms |
| photo.webp | 1,126 B | 30 | 1.33 ms | 1.62 ms | 2.12 ms |
| sample.nef | 2,803 B | 30 | 1.27 ms | 1.52 ms | 1.53 ms |
| sky.hdr | 1,328 B | 30 | 1.03 ms | 1.14 ms | 1.17 ms |
| light.exr | 111,679 B | 30 | 1.25 ms | 1.49 ms | 1.50 ms |
| PNG · 6200 × 4200 | 352,971 B | 30 | 269.57 ms | 273.70 ms | 279.46 ms |

Each first JPEG used a fresh daemon with the pipe already connected. The first trial took 802.61 ms and is included. Remaining rows use one instance, one warm-up pass and 30 passes rotating through eight fixtures. Small synthetic samples do not predict performance on large layered projects.

[Raw CSV](https://github.com/SEMIN385/Pick/blob/main/docs/benchmark-3.1.0.csv) · [Method](https://github.com/SEMIN385/Pick/blob/main/docs/benchmark.md) · [Fixtures](https://github.com/SEMIN385/Pick/tree/v3.1.0/tests/data)

<details>
<summary><b>Tray settings and rustyfiles integration</b></summary>

Right-click the tray icon to switch languages or themes, release viewers or exit.

In rustyfiles select QuickLook mode, point the executable at QuickLook.exe and disable DirectLook. Only one server can own the QuickLook pipe. Exit a conflicting server yourself. Virtual folders may not resolve.

In Settings choose a trusted local EXE, edit its label and reorder the list. Save to apply. Startup and thumbnails default off. Disable both before moving the app. Keep cache and send_to.json when upgrading.

</details>

## Review controls

| Keys | Action |
|---|---|
| Space | Toggle preview / play or pause video |
| Esc | Unlock A or close |
| ← → | Neighbor or PDF / AI page |
| C | Lock A, switch B with arrows, drag divider |
| B | Cycle checkerboards, black and white |
| I | Hold to sample, click to copy HEX |
| Ctrl+C | Copy decoded PNG |
| G · ↑↓←→ · Enter | Grid, move, confirm |
| V | HTML preview / source |
| M · , · . | Mute, previous frame, next frame |
| Wheel · Ctrl+Wheel | Zoom or scroll tall images, force zoom |
| Drag · Double-click | Pan, switch fit / actual or reset EV |
| 3D | Drag to orbit, right-drag to pan, wheel to zoom |

## Formats

| Mode | Formats |
|---|---|
| 2D | JPEG, PNG, BMP, GIF, TIFF, WebP, ICO, SVG, AVIF, PSD, PSB |
| RAW · embedded preview | CR3, ARW, NEF, DNG, RAF, ORF |
| PDFium | PDF, AI (PDF) |
| WebView2 | MP4, MOV, WebM, HTML, HTM |
| 3D / CAD | GLB, glTF, OBJ/MTL, FBX, STL, PLY, STEP/STP, IGES/IGS |
| HDR | EXR, HDR |
| Thumbnail / fallback | BLEND, C4D, VectorCraft |
| Text / fonts / archive listing | MD, JSON, TOML, YAML/YML, TXT, LOG, RS, TS, CSS, OTF, TTF, WOFF2, ZIP, 7Z |

Codec and shell support varies. Only preview trusted files. See [security](SECURITY.md).

## Three engines

~~~mermaid
flowchart LR
 D[peek-daemon] --> F[peek-fast2d]
 D --> V[peek-viewer]
 F -->|900 s| X[Exit]
 V --> H[Hidden / paused]
 H -->|8 s| W[Scene released]
 W -->|30 s total| X
 W -->|Resume| V
~~~

## Build

Windows x64 · PowerShell 7.4+ · MSVC + Windows SDK · Rust stable · Node 24 · pnpm 11.25.0

~~~powershell
./scripts/fetch-runtime.ps1
pnpm --dir apps/peek-viewer run build
./scripts/check.ps1
./scripts/build-release.ps1
./scripts/package.ps1 -Tag v3.1.0
~~~

## SmartScreen

Unsigned downloads may trigger warnings. Verify the publisher and compare the entire digest with SHA256SUMS.txt from the release. Stop on mismatch.

~~~powershell
Get-FileHash ./Pick-v3.1.0-windows-x64.zip -Algorithm SHA256
~~~

[MIT](LICENSE) · [Third-party notices](THIRD_PARTY_LICENSES.md) · [Contributing](CONTRIBUTING.md)
