# Windows client

Requirements: Windows 10 or later, Windows OpenSSH client, Rust toolchain and SSH-key access to the board. No local ML runtime is needed for operation.

## SSH

Copy the host block from `config/ssh_config.example` into your own SSH configuration and adapt the user/address/key path. Never commit your real configuration or private key. Verify `ssh tinker` manually and accept only a verified host key.

The client uses alias `tinker` by default. Override it with `TINKER_SSH_HOST`; override the board-side transport command with `TINKER_REMOTE_STREAM`. The default remote command is relative to the SSH user's home directory.

## Build and dry run

```powershell
cargo build --release --locked --manifest-path jarvis-spatial/Cargo.toml
Copy-Item jarvis-spatial/config.example.ini jarvis-spatial/config.ini
powershell -File tools/open-tinker-vision.ps1
.\jarvis-spatial\Test-JARVIS.cmd
```

`Test-JARVIS.cmd` uses `--dry-run`, so it does not send mouse input. `Start-JARVIS.cmd` starts normal operation, initially disabled. Enable control explicitly in Tinker Vision after checking tracking.

Esc/F9 exits and releases held buttons. Transport reconnection starts disabled. The host configuration is only a starting point; settings received from the board can replace it. Changing settings disarms control.

The tunnel launcher checks health, refuses an occupied unverified local port and starts a hidden loopback-only SSH forward with keepalives. It is not a persistent service supervisor; run it again if the SSH process exits.
