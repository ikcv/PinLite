# Build and verify

Use current stable Rust, Cargo and a native 64-bit toolchain. macOS needs Xcode command line tools. Windows uses MSVC. Ubuntu development packages are listed in [.github/workflows/build.yml](.github/workflows/build.yml). Python 3 is only needed for release preparation and the optional model helper.

```sh
cargo fmt --check
cargo test --release --locked
cargo build --release --locked
python3 scripts/models.py target/release/models
target/release/pinlite --self-test target/new-fixture-directory
target/release/pinlite --ocr your-image.png
```

Choose a fresh output directory for each self-test. Model sources are [PaddlePaddle detection](https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_det_onnx) and [recognition](https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_rec_onnx). Revisions and SHA-256 values are pinned in scripts/models.py. Set PINLITE_MODELS to override the model directory. Build without Python if you already have both det and rec directories.

The GitHub matrix builds native binaries, runs Rust tests and writes synthetic GIF and MP4 data. It does not start the desktop app or grant screen access. Use a macOS packaging host for the ad hoc signature. scripts/notices.py reads cargo metadata JSON, a directory of supplemental third-party license texts, and the destination notice file. scripts/package.py takes the target label, binary, verified models directory, notice file and output directory. Never ship an archive until the binary architecture, model hashes and notice file have been checked.

Manual acceptance on each desktop requires a consenting user. Test primary-display positioning at native and scaled resolutions, permissions denied and granted, shortcut collisions, pin lifetime, GIF release-to-record, MP4 wait/start/stop, and scrolling overlap recovery. Do not assume a headless build validates these interactions.
