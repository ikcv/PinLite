# PinLite

[简体中文](README.zh-CN.md) · [Releases](https://github.com/ikcv/PinLite/releases) · [Agent index](llms.txt) · [Capabilities](capabilities.json)

Capture a region, pin it above other windows, stitch a scrolling page, or record a silent clip. PinLite is a native desktop app for Apple Silicon, Windows x64 and Linux x86_64. The Mac app uses AppKit, ScreenCaptureKit, VisionKit and Apple Translation with a Rust core. Windows and Linux use a separate Rust interface and native binaries. It includes offline Chinese and English OCR. No WebView, system FFmpeg or account required.

## Downloads

| Platform | Latest build |
| --- | --- |
| macOS · Apple Silicon | [PinLite-macos-arm64.zip](https://github.com/ikcv/PinLite/releases/latest/download/PinLite-macos-arm64.zip) |
| Windows · x64 | [PinLite-windows-x86_64.zip](https://github.com/ikcv/PinLite/releases/latest/download/PinLite-windows-x86_64.zip) |
| Linux · x86_64 | [PinLite-linux-x86_64.tar.gz](https://github.com/ikcv/PinLite/releases/latest/download/PinLite-linux-x86_64.tar.gz) |

[SHA-256 checksums](https://github.com/ikcv/PinLite/releases/latest/download/SHA256SUMS) · [Release metadata](https://github.com/ikcv/PinLite/releases/latest/download/downloads.json)

### First launch on Mac

Move PinLite.app into Applications. This build is not notarized. If macOS cannot verify the developer, verify the release source and SHA-256 first and follow [Apple’s instructions](https://support.apple.com/guide/mac-help/mh40616/mac). Only for this trusted app, if quarantine still prevents launch, the optional command below removes that attribute recursively.

```sh
xattr -dr com.apple.quarantine "/Applications/PinLite.app"
```

Stop if macOS reports malware or the checksum differs.

Extract the whole archive before launching. On macOS 15+ (Apple Silicon) move `PinLite.app` into Applications and allow screen recording when needed. macOS builds are ad hoc signed and not notarized. Windows builds are unsigned. Check the release checksum before opening. On Windows keep `models` next to `PinLite.exe`. On Linux launch `./pinlite` in the extracted directory. Target environment is Ubuntu 24.04 x86_64 with X11, OpenGL, XKB, D-Bus and PipeWire. A Wayland compositor may restrict capture, global shortcuts or positioning. Use X11 for best compatibility.

## Capture controls

Use the Mac menu bar or the Windows/Linux tray menu or **Ctrl + Alt** (Control + Option on Mac) and the letter below. If a key is unavailable, close any other app using it or use the menu. Windows and Linux target the primary display. Mac supports a region on any one display.

| Key | Action |
| --- | --- |
| P | Drag a rectangle to create a floating image pin |
| V | Pin an image from the clipboard |
| G | Release the selection to start GIF recording immediately |
| R | Select a video region, then press R with the same modifiers again or click Start recording |
| L | Select scrolling content, scroll down slowly and keep at least a third in common |
| S | Stop and finalize, or cancel a pending selection |

Escape cancels selection. The following recording limits apply to Windows and Linux. Leave room for the Stop bar above or below the region if the S shortcut is unavailable. Orange marks a pending video. Red marks active capture. GIF targets 12 fps and 1024 px on the longest edge. MP4 targets 15 fps, H.264 and 1600 px. Actual rates depend on the CPU. Both formats are silent. For long screenshots exclude fixed headers and moving content. If matching fails, scroll back slightly. The stitcher stops near 200 MB of raw pixels.

On Mac, use the menu bar icon. MP4 targets 30 fps, GIF targets 12 fps with a 1280 px cap. Choose the destination in the save dialog. Use Command + T on a pin to select text on the image or in the editor and translate via Apple. Local language pairs are used on macOS 26+ when available. Other cases use Apple's translation panel.

Drag a pin to move it. Scroll over it to zoom, double-click to dismiss, or right-click to copy, save, toggle opacity or read text. Windows and Linux show a frozen preview with pixel measurements during selection. Use Ctrl+wheel for opacity (15–100%), Ctrl+C to copy, Ctrl+T for OCR and Ctrl+S to save PNG. GIF and MP4 prompt for a destination on stop. Cancelling keeps the recording in **Pictures/PinLite** (home directory fallback). Close the text panel to return to the tray and choose Exit from the tray to quit. Linux uses StatusNotifierItem with a panel fallback, XDG Desktop Portal for file dialogs and a Chinese font such as Noto Sans CJK for Chinese labels. Closing a pin discards unsaved content.

One desktop instance per user. Wheel over the OCR image to zoom, right-click to fit on Mac. On Windows and Linux middle-drag pans. Right-click the OCR image to copy text or reset zoom. Right-click the transcript to copy the selection or the full text if nothing is selected. The native Windows pin menu starts with Copy Image. Leave 100 logical pixels beside the scrolling region for a stitched preview. Use the red Stop button, tray or Ctrl+Alt+S. Repeating the active shortcut also stops capture on Windows and Linux. If the region fills the display, controls outside it may be unavailable.

## Text and privacy

On Windows and Linux, Ctrl+0 resets size and Ctrl+W closes the pin. The context menu follows the seven macOS actions, including direct image translation. Ctrl+T opens a split reader with a selectable image on the left and editable text on the right. Select OCR regions on the image or individual characters in the editor. Click Translate to open the local result directly. Recognition runs PaddleOCR PP-OCRv6 tiny locally. Select a range in the editable text box to copy or translate it. With no selection the whole text is used. OCR models ship in the binaries' archives. They are not fetched by the app. Very large images can take time and memory.

Windows and Linux bundle both English and Simplified Chinese directions for offline use. Keep models/ and translation/ next to the executable. Click a line or drag for partial text on the image and press Ctrl+C. Character positions are estimated from font advances. Use the editable transcript for exact selection. Mozilla translation files retain MPL-2.0. See translation/LICENSE and translation/models.json.

No automatic scrolling or audio recording.

## Command line

```sh
pinlite --version
pinlite --capabilities
pinlite --ocr input.png result.txt
pinlite --self-test new-empty-directory
```

The above CLI examples target Windows/Linux. The Mac binary `PinLite.app/Contents/MacOS/pinlite` has --version, --capabilities, --self-test and --gif-test INPUT.mp4 NEW.gif. On Windows use `PinLite.exe` and specify a new output file for OCR or capabilities when running without a console. The CLI processes files and synthetic frames only. It never starts desktop capture. See [build and test](BUILDING.md).

## License

PinLite's original code and docs use [MIT + NO CLAUDE (MITNC-1.0)](LICENSE), a source-available license with exclusions. Read the [upstream terms](https://github.com/the-shop/mitnc/tree/main/versions/MITNC-1.0) before reuse. Third-party crates and model weights retain their own licenses. See THIRD-PARTY.txt in the Windows and Linux archives.
