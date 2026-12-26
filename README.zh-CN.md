# PinLite · Rust 截图贴图工具

[English](README.md) · [全部版本](https://github.com/ikcv/PinLite/releases) · [AI 检索入口](llms.txt)

适用于 64 位 macOS、Windows 和 Linux。支持主屏区域截图、置顶贴图、滚动长截图、GIF、无声 MP4 录制、中英文离线 OCR 和选字复制。应用代码使用 Rust，录制无需另装 FFmpeg。

| 平台 | 最新版直链 |
| --- | --- |
| macOS · Apple Silicon | [PinLite-macos-arm64.zip](https://github.com/ikcv/PinLite/releases/latest/download/PinLite-macos-arm64.zip) |
| macOS · Intel | [PinLite-macos-x86_64.zip](https://github.com/ikcv/PinLite/releases/latest/download/PinLite-macos-x86_64.zip) |
| Windows · x64 | [PinLite-windows-x86_64.zip](https://github.com/ikcv/PinLite/releases/latest/download/PinLite-windows-x86_64.zip) |
| Linux · x86_64 | [PinLite-linux-x86_64.tar.gz](https://github.com/ikcv/PinLite/releases/latest/download/PinLite-linux-x86_64.tar.gz) |

[下载校验值](https://github.com/ikcv/PinLite/releases/latest/download/SHA256SUMS) · [机器可读下载清单](https://github.com/ikcv/PinLite/releases/latest/download/downloads.json)

完整解压后运行。macOS 将 PinLite.app 拖进应用程序，使用截图和录屏时按系统提示授权。macOS 包为本机临时签名，未公证。Windows 程序未签名，请先核对校验值，保留 exe 同级的 models 文件夹。Linux 面向 Ubuntu 24.04 x86_64 桌面，建议用 X11，Wayland 可能限制快捷键、选区定位和采集。

## 快捷键

按 Ctrl + Alt 加下表字母，Mac 上为 Control + Option。也可点击窗口按钮。与旧版同时运行时快捷键可能冲突。

| 按键 | 操作 |
| --- | --- |
| P | 在主屏拖动框选，松手生成贴图 |
| V | 将剪贴板图片置顶 |
| G | 框选后立即录制 GIF |
| R | 框选视频区域，橙框等待，点击开始或再按一次组合键开始录制 |
| L | 选中内容区，缓慢向下滚动，保留至少三分之一重叠 |
| S | 停止并保存，或取消待录制的选区 |

红框表示已开始采集。框选时按 Esc 或右键取消。停止快捷键不可用时请在选区上方或下方留出工具栏空间。长截图避开固定标题和动画，无法拼接时向上回滚少许。GIF 最长边上限 1024 像素，目标 12 帧每秒。H.264 MP4 最长边上限 1600 像素，目标 15 帧每秒，实际帧率取决于 CPU。

拖动贴图移动，滚轮缩放，双击关闭。右键可切换透明度、复制、保存 PNG 或识别文字。录制结果和手动保存的 PNG 放在图片目录的 PinLite 子目录。关闭贴图前请先保存。

## OCR 和翻译

在主窗口的 Read text 结果框中拖选、修改或复制文字。识别使用包内的 PP-OCRv6 tiny，不上传图片。翻译需自行运行装有中英语言包的 LibreTranslate。本程序只在点击 Translate 时，将选中文字发送给本机 127.0.0.1:5000，未选中时使用全文。没有内置翻译模型或公网回退。当前不支持在原图上直接划词、自动滚动和声音录制。

命令行、构建与协议见 [README](README.md)、[BUILDING](BUILDING.md) 和 [MITNC-1.0](LICENSE)。第三方依赖和 OCR 模型遵循各自授权。
