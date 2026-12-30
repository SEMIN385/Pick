[![English](https://img.shields.io/badge/English-111111)](README.md) | [![简体中文](https://img.shields.io/badge/简体中文-145abb)](README_CN.md) [![MIT](https://img.shields.io/badge/license-MIT-333)](LICENSE) ![Windows](https://img.shields.io/badge/Windows-x64-145abb) ![Release](https://img.shields.io/badge/release-v3.1.0-333)

<img src="docs/media/Pick.png" width="76" alt="Pick">

# Pick
Select a file. Press **Space**. Review pixels, pages and models without leaving your folder.

![Pick](docs/media/hero.png)

*Illustrations with synthetic artwork. The GIFs demonstrate the controls and do not measure latency.*

## Start in Explorer

On Windows 11 x64 with WebView2, extract the full portable ZIP into a writable local folder. Run **Pick.exe**. Select one local file in Explorer and press Space. Click the preview for keyboard controls. Right-click the tray icon for Mist / Graphite, English / 简体中文, settings, immediate release or exit.

In rustyfiles select QuickLook mode, point the executable at QuickLook.exe and disable DirectLook. Only one server can own the QuickLook pipe. Exit a conflicting server yourself. Virtual folders may not resolve.

In Settings choose a trusted local EXE, edit its label and reorder the list. Save to apply. Startup and thumbnails default off. Disable both before moving the app. Keep cache and send_to.json when upgrading.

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

| Fast2D | A/B | HTML |
|---|---|---|
| ![2D](docs/media/demo-fast2d.gif) | ![A/B](docs/media/demo-ab-compare.gif) | ![HTML](docs/media/demo-3d-html.gif) |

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

### Historical measurements · v3.0.1, not measured on this build

| Scenario | Result |
|---|---|
| Daemon idle | 0.29 MiB / 0% CPU |
| Fast2D cold | 29.5 ms |
| Prefetched neighbor | 2.3 ms |
| PDF | 4.8 ms |
| GLB warm | 18.8 ms |
| WebView2 | 0 processes after 30 s |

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
