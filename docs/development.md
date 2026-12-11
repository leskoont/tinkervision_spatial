# Development and validation

## Source checks

```sh
python3 tools/build_vision_dashboard.py
python3 -m unittest discover -s src -p test_cursor_settings.py
python3 tools/check_publication.py
python3 tools/check_web_scripts.py
cargo test --locked --manifest-path jarvis-spatial/Cargo.toml
cargo test --locked --lib --manifest-path jarvis-spatial/edge-native/Cargo.toml
```

On Linux, `cargo check --locked --all-targets --manifest-path jarvis-spatial/edge-native/Cargo.toml` type-checks board binaries without proving native runtime linkage or execution. Native worker tests require compatible TFLite/TPU libraries and run on the board. The public JSON fixtures are analytically generated synthetic examples, not recordings or an accuracy benchmark.

The maintained UI source is `src/web/vision-shell.html` plus component HTML/CSS/JS files. `tools/build_vision_dashboard.py` assembles the self-contained `src/web/index.html`; rebuild it after editing components. No CDN, external font or frontend package installation is required.

Python source uses Black style. Rust source uses rustfmt. Keep dependency lockfiles committed. Do not add datasets, runtime binaries, private traces or experiment notebooks to Git.

## Hardware validation

Keep production and candidate assets separate. Disarm control before deploying and retain a verified rollback. Stop competing inference processes during model tests and restore the required service on exit. Do not flash firmware or alter board networking as part of a routine code update.

Report model invoke, full processing, transport and rendering separately. Separate mean/p95/max, counts from accuracy, synthetic fixtures from real hands, and numerical IDs from physical identity correctness. Include misses and false detections. A green build is not a tracking-quality claim.
