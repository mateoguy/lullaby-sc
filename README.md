# Lullaby SC

**A SoundCloud player for Windows.** Sign in to your account, and your playlists, likes and recommendations are in one light window. The player is written in Rust, starts in about half a second and stays smooth while you scroll. Everything you see can be moved, recolored or removed.

[Русская версия](README.ru.md)

## Download

| File | Who it is for |
|---|---|
| **[Lullaby-SC-Setup.exe](../../releases/latest/download/Lullaby-SC-Setup.exe)** | Most people. Open it, click Install, and a shortcut appears on the desktop. |
| [Lullaby-SC-Portable.zip](../../releases/latest/download/Lullaby-SC-Portable.zip) | Those who prefer no installation. Unpack it and open `lullaby-sc.exe`. |

Then sign in to SoundCloud in the window that opens. That is all.

<img src="docs/setup.webp" alt="Installer" height="420"> <img src="docs/signin.webp" alt="Sign-in screen" height="420">

![Home](docs/home.webp)

## What it does

- **Finds tracks first.** Playlists, albums and artists are one click away on the next tabs.
- **Adds a track in one press.** Press A, or the plus next to any track, and it goes to your playlist. This also works for similar tracks that play after a list ends.
- **Plays without gaps between lists.** When a playlist ends, similar tracks take over. You can turn this off.
- **Moves its buttons.** Every button is a block. Drag it to any cell, and the others make room.
- **Has 13 live backgrounds.** The video card draws them in the colors of the cover, at the full resolution of the window. You can also use your own video, GIF or picture, or video wallpapers from Wallpaper Engine. The player frames each file for your window, and you can move and zoom it by hand. Falling snow has its own sliders for amount and density.
- **Fits any window.** A tall narrow column for the second monitor and a thin strip have their own layouts.
- **Works from the taskbar.** Previous, pause and next are under the preview, and the preview itself stays live.
- **Takes requests.** Describe a change in words, and an assistant makes it: Claude, ChatGPT, Gemini, or a model on your own computer through Ollama or LM Studio.

| | |
|---|---|
| ![Big player](docs/player.webp) | ![Search](docs/add.webp) |
| ![Moving buttons](docs/build.webp) | ![Backgrounds](docs/backgrounds.webp) |

<img src="docs/column.webp" alt="Column" height="420"> <img src="docs/winter.webp" alt="New Year look" height="420">

![Strip](docs/strip.webp)

## Installation details

- You need 64-bit Windows 10 or 11 and a SoundCloud account. A free one is enough.
- The player uses WebView2. Windows 11 already has it, and most computers with Windows 10 do too.
- Windows may show the "Windows protected your PC" warning on the first start, because the program has no paid digital signature. Click **More info**, then **Run anyway**. To make sure the file is genuine, compare its checksum with `SHA256.txt` on the Releases page.
- The installer does not ask for administrator rights. To update, run a newer installer: your settings and playlists stay.
- To remove the player, open **Settings > Apps** in Windows and find Lullaby SC there.
- The portable version keeps its settings next to the program, so its folder must be writable.

## Keys

| Key | Action |
|---|---|
| Space | play or pause |
| Ctrl + ← → | previous and next track |
| Ctrl + ↑ ↓ | volume |
| / | search |
| A | add to the last playlist |
| L | add to Favorites |
| F, F11 | big player, full screen |
| W | window size: regular, column, strip |
| E | move buttons |
| B | change background |
| C | assistant |

The full list is at the bottom of Settings.

## Privacy

- You sign in on the SoundCloud form. The player does not see your password.
- The session stays in the browser profile in `%LOCALAPPDATA%\lullaby-sc`. The player never writes it to its own files or logs.
- Assistant keys are kept in Windows Credential Manager and are sent only to the service they belong to.
- The assistant can change only the look of the player. It has no access to your account or files.
- There is no telemetry.

## Limits

- This project is not affiliated with SoundCloud.
- Sound comes from the official SoundCloud widget. The player does not download music and does not unlock paid tracks.
- Search and your library use the same requests as the SoundCloud website. They are not a public API and may stop working one day. All of them are in `src/api.rs`.
- Tracks you add to playlists are stored in the player, in `playlists.json`. They do not appear on the SoundCloud website.

## Build

Install [Rust](https://rustup.rs) with the MSVC toolchain, then:

```
cargo run --release                                 # for development, with self-checks inside
cargo build --profile dist --no-default-features    # the final program
python tools/pack.py                                # the installer and the zip in the release folder
```

## Tests

```
cargo test                 # logic, layouts, shaders
python tools/strings.py    # every string is translated
```

The program can also click through itself. In this mode it talks to a made-up SoundCloud, so the real one is not touched:

```
set SC_LAB=1
set SC_EXAM=music,net,shape,keys,acts,files,search,lists,lang,forms,bar,scenes,frame,minds,sign
set SC_LOG=log.txt
target\release\lullaby-sc.exe
```

`SC_EXAM=monkey4000` with `SC_SEED=1` performs 4000 random actions and checks the state after each one. `gate` checks the first start without an account, and `setup` checks the installer in a sandbox.

## Where things are

| Path | What is inside |
|---|---|
| `ui/` | the interface in Slint |
| `src/main.rs` | player state, queue, windows |
| `src/api.rs` | all requests to SoundCloud |
| `src/layout.rs`, `src/shape.rs` | the grid and moving blocks |
| `src/stage.rs`, `src/scenes/` | live backgrounds, one shader for each |
| `src/custom.rs`, `src/mcp.rs` | what an assistant may change, and the door it uses |
| `src/lab/` | self-checks, not included in the final program |
| `src/setup.rs`, `ui/setup.slint` | the installer. It is the same program: a file with "setup" in its name installs itself |
| `lang/` | translations |

To add a language, copy `lang/ru`, translate the file and add the language to `src/lang.rs`.

## License

[MIT](LICENSE). The Onest font is under the [SIL Open Font License](assets/Onest-OFL.txt). Licenses of the libraries are listed in [THIRD-PARTY.md](THIRD-PARTY.md).

[![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png)](https://slint.dev)
