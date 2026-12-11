# Board installation

Target: ASUS Tinker Edge T, aarch64 Mendel Linux, working Edge TPU runtime and a USB camera that supports MJPEG at 640Г—480 / 30 fps. The camera may expose several V4L nodes; select the capture node with `v4l2-ctl --list-devices`.

This guide does not flash storage or modify the bootloader, kernel, firmware or network configuration. Provision the board separately and verify SSH access first.

## External prerequisites

- Python 3 with PyGObject and GStreamer 1.0, V4L2 GStreamer support and `v4l2-ctl`.
- Rust toolchain compatible with the lockfiles, C++ compiler and aarch64 development tools.
- Compatible TensorFlow Lite C library/header ABI and Edge TPU runtime.
- libjpeg-turbo with the TurboJPEG C API; select its shared library explicitly.
- Compatible palm and landmark models. These assets are **not included**; see [model and native assets](model-assets.md).

Use packages compatible with the existing Mendel installation. Do not replace system libraries or upgrade firmware to satisfy an unverified model.

## Runtime directories

The current runtime expects this per-user layout. `~` means the service account's home:

```text
~/tinker-ai/src/                         camera service and web page
~/tinker-ai/state/                       writable local controller settings
~/jarvis-spatial/edge-native/            Rust worker and transport
~/jarvis-spatial/models/                 externally supplied model assets
~/jarvis-spatial/toolchains/tflite-c/     compatible libtensorflowlite_c.so
```

Copy `src/` into `~/tinker-ai/` and `jarvis-spatial/edge-native/` into `~/jarvis-spatial/`. Create `~/tinker-ai/state` with ownership matching the service user.

## Build on the board

```sh
cd ~/jarvis-spatial/edge-native
export RUSTFLAGS="-C target-cpu=cortex-a53 -L native=$HOME/jarvis-spatial/toolchains/tflite-c -C link-arg=-Wl,-rpath,$HOME/jarvis-spatial/toolchains/tflite-c"
cargo build --release --locked --bin hand_worker --bin hand_stream
sh native/build.sh
```

The NEON library is loaded from `~/jarvis-spatial/edge-native/native/libtinker_preprocess.so`. Keep `-ffp-contract=off`; do not enable fast-math. The worker falls back to the Rust affine implementation if the library is unavailable.

## Services

Generate units locally; rendering does not install or start them:

```sh
python3 tools/render_services.py --user "$(id -un)" --home "$HOME" --output build/systemd
```

Review both generated units, create their runtime directories, then install them using your normal system administration process. The camera runs as `tinker-ai.service`; the worker runs as `jarvis-hands.service`. Set `TINKER_CAMERA` and `JARVIS_TURBO_LIBRARY` in the optional `~/tinker-ai/state/runtime.env` before starting services. A non-secret example is in `config/runtime.env.example`.

```sh
sudo install -m 644 build/systemd/tinker-ai.service /etc/systemd/system/
sudo install -m 644 build/systemd/jarvis-hands.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now tinker-ai jarvis-hands
curl http://127.0.0.1:8765/health
```

The health endpoint checks the HTTP service; it does not certify model correctness. Open the monitor to create camera demand, then check `/api/status` for camera state. Keep the HTTP port on loopback and access it through SSH.
