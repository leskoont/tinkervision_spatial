"""Render systemd units without installing, enabling or restarting services."""
import argparse
import re
from pathlib import Path, PurePosixPath


def render(user, home):
    if not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_.-]*", user):
        raise ValueError("Invalid service user")
    if (
        not re.fullmatch(r"/[A-Za-z0-9_./-]+", home)
        or ".." in PurePosixPath(home).parts
    ):
        raise ValueError("Home must be a simple absolute Linux path")
    home = home.rstrip("/")
    shared = f"""Type=simple
User={user}
Group={user}
EnvironmentFile=-{home}/tinker-ai/state/runtime.env
Restart=on-failure
RestartSec=5
NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ProtectHome=read-only
"""
    camera = f"""[Unit]
Description=Tinker Vision camera and HTTP service
After=network.target

[Service]
{shared}SupplementaryGroups=video
WorkingDirectory={home}/tinker-ai
ExecStart=/usr/bin/python3 {home}/tinker-ai/src/tinker_ai_server.py
ReadWritePaths={home}/tinker-ai/state
MemoryMax=128M

[Install]
WantedBy=multi-user.target
"""
    worker = f"""[Unit]
Description=Tinker Vision on-device hand tracking
After=tinker-ai.service
Requires=tinker-ai.service

[Service]
{shared}WorkingDirectory={home}/jarvis-spatial
ExecStart={home}/jarvis-spatial/edge-native/target/release/hand_worker
MemoryMax=256M

[Install]
WantedBy=multi-user.target
"""
    return {"tinker-ai.service": camera, "jarvis-hands.service": worker}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--user", required=True)
    parser.add_argument("--home", required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    units = render(args.user, args.home)
    args.output.mkdir(parents=True, exist_ok=False)
    for name, content in units.items():
        with (args.output / name).open("w", encoding="utf-8", newline="\n") as stream:
            stream.write(content)
    print("Rendered two units. Review and install them separately.")


if __name__ == "__main__":
    main()
