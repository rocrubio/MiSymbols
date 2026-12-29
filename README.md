<img src="assets/app.png" width="96" alt="MiSymbols icon">

# MiSymbols

Symbols and emoji, one keystroke away: a small replacement for the Windows 11 emoji panel (Win+.).

- About 1,700 useful symbols first (Greek, maths, arrows, currency, units, punctuation and more),
  and every emoji, drawn with Twemoji.
- Search by name in English, Catalan and Spanish at once.
- Draw a symbol to find it.
- A small glass panel that opens next to the text cursor, in light and dark.
- One native program. No network access, no clipboard use, no history of what you pick.

| | |
| --- | --- |
| ![Symbols, light](docs/symbols-light.png) | ![Symbols, dark](docs/symbols-dark.png) |
| ![Emoji](docs/emoji-light.png) | ![Drawing](docs/draw-light.png) |

The pictures are drawn by the program itself over a stand-in background.

## Install

Windows 11, 64-bit. Download `MiSymbols-Setup.exe` from the
[Releases page](https://github.com/rocrubio/MiSymbols/releases) and run it.

The installer is not code-signed, so Windows SmartScreen may show "Windows protected your PC".
Choose **More info**, then **Run anyway**, if you downloaded it from this project's Releases page.

Setup asks for administrator permission, because it

- copies the program to `%ProgramFiles%\MiSymbols\`,
- creates the scheduled task "MiSymbols", which starts it at sign-in with administrator rights (so
  that Win+. also works while an administrator window is in front),
- adds MiSymbols to the Start menu and to Installed apps.

It is installed for one Windows user. Approve with your own account: another account's administrator
password is refused. Running a newer setup upgrades the installed copy.

The Windows panel itself is not touched: while MiSymbols is running (and not paused) it takes over
the shortcut.

## Use

| Keys or action | What it does |
| --- | --- |
| Win+. or Win+; | Open or close the panel |
| Type | Search symbols and emoji by name |
| Arrow keys | Move the selection |
| Enter or click | Insert and close |
| Shift+Enter or Shift+click | Insert and keep the panel open |
| Press and hold, or right-click, an emoji | Choose a skin tone (remembered for that emoji) |
| Tab, Shift+Tab | Switch between Symbols and Emoji |
| Pencil button | Show or hide the drawing card (in Symbols) |
| Ctrl+Z (drawing) | Undo the last stroke |
| Esc | Close the drawing card, then clear the search, then close |

Win+; means the key combination that types `;`. Where `;` needs Shift (the Spanish layout, for
example) that is Win+Shift+comma, and Win+comma keeps its Windows meaning.

The tray icon has Open, Pause, Start with Windows and Quit. While paused, Win+. opens the Windows
panel.

**Privacy.** MiSymbols makes no network connections. To catch Win+. it installs a system-wide
keyboard hook, which sees every key press but only acts on that shortcut; keys are not stored or
logged. When the panel opens it takes a picture of the screen area behind it for the glass effect,
kept in memory and discarded on close, and asks the focused app where the text cursor is. The only
things saved are your skin-tone choices and the pause setting, in `%LOCALAPPDATA%\MiSymbols\`. The
installed app runs with administrator rights.

## Uninstall

Settings > Apps > Installed apps > MiSymbols > Uninstall. It asks whether to delete your settings
(`%LOCALAPPDATA%\MiSymbols\`) too.

## Build

Needs Rust (stable, MSVC toolchain) and the Visual Studio Build Tools.

    cargo build --release

The result is `target\release\misymbols.exe`, with all data and images inside. To build the
installer as well, install [Inno Setup 6](https://jrsoftware.org/isinfo.php) and run

    pwsh tools\build.ps1

which writes `dist\MiSymbols-Setup.exe`.

`misymbols.exe --render out.png [--view symbols|emoji|draw] [--theme light|dark] [--query TEXT]`
draws the panel into a picture.

## Development

    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo test
    cargo build --release
    cargo test --release --test e2e -- --ignored --test-threads=1

The last one takes the keyboard and mouse for about half a minute: it starts the app, presses the
real hotkey and types into a window it creates itself. Do not use the computer while it runs, and
quit an installed MiSymbols first (it would answer the hotkey too). Set `MISYMBOLS_E2E_SHOTS` to an
existing folder to also capture the panel. To see frames from the middle of the animations, set
`MISYMBOLS_SHOTS` to a folder and run `cargo test --release --test visual -- --ignored`.

## Licence and credits

MiSymbols is free software under the [GNU General Public License v3](LICENSE).

It includes [Twemoji](https://github.com/jdecked/twemoji) graphics (CC-BY 4.0) and Unicode data
(Unicode License); see [THIRD-PARTY-NOTICES](THIRD-PARTY-NOTICES.txt).

Copyright © 2026 rocrubio

Not affiliated with or endorsed by Microsoft. Windows is a trademark of the Microsoft group of
companies.
