# Build and verify

Use current stable Rust, Cargo and a native 64-bit toolchain. The Apple Silicon project in macos/ requires Xcode 26+ and macOS 15+. Run `MACOSX_DEPLOYMENT_TARGET=15.0 cargo build --release --locked --manifest-path macos/Cargo.toml`. The executable is macos/target/release/pinlite. It uses Apple frameworks, not external weights. Windows uses MSVC. Ubuntu development packages are listed in [.github/workflows/build.yml](.github/workflows/build.yml). Python 3 is only needed for release preparation and the optional model helper.

Windows and Linux

```sh
cargo fmt --check
cargo test --release --locked
cargo build --release --locked
python3 scripts/models.py target/release/models
target/release/pinlite --self-test target/new-fixture-directory
target/release/pinlite --ocr your-image.png
```

Choose a fresh output directory for each self-test. Model sources are [PaddlePaddle detection](https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_det_onnx) and [recognition](https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_rec_onnx). Revisions and SHA-256 values are pinned in scripts/models.py. Set PINLITE_MODELS to override the model directory. Build without Python if you already have both det and rec directories.

GitHub builds three native binaries and runs Rust tests. The two non-Apple jobs also generate synthetic GIF and MP4 data without screen access. It does not start the desktop app or grant screen access. Use a macOS packaging host for the ad hoc signature. scripts/notices.py reads cargo metadata JSON, a directory of supplemental third-party license texts, and the destination notice file. scripts/package.py takes the target label, binary, verified models directory, notice file and output directory. Never ship an archive until the binary architecture, model hashes and notice file have been checked.

Manual acceptance on each desktop requires a consenting user. Test primary-display positioning at native and scaled resolutions, permissions denied and granted, shortcut collisions, pin lifetime, GIF release-to-record, MP4 wait/start/stop, and scrolling overlap recovery. Do not assume a headless build validates these interactions.

Before packaging use Python 3.14+ to run `python3 scripts/translation_models.py path/to/translation-models` beside the OCR models directory. Only this build helper fetches translation files. For development use `PINLITE_TRANSLATION_DIR=path/to/translation-models cargo test --release --locked bundled -- --ignored`. Release binaries resolve translation/ next to the executable.

Release packaging requires 7zz to create high-compression ZIP (Deflate) and TAR.GZ files. Regenerate the checked-in icon assets with swift scripts/icons.swift on macOS. Windows embeds the ICO via winresource.
