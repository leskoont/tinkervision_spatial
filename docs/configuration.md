# Configuration

| Setting | Location | Purpose |
|---|---|---|
| `TINKER_CAMERA` | Board service environment | V4L2 capture node; default `/dev/video0` |
| `JARVIS_TURBO_LIBRARY` | Board worker environment | Absolute path to a compatible TurboJPEG shared library |
| `TINKER_SSH_HOST` | Windows client environment | SSH host alias; default `tinker` |
| `TINKER_REMOTE_STREAM` | Windows client environment | Board-side transport command, relative to the SSH user's home by default |
| `config.ini` | Windows client, local and ignored | Initial cursor bounds, smoothing and gesture thresholds |
| `state/controller.json` | Board, local and ignored | Persisted settings managed through the web interface |

The web interface configures the leading hand, mirror direction, cursor smoothing, drag delay, pinch thresholds and freshness timeout. The server's freshness timeout defaults to500 ms. Threshold hysteresis separates pressing and releasing; it does not measure model certainty.

HTTP binds to loopback. The supplied web-control origin check assumes the standard local port 8765; do not change only one side of the transport configuration. No port is exposed publicly by the supplied SSH launcher.

Environment examples are templates, not credentials. Do not store Wi-Fi passwords, access tokens, SSH keys or private addresses in tracked files.
