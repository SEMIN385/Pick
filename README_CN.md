[![English](https://img.shields.io/badge/English-111111)](README.md) | [![简体中文](https://img.shields.io/badge/简体中文-145abb)](README_CN.md) [![MIT](https://img.shields.io/badge/license-MIT-333)](LICENSE) ![Windows](https://img.shields.io/badge/Windows-x64-145abb) ![Release](https://img.shields.io/badge/release-v3.1.0-333)

<img src="docs/media/Pick.png" width="76" alt="Pick">

# Pick
选中文件，按下 **空格**。留在当前目录，检查像素、翻页或旋转模型。

![Pick](docs/media/hero.png)

*主图和动图均为合成示意，非实机录屏，演示节奏不代表加载速度。*

## 开始使用

Windows 11 x64 需 WebView2。把整个便携包解压至可写本地目录，启动 **Pick.exe**。在资源管理器单选文件，按空格。点击预览后可用视口快捷键。右键托盘可切换 Mist / Graphite、中英文，打开设置、立即回收或退出。

rustyfiles 选择 QuickLook 模式，路径指向 QuickLook.exe，关闭 DirectLook。若管道已被其他服务占用，请手动退出冲突程序。虚拟目录可能无法识别。

设置中选择可信本地 EXE，自定义名称、排序或恢复探测，保存后立即生效。自启和缩略图默认关闭，移动目录前先关闭这两项。升级请保留 cache 和 send_to.json。

## 审稿快捷键

| 按键 | 操作 |
|---|---|
| Space | 切换预览，视频播放或暂停 |
| Esc | 解除 A 锁定或关闭 |
| ← → | 相邻文件或 PDF / AI 翻页 |
| C | 锁定 A，方向键换 B，拖动卷帘 |
| B | 切换浅深棋盘和黑白底 |
| I | 按住取色，点击复制 HEX |
| Ctrl+C | 复制当前解码 PNG |
| G · ↑↓←→ · Enter | 网格、选择、确认 |
| V | 网页画面与源码 |
| M · , · . | 静音、退一帧、进一帧 |
| Wheel · Ctrl+Wheel | 缩放或滚动长图，强制缩放 |
| Drag · Double-click | 平移、适应与原大切换或重置 EV |
| 3D | 拖动旋转，右键平移，滚轮缩放 |

| Fast2D | A/B | HTML |
|---|---|---|
| ![2D](docs/media/demo-fast2d.gif) | ![A/B](docs/media/demo-ab-compare.gif) | ![HTML](docs/media/demo-3d-html.gif) |

## 格式矩阵

| 类型 | 格式 |
|---|---|
| 2D | JPEG, PNG, BMP, GIF, TIFF, WebP, ICO, SVG, AVIF, PSD, PSB |
| RAW · 嵌入预览 | CR3, ARW, NEF, DNG, RAF, ORF |
| PDFium | PDF, AI (PDF) |
| WebView2 | MP4, MOV, WebM, HTML, HTM |
| 3D / CAD | GLB, glTF, OBJ/MTL, FBX, STL, PLY, STEP/STP, IGES/IGS |
| HDR | EXR, HDR |
| 缩略图或提示卡 | BLEND, C4D, VectorCraft |
| 文本、字体、压缩包目录 | MD, JSON, TOML, YAML/YML, TXT, LOG, RS, TS, CSS, OTF, TTF, WOFF2, ZIP, 7Z |

部分格式依赖系统解码器或缩略图提供程序。仅使用可信文件，参阅[安全说明](SECURITY.md)。

## 三级引擎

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

### 历史实测 · v3.0.1，本版未复测

| 场景 | 结果 |
|---|---|
| 守护进程待机 | 0.29 MiB / 0% CPU |
| Fast2D 冷开 | 29.5 ms |
| 邻居预读 | 2.3 ms |
| PDF | 4.8 ms |
| GLB 温热切换 | 18.8 ms |
| WebView2 | 30 秒后进程归零 |

## 从源码构建

Windows x64 · PowerShell 7.4+ · MSVC + Windows SDK · Rust stable · Node 24 · pnpm 11.25.0

~~~powershell
./scripts/fetch-runtime.ps1
pnpm --dir apps/peek-viewer run build
./scripts/check.ps1
./scripts/build-release.ps1
./scripts/package.ps1 -Tag v3.1.0
~~~

## SmartScreen

未签名下载可能触发警告。核实来源并与发行页 SHA256SUMS.txt 的完整摘要比对，不一致请停止。

~~~powershell
Get-FileHash ./Pick-v3.1.0-windows-x64.zip -Algorithm SHA256
~~~

[MIT](LICENSE) · [Third-party notices](THIRD_PARTY_LICENSES.md) · [Contributing](CONTRIBUTING.md)
