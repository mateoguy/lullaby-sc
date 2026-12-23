"""Список библиотек и их лицензий: THIRD-PARTY.md. Запускать из корня проекта."""
import json, subprocess

cmd = ["cargo", "metadata", "--format-version", "1", "--locked", "--no-default-features", "--filter-platform", "x86_64-pc-windows-msvc"]
meta = json.loads(subprocess.run(cmd, capture_output=True, check=True, encoding="utf8").stdout)
rows = sorted((p["name"], p["version"], p["license"] or "see the repository", p["repository"] or "") for p in meta["packages"] if p["source"])
with open("THIRD-PARTY.md", "w", encoding="utf8", newline="\n") as f:
    f.write("# Libraries\n\nLullaby SC is built with these libraries. The full text of each license is in the repository of the library.\n\n")
    f.write("The interface uses [Slint](https://slint.dev) under the Slint Royalty-free License 2.0. Graphics use [Skia](https://skia.org) under the BSD 3-Clause License. The [Onest](https://github.com/googlefonts/onest) font is under the SIL Open Font License 1.1.\n\n")
    f.write("| Library | Version | License |\n|---|---|---|\n")
    for name, version, lic, repo in rows:
        f.write(f"| {f'[{name}]({repo})' if repo else name} | {version} | {lic} |\n")
print(len(rows), "библиотек")
