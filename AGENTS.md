# PinLite contributor guide

Read LICENSE before use. macos/ is the Apple Silicon app (Rust, Swift, Objective-C). Root src/ is the Windows/Linux Rust app. Check capabilities.json and BUILDING.md before changing interfaces.

- src/ui.rs owns shortcuts, the selection overlay, pins and text selection.
- src/capture.rs owns recording lifecycle and file creation. GIF starts immediately. MP4 must wait for explicit confirmation.
- src/media.rs writes synthetic test fixtures and real recordings through the same encoders.
- src/scroll.rs rejects ambiguous overlaps. src/text.rs keeps OCR local. Translation defaults to offline. Only explicit, previewed confirmation may send text to MyMemory. Never silently fall back to online translation.
- Use cargo fmt --check, cargo test --locked --release and the synthetic CLI test. Do not capture the user's desktop for CI.
- Keep credentials, user images, local paths, build artifacts and downloaded weights out of Git. Use only 64-bit release targets. Update both manuals and capabilities.json with user-facing changes.
