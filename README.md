# Tinker Vision Spatial

[![CI](https://github.com/leskoont/tinkervision_spatial/actions/workflows/ci.yml/badge.svg)](https://github.com/leskoont/tinkervision_spatial/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

On-device hand tracking, a live camera dashboard and gesture-based Windows mouse control for **ASUS Tinker Edge T**.

The board processes USB-camera frames using its CPU and Edge TPU. The browser displays video and landmarks; the Windows client receives coordinates over SSH and applies cursor gestures. Production inference stays on the board.

**Status:** development preview. Models, native runtime libraries and board provisioning are separate prerequisites. Tracking quality varies with lighting, occlusion and hand rotation; this repository does not claim production-grade recognition or a guaranteed end-to-end latency.

## Capabilities

- USB MJPEG camera stream with synchronized hand landmarks.
- Warm grey/orange monitoring interface with real frame-rate, processing and transport metrics.
- Separate playground for clicking, dragging and scrolling.
- Palm-centered cursor, smoothing, pinch hysteresis and configurable drag delay.
- Explicit arming, stale-data timeout, button release on loss and reconnect with control disabled.
- Optional event recording and replay; recordings remain local and are ignored by Git.

## Architecture

```mermaid
flowchart LR
  USB[USB camera] --> Camera[Camera / HTTP service]
  Camera --> Worker[Rust worker: CPU + Edge TPU]
  Worker --> Camera
  Camera --> Browser[Tinker Vision dashboard]
  Camera --> Transport[Board SSH transport]
  Transport --> Client[Windows Rust client]
  Client --> Mouse[Windows cursor / gestures]
```

## Measured performance

The following measurements were collected on a Tinker Edge T with a 640 × 480 MJPEG USB camera and Edge TPU. Each value is the average of **two latest-frame replay runs** on recorded camera scenes, comparing libjpeg-turbo 1.5.2 with 3.2.1. Lower is better.

```mermaid
xychart-beta
    title "Mean worker processing time (ms)"
    x-axis ["One hand", "Two hands", "Overlap"]
    y-axis "Milliseconds" 0 --> 50
    bar [42.922, 43.877, 44.700]
    bar [41.568, 41.989, 42.743]
```

First bar: decoder 1.5.2. Second bar: decoder 3.2.1. The chart shows processing on the board, **not camera-to-screen or camera-to-cursor latency**.

| Scene | Mean processing, old → new | Average of run p95 values, old → new |
|---|---:|---:|
| One hand | 42.922 → **41.568 ms** | 68.727 → 66.038 ms |
| Two hands | 43.877 → **41.989 ms** | 66.684 → 64.496 ms |
| Overlapping hands | 44.700 → **42.743 ms** | 67.787 → 64.804 ms |

The p95 column averages each run's p95; it is not the p95 of pooled samples. On a separate all-frame replay of 2,835 recorded frames, published coordinates, IDs and scores matched between decoder versions. On 597 recorded background frames, neither version published a hand. These checks establish output equivalence for those recordings; they do not establish general recognition accuracy or physical identity correctness. Latest-frame runs can select different frames, and performance varies with camera, lighting and workload.

The dashboard also reports camera FPS, result update rate and HTTP round trip. These measurements describe different stages and should not be added together as an end-to-end latency estimate.

## Get started

1. Prepare a Tinker Edge T with working Edge TPU runtime, USB camera and SSH-key access.
2. Follow [board installation](docs/installation.md), including the required model/native assets. Firmware images and trained weights are not bundled.
3. Build the [Windows client](docs/windows-client.md), copy the example configuration and establish the local SSH tunnel.
4. Open [the monitor](http://127.0.0.1:8765/) or [the playground](http://127.0.0.1:8765/?view=playground). Test in dry-run mode before arming mouse control.

```powershell
cargo build --release --locked --manifest-path jarvis-spatial/Cargo.toml
Copy-Item jarvis-spatial/config.example.ini jarvis-spatial/config.ini
powershell -File tools/open-tinker-vision.ps1
.\jarvis-spatial\Test-JARVIS.cmd
```

The commands above assume the board services and SSH alias are already configured. The client starts disabled. **Esc or F9** exits; the web interface provides the normal arm/disarm control.

## Repository layout

| Path | Purpose |
|---|---|
| `src/` | Camera/HTTP service and maintained web components |
| `jarvis-spatial/src/` | Windows input client, protocol and gesture controller |
| `jarvis-spatial/edge-native/` | Board worker, SSH transport and native affine preprocessing |
| `config/` | Non-secret configuration examples |
| `tools/` | Web build, SSH tunnel, service rendering and source validation |
| `docs/` | Installation, architecture, configuration and development |

Research journals, real camera captures, private configurations, datasets, trained weights and device identifiers are intentionally absent from the public history. Public test fixtures are synthetic.

## Development

See [development and validation](docs/development.md). CI tests hardware-independent controller contracts and checks source/build consistency. Native TPU execution and physical gesture acceptance require the board and are not implied by a green CI badge.

## License and attribution

Project source is licensed under [MIT](LICENSE), copyright **leskoont**. Preserve the copyright and permission notice when redistributing copies or substantial portions. External models and libraries retain their own licenses; see [third-party components](docs/third-party.md).
