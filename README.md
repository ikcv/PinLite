# PinLite

[简体中文](README.zh-CN.md) · [Releases](https://github.com/ikcv/PinLite/releases) · [Agent index](llms.txt) · [Capabilities](capabilities.json)

Capture a region, pin it above other windows, stitch a scrolling page, or record a silent clip. PinLite is a native Rust desktop app for 64-bit macOS, Windows and Linux. It includes offline Chinese and English OCR. No WebView, system FFmpeg or account required.

## Downloads

| Platform | Latest build |
| --- | --- |
| macOS · Apple Silicon | [PinLite-macos-arm64.zip](https://github.com/ikcv/PinLite/releases/latest/download/PinLite-macos-arm64.zip) |
| macOS · Intel | [PinLite-macos-x86_64.zip](https://github.com/ikcv/PinLite/releases/latest/download/PinLite-macos-x86_64.zip) |
| Windows · x64 | [PinLite-windows-x86_64.zip](https://github.com/ikcv/PinLite/releases/latest/download/PinLite-windows-x86_64.zip) |
| Linux · x86_64 | [PinLite-linux-x86_64.tar.gz](https://github.com/ikcv/PinLite/releases/latest/download/PinLite-linux-x86_64.tar.gz) |

[SHA-256 checksums](https://github.com/ikcv/PinLite/releases/latest/download/SHA256SUMS) · [Release metadata](https://github.com/ikcv/PinLite/releases/latest/download/downloads.json)

Extract the whole archive before launching. On macOS move `PinLite.app` into Applications and allow screen recording when needed. macOS builds are ad hoc signed and not notarized. Windows builds are unsigned. Check the release checksum before opening. On Windows keep `models` next to `PinLite.exe`. On Linux launch `./pinlite` in the extracted directory. Target environment is Ubuntu 24.04 x86_64 with X11, OpenGL, XKB, D-Bus and PipeWire. A Wayland compositor may restrict capture, global shortcuts or positioning. Use X11 for best compatibility.

## Capture controls

Use the window buttons or **Ctrl + Alt** (Control + Option on Mac) and the letter below. If a key is unavailable, close any other app using it or use the buttons. The selection overlay targets the primary display.

| Key | Action |
| --- | --- |
| P | Drag a rectangle to create a floating image pin |
| V | Pin an image from the clipboard |
| G | Release the selection to start GIF recording immediately |
| R | Select a video region, then press R with the same modifiers again or click Start recording |
| L | Select scrolling content, scroll down slowly and keep at least a third in common |
| S | Stop and finalize, or cancel a pending selection |

Escape or right-click cancels selection. Leave room for the Stop bar above or below the region if the S shortcut is unavailable. Orange marks a pending video. Red marks active capture. GIF targets 12 fps and 1024 px on the longest edge. MP4 targets 15 fps, H.264 and 1600 px. Actual rates depend on the CPU. Both formats are silent. For long screenshots exclude fixed headers and moving content. If matching fails, scroll back slightly. The stitcher stops near 200 MB of raw pixels.

Drag a pin to move it. Scroll over it to zoom, double-click to dismiss, or right-click to copy, save, toggle opacity or read text. Save PNG and finished recordings go in **Pictures/PinLite**, falling back to the home folder if Pictures is unavailable. Closing a pin discards unsaved content.

## Text and privacy

Read text runs PaddleOCR PP-OCRv6 tiny locally. Select a range in the editable text box to copy or translate it. With no selection the whole text is used. OCR models ship in the binaries' archives. They are not fetched by the app. Very large images can take time and memory.

Translation is opt-in and requires a separate [LibreTranslate](https://github.com/LibreTranslate/LibreTranslate) service with English and Chinese installed at `http://127.0.0.1:5000/translate`. Only a click on Translate sends the selected text or the whole text to that local endpoint. No public fallback. This version has no audio recording, direct selection on the image, automatic scrolling or built-in translation engine.

## Command line

```sh
pinlite --version
pinlite --capabilities
pinlite --ocr input.png result.txt
pinlite --self-test new-empty-directory
```

On macOS the executable is `PinLite.app/Contents/MacOS/pinlite`. On Windows use `PinLite.exe` and specify a new output file for OCR or capabilities when running without a console. The CLI processes files and synthetic frames only. It never starts desktop capture. See [build and test](BUILDING.md).

## License

PinLite's original code and docs use [MIT + NO CLAUDE (MITNC-1.0)](LICENSE), a source-available license with exclusions. Read the [upstream terms](https://github.com/the-shop/mitnc/tree/main/versions/MITNC-1.0) before reuse. Third-party crates and model weights retain their own licenses. See THIRD-PARTY.txt inside each archive.
