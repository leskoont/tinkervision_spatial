# Third-party components

The project does not bundle third-party model weights, native runtime libraries, firmware, datasets or vendor documentation. Their licenses and notices remain separate from the project's MIT license.

| Component | Role | Upstream |
|---|---|---|
| Google MediaPipe | Hand/palm model family and model resources | https://github.com/google-ai-edge/mediapipe |
| PINTO model zoo | Conversion resources used during development | https://github.com/PINTO0309/PINTO_model_zoo |
| TensorFlow Lite | Model execution through the C API | https://github.com/tensorflow/tensorflow |
| Coral Edge TPU runtime/compiler | Hardware delegate and model compilation | https://github.com/google-coral/edgetpu |
| libjpeg-turbo | JPEG decoding through TurboJPEG | https://libjpeg-turbo.org/ |
| GStreamer / PyGObject | Camera capture and Python bindings | https://gstreamer.freedesktop.org/ / https://pygobject.gnome.org/ |
| Rust crates | JPEG fallback and JSON handling | Exact dependencies and checksums are in Cargo.lock |

Review the license of each exact asset before redistribution. Dataset access permission is not a license to redistribute its images or trained derivatives. Include the required upstream notices in any binary or model distribution you create. This repository grants no rights to ASUS trademarks or operating-system images.
