#!/usr/bin/env python3
"""Prints THIRD-PARTY-NOTICES.md: everything inside the app that others wrote, with its licence texts.
With --windows, the same for the Windows app: THIRD-PARTY-NOTICES-windows.md.
Reads the crates that Cargo already has; run any cargo build first."""
import hashlib, json, pathlib, subprocess, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
WINDOWS = "--windows" in sys.argv
TARGETS = ["x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc"] if WINDOWS else ["aarch64-apple-darwin"]

used = {}
for target in TARGETS:
    meta = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target], cwd=ROOT))
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    packages = {p["id"]: p for p in meta["packages"]}
    # What ends up in the program: no build scripts, no tests.
    seen, todo = set(), [p for p in meta["workspace_members"]]
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    used.update((i, packages[i]) for i in seen if packages[i]["source"])
crates = sorted(used.values(), key=lambda p: (p["name"], p["version"]))

out = ["# Third-party notices", "",
"little fishy itself is under the licence in `LICENSE`. This file lists the work of others that little fishy contains or uses.", "",
"## The translation model (not included)", "",
"little fishy uses Google's TranslateGemma. The model is not part of this repository or of the app. A person who asks for it",
"downloads it from the Ollama library, after agreeing to its terms. On the computer, little fishy then makes a changed copy:",
"it removes the image part and adds settings that llama.cpp needs. The words that the model produces are not changed by this.", "",
"> Gemma is provided under and subject to the Gemma Terms of Use found at gemma.ai/resources/terms", "",
"Prohibited uses: https://gemma.ai/resources/prohibited-use/", "",
"Google did not make, review or endorse little fishy.", "",
"## Layout correction", "",
"The keyboard layout correction follows HebrewLayoutFixer, https://github.com/fincat-boop/hebrew-layout-fixer,",
"by the same author. MIT License, Copyright (c) 2026 HebrewLayoutFixer contributors.", "",
"## The translation engine", "",
*(["The folder `engine` holds the official Windows build of llama.cpp, https://github.com/ggml-org/llama.cpp,",
"at the version named in `tools/windows/build.ps1`. Beside it are Microsoft's C++ runtime files msvcp140.dll, vcruntime140.dll and",
"vcruntime140_1.dll, which are Microsoft's and come with Visual Studio under its terms for redistributable code. libomp.dll",
"is LLVM's OpenMP library. llama.cpp contains"] if WINDOWS else
["`Contents/Resources/engine` holds the official macOS build of llama.cpp, https://github.com/ggml-org/llama.cpp,",
"at the version named in `tools/fetch-engine.sh`. It contains"]), "the parts below. SHA-1 by Steve Reid and SHA-256 by",
"Igor Pavlov, also inside, are in the public domain.", ""]
engine = [("llama.cpp and ggml", ROOT / "vendor/engine/LICENSE-llama.cpp")] + \
    [(f.stem, f) for f in sorted((ROOT / "licenses").glob("*.txt"))] + \
    [(f.stem, f) for f in sorted((ROOT / "licenses/windows").glob("*.txt")) if WINDOWS]
for name, file in engine:
    out += [f"### {name}", "", "```text", file.read_text().strip(), "```", ""]

out += ["## Rust libraries", "", "| Library | Licence |", "| --- | --- |"]
out += [f"| [{p['name']} {p['version']}](https://crates.io/crates/{p['name']}/{p['version']}) | {p['license'] or 'see text'} |" for p in crates]
out += ["", "The libraries under MPL-2.0 are used without changes. Their source is at the links above.", "", "### Licence texts", ""]
texts, missing = {}, []
for p in crates:
    folder = pathlib.Path(p["manifest_path"]).parent
    files = [f for f in sorted(folder.iterdir()) if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT", "UNLICENSE"))]
    if not files:
        missing.append(f"{p['name']} {p['version']} ({p['license']})")
    for f in files:
        t = f.read_text(errors="replace").strip()
        texts.setdefault(hashlib.sha256(" ".join(t.split()).encode()).hexdigest(), (t, []))[1].append(f"{p['name']} {p['version']}")
for t, names in sorted(texts.values(), key=lambda x: x[1][0]):
    fence = "````" if "```" in t else "```"
    out += ["<details><summary>" + ", ".join(dict.fromkeys(names)) + "</summary>", "", fence + "text", t, fence, "", "</details>", ""]
out += ["These libraries name their licence but do not include its text: " + ", ".join(missing) + ".",
        "The texts for them, from their repositories (for selectors, the MPL-2.0 text above):", ""]
for f in sorted((ROOT / "licenses/rust").glob("*.txt")):
    out += [f"#### {f.stem}", "", "```text", f.read_text().strip(), "```", ""]
print("\n".join(out))
print(f"{len(crates)} libraries, {len(texts)} texts, {len(missing)} without a text", file=sys.stderr)
