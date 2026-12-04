#!/usr/bin/env python3
"""Mirror the class sets of the kit macros into HTML so ui8px can lint them.

ui8px reads static `class="..."` attributes (and the string literals of Jinja expressions inside
them), but the macros in crates/ui/views pass classes as props (`{'Class': 'px-4 py-2'}`), which it
skips as mapping literals. This script (the counterpart of upstream `ui8px-extract.mjs`) writes one
`<i data-src="<file>:<line>" class="...">` per class string into .ui8px/extract/<file>/<macro>.html.

A string counts as a class set when it follows `'Class':`, `~` (a concatenated class part),
`cls=`, sits in a `set ... = '...'` or in a `"tone": "..."` map, and every token looks like a utility.
"""
import pathlib
import re
import shutil
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
SOURCES = [
    ROOT / "crates/ui/views/components.html",
    ROOT / "crates/ui/views/icons.html",
    ROOT / "resources/views/ui8kit.html",
]
OUT = ROOT / ".ui8px/extract"
TOKEN = re.compile(r"^[a-z0-9!@\-:/.\[\]_%()=]+$")
LITERAL = re.compile(r"""(?P<lead>'Class':\s*\(?|~\s*|cls=|set [a-z_]+ = |"[a-z]+":\s*|else\s+)(?P<q>['"])(?P<v>[^'"]*)(?P=q)""")
MACRO = re.compile(r"macro\s+([a-z_]+)\(")


def is_classes(value: str) -> bool:
    toks = value.split()
    return bool(toks) and all(TOKEN.match(t) and not t.startswith("-") and not t.endswith("-") for t in toks) and any("-" in t for t in toks)


def main() -> int:
    if OUT.exists():
        shutil.rmtree(OUT)
    count = 0
    for src in SOURCES:
        rel = src.relative_to(ROOT).as_posix()
        per_macro: dict[str, list[str]] = {}
        macro = "_top"
        for no, line in enumerate(src.read_text().splitlines(), 1):
            m = MACRO.search(line)
            if m:
                macro = m.group(1)
            if line.lstrip().startswith("{#"):
                continue
            for lit in LITERAL.finditer(line):
                value = lit.group("v").strip()
                if lit.group("lead").startswith('"') and " " not in value:
                    continue  # a name map ({"dashboard": "layout-dashboard"}), not a class set
                if is_classes(value):
                    per_macro.setdefault(macro, []).append(f'<i data-src="{rel}:{no}" class="{value}"></i>')
                    count += 1
        for macro, items in per_macro.items():
            path = OUT / rel.replace("/", "__") / f"{macro}.html"
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("\n".join(items) + "\n")
    (OUT / ".gitignore").write_text("*\n")
    print(f"ui8px-extract: {count} class sets -> {OUT.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
