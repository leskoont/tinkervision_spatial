"""Check tracked publication sources without printing matched secret values."""
import argparse
import ast
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
FORBIDDEN_PARTS = {
    "logs",
    "research",
    "private",
    "datasets",
    "toolchains",
    "runtime-assets",
    "state",
}
FORBIDDEN_SUFFIXES = {
    ".pem",
    ".key",
    ".pub",
    ".p12",
    ".pfx",
    ".bundle",
    ".img",
    ".imx",
    ".bin",
    ".npz",
    ".npy",
    ".tflite",
    ".onnx",
    ".pt",
    ".pth",
    ".jsonl",
    ".events",
    ".log",
    ".mp4",
    ".mjpg",
    ".mjpeg",
    ".jpg",
    ".jpeg",
}
RULES = {
    "private-key": rb"-----BEGIN (?:OPENSSH |RSA |EC |DSA )?PRIVATE KEY-----",
    "github-token": rb"(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{30,})",
    "aws-access-key": rb"(?:AKIA|ASIA)[A-Z0-9]{16}",
    "embedded-url-credential": rb"https?://[^\s/:@]+:[^\s/@]+@",
    "personal-windows-profile": rb"[A-Za-z]:[\\/]Users[\\/][^\\/\s\"']+",
    "private-network-address": rb"\b(?:192\.168\.\d{1,3}\.\d{1,3}|10\.\d{1,3}\.\d{1,3}\.\d{1,3}|172\.(?:1[6-9]|2\d|3[01])\.\d{1,3}\.\d{1,3})\b",
}


def git(*args):
    return subprocess.check_output(
        ["git", "-c", "safe.directory=" + ROOT.as_posix(), "-C", str(ROOT), *args],
        stderr=subprocess.DEVNULL,
    )


def check_path(name):
    path = Path(name)
    if (
        FORBIDDEN_PARTS.intersection(path.parts)
        or path.suffix.lower() in FORBIDDEN_SUFFIXES
    ):
        raise ValueError("Forbidden publication path: " + name)
    if path.name in {"EXPERIMENTS.md", "AGENTS.md", "config.ini", ".env"}:
        raise ValueError("Private configuration or journal path: " + name)
    if path.name.startswith(".env.") and path.name != ".env.example":
        raise ValueError("Private environment file: " + name)


def check_content(name, data):
    for rule, pattern in RULES.items():
        if re.search(pattern, data):
            raise ValueError(
                f"Publication scan failed: {rule} in {name}; value withheld"
            )


def check_links(path, text):
    for target in re.findall(r"!?\[[^\]]*\]\(([^)]+)\)", text):
        target = target.split("#", 1)[0].strip("<>")
        if not target or "://" in target or target.startswith("mailto:"):
            continue
        resolved = (path.parent / target).resolve()
        if ROOT not in resolved.parents or not resolved.exists():
            raise ValueError(
                "Missing or external local Markdown link in "
                + str(path.relative_to(ROOT))
            )


def check_history():
    objects = git("rev-list", "--objects", "--all").decode().splitlines()
    paths = {}
    for item in objects:
        oid, _, path = item.partition(" ")
        if path:
            check_path(path)
        paths[oid] = path or "commit metadata"
    process = subprocess.Popen(
        [
            "git",
            "-c",
            "safe.directory=" + ROOT.as_posix(),
            "-C",
            str(ROOT),
            "cat-file",
            "--batch",
        ],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
    )
    count = 0
    try:
        for oid, name in paths.items():
            process.stdin.write((oid + "\n").encode())
            process.stdin.flush()
            header = process.stdout.readline().split()
            data = process.stdout.read(int(header[2]))
            assert process.stdout.read(1) == b"\n"
            if header[1] in (b"blob", b"commit", b"tag"):
                check_content(name, data)
                count += 1
    finally:
        process.stdin.close()
        process.stdout.close()
        process.wait()
    if process.returncode:
        raise ValueError("History scan process failed")
    print(f"Checked {count} reachable history objects.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--history", action="store_true")
    args = parser.parse_args()
    try:
        names = git("ls-files", "-z").decode().split("\0")
        paths = [ROOT / name for name in names if name]
    except (OSError, subprocess.CalledProcessError):
        paths = []
    if not paths:
        paths = [
            p
            for p in ROOT.rglob("*")
            if p.is_file()
            and not set(p.parts).intersection({".git", "__pycache__", "target"})
        ]
    for path in paths:
        name = path.relative_to(ROOT).as_posix()
        check_path(name)
        data = path.read_bytes()
        check_content(name, data)
        if path.suffix == ".py":
            ast.parse(data, filename=name)
        if path.suffix == ".md":
            check_links(path, data.decode("utf-8"))
    print(f"Checked {len(paths)} publication files; secret values were not printed.")
    if args.history:
        check_history()


if __name__ == "__main__":
    main()
