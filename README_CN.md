<p align="right"><a href="README.md">English</a>　·　<a href="README_CN.md">简体中文</a></p>

<img width="100%" src="docs/media/hero.png" alt="Pick — Windows file preview · A/B">

<h2 align="center">选中文件，按空格。再按一次，回到文件夹。</h2>

<p align="center">直接在 Windows 资源管理器中比对设计稿、翻阅 PDF、检查 3D 模型。无需安装 rustyfiles 或 QuickLook。</p>

<p align="center">
<a href="https://github.com/SEMIN385/Pick/releases/download/v3.1.0/Pick-v3.1.0-windows-x64.zip"><img height="36" src="https://img.shields.io/badge/下载便携版-Windows_x64-145abb?style=for-the-badge" alt="下载 Windows 便携版"></a>
</p>

<p align="center"><a href="https://github.com/SEMIN385/Pick/releases/tag/v3.1.0">v3.1.0</a>　·　14.88 MiB　·　<a href="https://github.com/SEMIN385/Pick/releases/download/v3.1.0/SHA256SUMS.txt">SHA-256</a>　·　<a href="LICENSE">MIT</a>　·　<a href="https://github.com/SEMIN385/Pick/actions/workflows/ci.yml">Windows CI</a></p>

## 第一次使用

1. 在装有 WebView2 的 Windows 11 x64 上，将 ZIP 完整解压到可写目录。
2. 运行 **Pick.exe**。看到托盘里的 P 图标后，在资源管理器单选一个本地文件。
3. 按 <kbd>空格</kbd> 预览。点击预览区后，可用方向键切图或翻页。

## 从选片到交稿

| Fast2D | A/B | HTML |
|---|---|---|
| ![2D](docs/media/demo-fast2d.gif) | ![A/B](docs/media/demo-ab-compare.gif) | ![HTML](docs/media/demo-3d-html.gif) |
| 按 **G** 打开网格，按 **Enter** 查看选中项。 | 按 **C** 锁定 A，切到 B，拖动分隔线看差异。 | 切换桌面与手机画幅，按 **V** 看源码。 |

_主图与动图为功能示意，实际计时见下表。_

## v3.1.0 资源占用

内存单位为 MiB，数值依次为中位数和采样峰值。点击场景查看原始数据。

| 场景 | 时长 | 采样数 | 工作集 | 私有提交 | 整机平均 CPU |
|---|---:|---:|---:|---:|---:|
| [托盘待机](https://github.com/SEMIN385/Pick/blob/main/docs/usage-idle.csv) | 30.0 s | 262 | 1.19 / 1.25 | 10.51 / 10.51 | 0.00% |
| [连续预览](https://github.com/SEMIN385/Pick/blob/main/docs/usage-active.csv) | 15.0 s | 121 | 111.06 / 246.50 | 111.66 / 317.99 | 2.99% |

待机只测正在运行的托盘守护进程，采样期间 CPU 计时器没有增加。连续预览合计隔离守护进程和无窗口查看器，循环处理下表 8 个文件，包含 2604 万像素 PNG。CPU 按 32 个逻辑处理器折算。工作集包含共享页，私有提交量包含可能未驻留的内存，两列不能相加。

## v3.1.0 实测 · 260 次请求

Windows 11 专业版 · Intel Core i9-13900KF · 本地 Release 构建。计时从写入管道到收到渲染结果摘要，包含进程通信和哈希计算。无窗口模式使用 peek-viewer，未测 Fast2D 上屏、键盘响应或 GPU 绘制。

| 场景 | 文件大小 | n | 中位数 | P95 | 最大值 |
|:---|---:|---:|---:|---:|---:|
| 首次 JPEG | 2,765 B | 20 | 47.81 ms | 50.98 ms | 802.61 ms |
| photo.jpg | 2,765 B | 30 | 1.44 ms | 1.66 ms | 2.52 ms |
| rgb.psd | 2,864 B | 30 | 0.95 ms | 1.10 ms | 1.32 ms |
| vector.pdf | 567 B | 30 | 1.66 ms | 3.04 ms | 3.21 ms |
| photo.webp | 1,126 B | 30 | 1.33 ms | 1.62 ms | 2.12 ms |
| sample.nef | 2,803 B | 30 | 1.27 ms | 1.52 ms | 1.53 ms |
| sky.hdr | 1,328 B | 30 | 1.03 ms | 1.14 ms | 1.17 ms |
| light.exr | 111,679 B | 30 | 1.25 ms | 1.49 ms | 1.50 ms |
| PNG · 6200 × 4200 | 352,971 B | 30 | 269.57 ms | 273.70 ms | 279.46 ms |

首次 JPEG 每次启动独立守护进程，在管道连接后发出首个请求。第一轮为 802.61 ms，已计入统计。其余各行在同一实例预热一轮后依次轮换 8 个文件，共 30 轮。小型合成样本无法代表大型分层工程。

[原始数据](https://github.com/SEMIN385/Pick/blob/main/docs/benchmark-3.1.0.csv) · [复测方法](https://github.com/SEMIN385/Pick/blob/main/docs/benchmark.md) · [测试文件](https://github.com/SEMIN385/Pick/tree/v3.1.0/tests/data)

<details>
<summary><b>托盘设置与 rustyfiles 集成</b></summary>

右键托盘图标可切换中英文和 Mist / Graphite 主题，也可以立即回收视口或退出。

rustyfiles 选择 QuickLook 模式，路径指向 QuickLook.exe，关闭 DirectLook。若管道已被其他服务占用，请手动退出冲突程序。虚拟目录可能无法识别。

设置中选择可信本地 EXE，自定义名称、排序或恢复探测，保存后立即生效。自启和缩略图默认关闭，移动目录前先关闭这两项。升级请保留 cache 和 send_to.json。

</details>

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
