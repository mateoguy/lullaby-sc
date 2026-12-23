"""Файлы для публикации в папке release: установщик, архив без установки и контрольные суммы.

В них только программа и описание: ни настроек, ни музыки, ни входа в аккаунт.
Пути этого компьютера из программы вырезаны, и перед упаковкой это проверяется.
"""
import hashlib, os, pathlib, subprocess, sys, zipfile

root = pathlib.Path(__file__).resolve().parent.parent
home = pathlib.Path.home()
cargo = pathlib.Path(os.environ.get("CARGO_HOME", home / ".cargo"))
target = root / "target" / "pack"

flags = [f"--remap-path-prefix={home}=home", f"--remap-path-prefix={root}=lullaby-sc", f"--remap-path-prefix={cargo}=cargo"]
# Библиотеки на C записывают в программу путь своего исходника: cl.exe берёт этот ключ из переменной CL.
trim = f'"/d1trimfile:{home}\\\\"' if " " in str(home) else f"/d1trimfile:{home}\\"
env = os.environ | {"CARGO_ENCODED_RUSTFLAGS": "\x1f".join(flags), "CARGO_TARGET_DIR": str(target), "CL": f"{trim} {os.environ.get('CL', '')}".strip()}
subprocess.run(["cargo", "build", "--profile", "dist", "--no-default-features", "--locked"], cwd=root, env=env, check=True)

exe = target / "dist" / "lullaby-sc.exe"
data = exe.read_bytes()
for s in (str(home), str(home).replace("\\", "/"), str(root)):
    for kind in ("utf8", "utf-16-le"):
        if s.lower().encode(kind) in data.lower():
            sys.exit(f"в программе остался путь этого компьютера: {s}")
if b"SC_EXAM" in data:
    sys.exit("в программу попали самопроверки")

# Свойства файла видит каждый, кто его скачал: там только название и версия.
for s in ("CompanyName", "LegalCopyright", "InternalName", "Comments"):
    if s.encode("utf-16-le") in data:
        sys.exit(f"в свойствах файла появилось лишнее поле: {s}")

HOW = """Lullaby SC, a SoundCloud player for Windows

1. Open lullaby-sc.exe
2. Sign in to SoundCloud in the window that opens
3. Enjoy the music

Unpack the whole folder first: the player keeps its settings next to the program.
If Windows shows a warning, click "More info", then "Run anyway".
Want a desktop shortcut? Download Lullaby-SC-Setup.exe instead.


Lullaby SC, плеер SoundCloud для Windows

1. Откройте lullaby-sc.exe
2. Войдите в SoundCloud в открывшемся окне
3. Слушайте музыку

Сначала распакуйте папку целиком: плеер хранит настройки рядом с программой.
Если Windows покажет предупреждение, нажмите «Подробнее», затем «Выполнить в любом случае».
Нужен ярлык на рабочем столе? Скачайте Lullaby-SC-Setup.exe.
"""

out = root / "release"
out.mkdir(exist_ok=True)
# Установщик это та же программа под другим именем.
setup = out / "Lullaby-SC-Setup.exe"
setup.write_bytes(data)
portable = out / "Lullaby-SC-Portable.zip"
inside = {"lullaby-sc.exe": data, "How to start.txt": b"\xef\xbb\xbf" + HOW.replace("\n", "\r\n").encode("utf8")}
inside |= {f"licenses/{pathlib.Path(n).name}": (root / n).read_bytes() for n in ("LICENSE", "THIRD-PARTY.md", "assets/Onest-OFL.txt")}
with zipfile.ZipFile(portable, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
    # Время у всех файлов одинаковое: оно не рассказывает, когда и у кого собирали.
    for name, body in inside.items():
        z.writestr(zipfile.ZipInfo(f"Lullaby SC/{name}", (2026, 1, 1, 0, 0, 0)), body, zipfile.ZIP_DEFLATED, 9)
(out / "SHA256.txt").write_text("".join(f"{hashlib.sha256(f.read_bytes()).hexdigest()}  {f.name}\n" for f in (setup, portable)), "utf8", newline="\n")
for f in (setup, portable):
    print(f, f"{f.stat().st_size / 1e6:.1f} МБ")
