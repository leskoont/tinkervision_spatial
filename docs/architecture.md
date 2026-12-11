# Architecture

## Board

`src/tinker_ai_server.py` owns the camera and HTTP buffers. GStreamer supplies MJPEG frames with a single-buffer appsink; no model executes inside the camera service. The HTTP listener binds to loopback.

`hand_worker` obtains recent frames, decodes JPEG, prepares affine palm/landmark crops and executes compatible TFLite/Edge TPU models. It publishes hand observations to the camera service. The native NEON warp is optional; Rust supplies a fallback.

`hand_stream` transports observations, control state and acknowledgements through an SSH session. The Windows computer does not run the production models.

## Browser and client

The monitor shows the camera, landmarks and received telemetry. The playground is a separate view for gesture practice. Timing labels distinguish worker processing, result age and HTTP round trip; none alone is physical camera-to-screen latency.

The Windows client estimates cursor motion from the palm, smooths it and interprets pinch/drag/scroll gestures. Arming is explicit. Stale data, lost tracking, transport failure or exit must release held buttons. Reconnection begins disabled. Handedness and tracker IDs are model estimates, not guaranteed physical identities.

## Publication boundary

The repository contains maintained runtime code, configuration examples and synthetic tests. Private research, calibration captures and model payloads are outside this distribution. Historical accuracy and speed experiments are not release guarantees. Changes prepared here do not automatically deploy to a board.
