"""Syntax-check maintained JavaScript and assembled inline scripts; no browser execution."""
from html.parser import HTMLParser
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]


class Scripts(HTMLParser):
    def __init__(self):
        super().__init__()
        self.current = None
        self.scripts = []

    def handle_starttag(self, tag, attrs):
        if tag == "script":
            attrs = dict(attrs)
            if not attrs.get("src") and attrs.get("type", "text/javascript") in (
                "text/javascript",
                "application/javascript",
                "module",
            ):
                self.current = []

    def handle_data(self, data):
        if self.current is not None:
            self.current.append(data)

    def handle_endtag(self, tag):
        if tag == "script" and self.current is not None:
            self.scripts.append("".join(self.current))
            self.current = None


def main():
    count = 0
    for path in sorted((ROOT / "src/web").glob("*.js")):
        subprocess.run(["node", "--check", str(path)], check=True)
        count += 1
    parser = Scripts()
    parser.feed((ROOT / "src/web/index.html").read_text(encoding="utf-8"))
    for source in parser.scripts:
        subprocess.run(["node", "--check"], input=source.encode("utf-8"), check=True)
        count += 1
    print(f"Checked {count} standalone and inline JavaScript scripts.")


if __name__ == "__main__":
    main()
