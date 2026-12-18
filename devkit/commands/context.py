#!/usr/bin/env python3
import argparse
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
EXTENSIONS = {".c", ".h", ".rs", ".py", ".sh", ".md", ".toml"}
SCAN_DIRS = ["src", "include", "rust", "tests"]

def git_files():
    result = subprocess.run(
        ["git", "ls-files", "-co", "--exclude-standard", "--",
         *SCAN_DIRS],
        cwd=ROOT, capture_output=True, text=True
    )
    return [ROOT / p for p in result.stdout.splitlines()
            if Path(p).suffix in EXTENSIONS]

def read(path):
    try:
        return path.read_text(encoding="utf-8", errors="replace")
    except (OSError, UnicodeError):
        return None

def symbols(content, suffix):
    if suffix == ".rs":
        pattern = r"\bfn\s+([A-Za-z_]\w*)"
    else:
        pattern = r"^\s*(?:static\s+)?(?:inline\s+)?[\w:*]+\s+([A-Za-z_]\w*)\s*\([^;]*\)\s*\{"
    return set(re.findall(pattern, content, re.MULTILINE))

def main(argv):
    parser = argparse.ArgumentParser(description="Build complete XENUS context")
    parser.add_argument("target", help="Target source file")
    parser.add_argument("-o", "--output", default="devkit/context_bundle.md")
    args = parser.parse_args(argv)

    target = (ROOT / args.target).resolve()
    if not target.is_file() or ROOT not in target.parents:
        print("ERROR: Target file does not exist inside XENUS.")
        return 1

    content = read(target)
    if content is None:
        print("ERROR: Cannot read target.")
        return 1

    files = set()
    files.add(target)
    symbols_found = symbols(content, target.suffix)

    # Collect local headers recursively.
    queue = [target]
    while queue:
        current = queue.pop()
        text = read(current)
        if text is None:
            continue
        for inc in re.findall(r'^\s*#include\s+"([^"]+)"', text, re.M):
            candidates = [
                current.parent / inc,
                ROOT / "include" / inc,
                ROOT / "src" / inc,
            ]
            for candidate in candidates:
                candidate = candidate.resolve()
                if candidate.is_file() and ROOT in candidate.parents:
                    if candidate not in files:
                        files.add(candidate)
                        queue.append(candidate)

    # Find every tracked or untracked source file referencing target symbols.
    all_files = git_files()
    for path in all_files:
        if path in files:
            continue
        text = read(path)
        if text is None:
            continue
        if any(re.search(r"\b" + re.escape(sym) + r"\b", text)
               for sym in symbols_found):
            files.add(path)

    # Include matching tests even when symbol extraction is incomplete.
    stem = target.stem.lower()
    for path in all_files:
        if "test" in path.parts and stem in path.name.lower():
            files.add(path)

    ordered = sorted(files, key=lambda p: (p != target, str(p)))
    output = [
        "# XENUS CONTEXT BUNDLE",
        f"Target: `{target.relative_to(ROOT)}`",
        f"Files collected: {len(ordered)}",
        f"Symbols discovered: {len(symbols_found)}",
        "",
        "All collected files below contain their complete readable contents.",
        "No intentional line truncation is applied.",
        "",
        "## Discovered symbols",
        ", ".join(sorted(symbols_found)) or "(none detected)",
        "",
    ]

    total_bytes = 0
    for path in ordered:
        text = read(path)
        if text is None:
            continue
        relative = path.relative_to(ROOT)
        total_bytes += len(text.encode("utf-8"))
        output.extend([
            "---",
            f"## FILE: `{relative}`",
            "",
            "```" + (path.suffix.lstrip(".") or "text"),
            text,
            "```",
            "",
        ])

    status = subprocess.run(
        ["git", "status", "--short"],
        cwd=ROOT, capture_output=True, text=True
    ).stdout

    output.extend(["---", "## GIT STATUS", "", "```text",
                   status or "(clean)", "```", ""])

    destination = ROOT / args.output
    destination.parent.mkdir(parents=True, exist_ok=True)
    destination.write_text("\n".join(output), encoding="utf-8")

    print(f"Context bundle: {destination.relative_to(ROOT)}")
    print(f"Files: {len(ordered)}")
    print(f"Source content: {total_bytes:,} bytes")
    print(f"Bundle size: {destination.stat().st_size:,} bytes")
    print("No content truncation performed.")
    return 0

if __name__ == "__main__":
    import sys
    raise SystemExit(main(sys.argv[1:]))
