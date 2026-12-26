# PinLite · Rust 截图贴图工具

[English](README.md) · [全部版本](https://github.com/ikcv/PinLite/releases) · [AI 检索入口](llms.txt)

适用于 64 位 macOS、Windows 和 Linux。支持主屏区域截图、置顶贴图、滚动长截图、GIF、无声 MP4 录制、中英文离线 OCR 和选字复制。Apple Silicon 版使用 Rust 核心和 Apple 原生组件。Windows 与 Linux 使用独立的 Rust 桌面程序。三个平台录制均不需要另装 FFmpeg。

| 平台 | 最新版直链 |
| --- | --- |
| macOS · Apple Silicon | [PinLite-macos-arm64.zip](https://github.com/ikcv/PinLite/releases/latest/download/PinLite-macos-arm64.zip) |
| Windows · x64 | [PinLite-windows-x86_64.zip](https://github.com/ikcv/PinLite/releases/latest/download/PinLite-windows-x86_64.zip) |
| Linux · x86_64 | [PinLite-linux-x86_64.tar.gz](https://github.com/ikcv/PinLite/releases/latest/download/PinLite-linux-x86_64.tar.gz) |

[下载校验值](https://github.com/ikcv/PinLite/releases/latest/download/SHA256SUMS) · [机器可读下载清单](https://github.com/ikcv/PinLite/releases/latest/download/downloads.json)

### Mac 首次打开

解压后将 PinLite.app 拖入「应用程序」。当前版本未公证。如果 macOS 无法验证开发者，请先核对下载来源与上方 SHA-256，再按 [Apple 官方说明](https://support.apple.com/zh-cn/guide/mac-help/mh40616/mac) 在「系统设置 → 隐私与安全性」中允许打开。仅当你确认信任此版本且隔离标记仍阻止打开时，可在终端移除该应用的隔离标记。

```sh
xattr -dr com.apple.quarantine "/Applications/PinLite.app"
```

如果系统明确报告恶意软件或校验值不匹配，请停止安装。

完整解压后运行。macOS 15 及以上的 Apple Silicon 设备将 PinLite.app 拖进应用程序，使用截图和录屏时按系统提示授权。macOS 包为本机临时签名，未公证。Windows 程序未签名，请先核对校验值，保留 exe 同级的 models 文件夹。Linux 面向 Ubuntu 24.04 x86_64 桌面，建议用 X11，Wayland 可能限制快捷键、选区定位和采集。

## 快捷键

按 Ctrl + Alt 加下表字母，Mac 上为 Control + Option。Mac 使用菜单栏图钉，Windows 和 Linux 默认常驻系统托盘，点击图钉菜单操作。关闭文字面板仍在后台运行，从托盘选择退出。Linux 需要 StatusNotifierItem 支持，没有托盘服务时显示操作面板。建议安装 Noto Sans CJK 字体和 XDG Desktop Portal 文件选择器。与旧版同时运行时快捷键可能冲突。

| 按键 | 操作 |
| --- | --- |
| P | 拖动框选（Windows 和 Linux 限主屏），松手生成贴图 |
| V | 将剪贴板图片置顶 |
| G | 框选后立即录制 GIF |
| R | 框选视频区域，橙框等待，点击开始或再按一次组合键开始录制 |
| L | 选中内容区，缓慢向下滚动，保留至少三分之一重叠 |
| S | 停止并保存，或取消待录制的选区 |

红框表示已开始采集。框选时按 Esc 或右键取消。停止快捷键不可用时请在选区上方或下方留出工具栏空间。长截图避开固定标题和动画，无法拼接时向上回滚少许。Mac 由系统保存面板选择位置，GIF 最长边上限 1280 像素，视频目标 30 帧每秒。以下参数针对 Windows 和 Linux。GIF 最长边上限 1024 像素，目标 12 帧每秒。H.264 MP4 最长边上限 1600 像素，目标 15 帧每秒，实际帧率取决于 CPU。

拖动贴图移动，滚轮缩放，双击关闭。右键可切换透明度、复制、保存 PNG 或识别文字。Windows 和 Linux 框选时显示主屏冻结画面与选区像素尺寸。右键「切换半透明」在 55% 与 100% 之间切换。按 Ctrl 滚动可细调 15%–100%。Ctrl+0 恢复原始大小，Ctrl+W 关闭贴图。Ctrl+C 复制、Ctrl+S 另存 PNG、Ctrl+T 识别文字。GIF 和 MP4 录完弹出另存为，取消时原文件保留在图片目录的 PinLite 子目录。关闭贴图前请先保存。

同一用户只运行一个桌面实例。OCR 左图滚轮以鼠标位置缩放，Mac 右键恢复适配。Windows 和 Linux 支持中键拖动，左图右键可选「复制」或「恢复适应窗口」。右栏右键也能复制，优先选中文字，未选时复制全文。Windows 贴图的系统右键菜单首项为「复制图片」。长截图优先在右侧或左侧显示拼接预览。Windows 和 Linux 请在一侧留出至少 100 个逻辑像素；选区占满屏幕时不覆盖采集内容。录制时可点红色停止按钮、托盘「停止并完成」或按 Ctrl+Alt+S，也可以再按一次对应的 Ctrl+Alt+R、G 或 L。无空位时请用托盘或快捷键。

## OCR 和翻译

**macOS** 在贴图上按 Command + T，直接在图片或右侧文本中选择文字，再复制或翻译。VisionKit 识别，Apple 翻译面板提供语言选择。macOS 26 及以上优先使用已安装的中英语言包。无需另装 OCR 和翻译服务。

**Windows / Linux** 完整解压，保留可执行文件旁的 models 和 translation 文件夹。内置中英双向翻译，首次启动即可断网使用。贴图按 Ctrl+T，左图单击选行，拖动选择部分文字，Ctrl+C 或点「复制」。行内边界根据字体宽度估算，必要时在右栏精确选字。点「翻译」直接显示本机译文，可复制译文。未选择时使用全文。右键「翻译图片文字…」会自动识别并翻译。

Mozilla 翻译模型与词表按 MPL-2.0 分发，详见 translation/LICENSE 和 translation/models.json。

三个平台均不支持自动滚动或声音录制。

命令行、构建与协议见 [README](README.md)、[BUILDING](BUILDING.md) 和 [MITNC-1.0](LICENSE)。第三方依赖和 OCR 模型遵循各自授权。
