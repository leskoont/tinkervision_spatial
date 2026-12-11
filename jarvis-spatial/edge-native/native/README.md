# Native affine preprocessing

The optional `tinker_warp_rgb` C ABI converts RGB8 frames into float32 affine crops. The aarch64 implementation uses NEON; the worker retains a scalar Rust fallback.

Build on the board with `sh build.sh`. It uses Cortex-A53 tuning, `-ffp-contract=off` and no fast-math. The library is written to a temporary filename before replacement. An already running process retains its loaded version until restart.

Tests under `tests/` contain synthetic numeric geometry only. They are not camera records or a recognition-accuracy benchmark.
