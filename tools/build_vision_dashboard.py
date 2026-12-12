"""Assemble self-contained monitor/playground HTML; no external asset requests."""
from pathlib import Path

root = Path(__file__).resolve().parents[1]
web = root / "src/web"
s = (web / "vision-shell.html").read_text(encoding="utf-8")
for name in ("vision-shell-1.css", "vision-shell-1.js", "vision-shell-2.js", "vision-shell-3.js", "vision-shell-4.js"):
    tag = "style" if name.endswith(".css") else "script"
    placeholder = f"<!-- INLINE:{name} -->"
    assert s.count(placeholder) == 1
    s = s.replace(placeholder, f"<{tag}>" + (web / name).read_text(encoding="utf-8") + f"</{tag}>", 1)
selector = '<script>document.documentElement.dataset.view=new URLSearchParams(location.search).get("view")==="playground"?"playground":"monitor";</script>'
s = s.replace(
    "</head>",
    selector
    + "<style>"
    + (web / "dashboard.css").read_text(encoding="utf-8")
    + (web / "playground-theme.css").read_text(encoding="utf-8")
    + "</style></head>",
    1,
)
start = s.index("<header>")
end = s.index("</header>", start) + len("</header>")
s = (
    s[:start]
    + """<header><span class="brand"><span class="brand-mark" aria-hidden="true">◉</span>Tinker <em>Vision</em></span><nav aria-label="Главная навигация"><a class="nav-monitor" href="/">Монитор</a><a class="nav-playground" href="/?view=playground">Плейграунд ↗</a></nav><span id="status" class="badge off">Подключение</span></header>"""
    + (web / "dashboard.html").read_text(encoding="utf-8")
    + s[end:]
)
old = "const layout=document.querySelector('.layout');for(const panel of [...layout.children])if(!panel.classList.contains('playground'))dock.append(panel);document.body.append(dock);"
new = "const layout=document.querySelector('.layout');for(const panel of [...layout.children])if(!panel.classList.contains('playground'))dock.append(panel);if(document.documentElement.dataset.view==='playground'){document.body.append(dock)}else{dock.hidden=false;layout.append(dock)};"
assert s.count(old) == 1
s = s.replace(old, new)
old = "let s=await r.json(),live=running&&s.camera==='live';"
assert s.count(old) == 1
s = s.replace(
    old,
    "let s=await r.json();window.dispatchEvent(new CustomEvent('vision-camera',{detail:s}));let live=running&&s.camera==='live';",
)
old = "lastDrawSequence=s.sequence;resultArrivals.push(received);"
assert s.count(old) == 1
s = s.replace(
    old,
    "lastDrawSequence=s.sequence;window.dispatchEvent(new CustomEvent('vision-result',{detail:s}));resultArrivals.push(received);",
)
s = s.replace(
    "</body>",
    "<script>"
    + (web / "dashboard.js").read_text(encoding="utf-8")
    + "</script></body>",
)
(web / "index.html").write_text(s, encoding="utf-8", newline="\n")
print("Built", len(s.encode()), "bytes")
