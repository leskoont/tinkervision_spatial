# Model and native assets

Model weights, compiled binaries, firmware and trained checkpoints are not distributed. The MIT license covers project source, not external assets or training datasets. Obtain compatible assets from their authors or build them independently after reviewing their licenses.

## Model contract

Under `~/jarvis-spatial/models/modern-quant/float-heads/`:

| File | Required interface |
|---|---|
| `palm_detection_builtin_256_integer_quant_edgetpu.tflite` | Float RGB input 256Г—256; score output 2944 and regression output 2944Г—18 |
| `landmark_float_heads_edgetpu.tflite` | Float RGB input 224Г—224; outputs XYZ63, presence1, side1, world63; optional fifth output is original XYZ63 for tracking |

The four-output landmark model uses one coordinate tensor for both tracking and display. With five outputs, output0 supplies display coordinates and output4 preserves raw tracking coordinates. Output order and input normalization must match the worker; renaming an arbitrary model is insufficient.

Compiled models must target the installed runtime. A compiler's successful exit does not prove board compatibility. The development board used runtime13 packages, compiled explicitly with `edgetpu_compiler --min_runtime_version 13`. Validate initialization, outputs, negatives and full pipeline behavior on the board before deployment.

## Native libraries

The worker links `libtensorflowlite_c.so` and dynamically loads `libedgetpu.so.1`. Their ABI and architecture must be compatible with the board. TurboJPEG is loaded from `JARVIS_TURBO_LIBRARY`; the historical fallback directory is `~/jarvis-spatial/toolchains/turbo-3.2.1/`. Set the variable to the actual trusted library path instead of copying an unrelated binary.

No automatic downloader is provided: filenames do not establish provenance or licensing. Record and verify SHA-256 checksums for assets you install. Model invocation tests, calibration and deployment benchmarks belong on the board. Training, conversion and offline teacher evaluation may run on a development GPU, with separate training/validation data.
