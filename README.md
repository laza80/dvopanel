# Dvopanel

**English** · [Srpski](README.sr.md)

A clean two-panel file manager for Linux (Kubuntu) and Windows, written in Rust (egui).

## Language and look

In the title bar: **EN/SR** switches the language (English by default), **☀/🌙** toggles light and dark theme,
and **❄** turns on a subtle Christmas variant of either theme. Your choice is remembered.

## Settings and About

**⚙** in the title bar (or a click on the logo) opens Settings: language, theme, **font in panels** (any font
installed on the system; labels and buttons keep the system font) and **list size**. The same window shows the version, build date and an update check.

- **Ctrl + mouse wheel** over a list (or Ctrl + / Ctrl − / Ctrl 0) changes the size of rows, text and icons in the panels.
- **Path bar:** click on the current folder name or the empty space next to the path and the whole path is selected,
  ready for Ctrl+C (or type a new path and press Enter). **⧉** copies the path with one click.
- **⮞ / ⮜** (or **Ctrl+Shift+→ / Ctrl+Shift+←**) opens the active panel's location in the other panel too.
- **← / →** next to the path (or **Alt+← / Alt+→**, or the back/forward buttons on the mouse) go back and forward
  through the folders, archives and search results the panel has visited.
- **Transparency** (Settings, 0–20 % in steps of 1 %, default 3 % on Linux): the window background becomes see-through.
- **Blur**: the desktop behind the window is blurred by KDE's compositor (native Wayland and X11). Settings can turn
  the KDE blur effect on and set its **strength (1–15)** — note that this is a system-wide KDE setting that applies to
  all blurred windows. On Windows the acrylic effect is used (fixed strength) and transparency is off by default.

## Installation

### Windows 10/11 (x64)

In PowerShell, one command, no administrator rights:

```powershell
irm https://raw.githubusercontent.com/laza80/dvopanel/main/install.ps1 | iex
```

The program goes to `%LOCALAPPDATA%\Programs\Dvopanel` with a Start menu shortcut, and updates itself like on Linux.
Installed this way there is no SmartScreen warning. If you download `dvopanel-x86_64-windows.exe` from Releases
in a browser instead, Windows warns that the program is unsigned: *More info → Run anyway*.
Administrator operations (e.g. copying into `C:\Program Files`) ask for permission through the standard UAC dialog.

### Linux

On Kubuntu 24.04 or newer (x86_64), one command, no sudo:

```sh
curl -fsSL https://raw.githubusercontent.com/laza80/dvopanel/main/install.sh | sh
```

The program goes to `~/.local/bin/dvopanel`, with an icon and a launcher in the application menu.
The same command also updates manually.

## Updates

Once a day Dvopanel checks GitHub for a new version. If there is one, a **“⬆ New version …”** button appears
in the title bar. After you confirm, it downloads the new version, verifies it (SHA-256), replaces the old one
and offers **“↻ Restart”**. No sudo needed; without internet the check is silently skipped.
To disable: environment variable `DVOPANEL_NO_UPDATE=1`.

## Mouse (Total Commander style)

| Action | Effect |
|---|---|
| Left click | move the cursor |
| Left click on the item already under the cursor | rename (name without extension is selected) |
| Double click | open folder, file or archive |
| Right click (short) | select / deselect |
| Right click + drag | select several items |
| Right click (held ~½ s) | context menu |
| Ctrl+click / Shift+click | selection as in other programs |

## Drag & drop

- **Left-drag** files from one panel to the other (or onto a folder in either list): drop = **copy**,
  hold **Shift** = **move**. The same confirmation as F5/F6 appears. Dragging out of an archive extracts. Esc cancels.
- Dropping files **from Dolphin / Explorer** into a panel copies them there (Windows and KDE X11 sessions;
  on Plasma Wayland the windowing library does not receive drops yet).
- Dragging from Dvopanel **into other programs** is not supported — use F5/F6 or Ctrl+C there.

## Keyboard

Each drive button shows free space and a usage bar (red below 10 % free).

| Key | Action |
|---|---|
| Tab | switch panel |
| ↑ ↓ PgUp PgDn Home End | move |
| Enter | open folder / file / enter archive; a program (ELF or `#!` script) runs directly, and if it is not executable Dvopanel offers to make it executable (asking for the password if you do not own the file) |
| Shift+Enter | open with default app (e.g. an archive in Ark) |
| Backspace | parent folder (and leave archive) |
| Insert / Space, Shift+↑↓ | select |
| Ctrl+A | select all / none |
| **Ctrl+C / Ctrl+X / Ctrl+V** | copy / cut / paste |
| F2 | rename in place (F2 again: whole name → extension → base name) |
| F5 / F6 | copy / move to other panel (from an archive: extract) |
| F7 | new folder |
| F8 or Del / Shift+Del | to trash / permanently |
| F3 / F4 | view / edit a file as text (Ctrl+F find, F3 next, Ctrl+S save; asks for the password for system files) |
| F9 | built-in terminal (show / hide); follows the active panel folder |
| Ctrl+Tab | focus: terminal ⇄ panels (or click) |
| Shift+F9 | external terminal (Konsole / Windows Terminal) in the current folder |
| **type letters, Ctrl+F** | filter by name (`*.jpg` or part of a name), Esc removes it |
| **Alt+F7 / Ctrl+Shift+F** | search by name and content |
| **Ctrl+K** | compare contents of two files |
| **Shift+F2** | compare folders (select differences) |
| **Alt+F5 / Alt+F9** | pack / extract |
| **Ctrl+D** | favorite folders; Ctrl+1…9 jumps to the n-th |
| Ctrl+L | type a path |
| Ctrl+H | hidden files |
| Ctrl+R / Ctrl+U | refresh / swap panels |

If KDE uses Alt+F7 (move window), use Ctrl+Shift+F or the “Search” button.

## Filter

Start typing letters in a panel (or press Ctrl+F) and a filter field appears above the list.
Only items whose name matches stay visible:

- without `*` and `?` — the name contains the text (`photo` finds `holiday-photo-1.jpg`)
- `*` = anything, `?` = one character (`*.jpg`, `rep??.pdf`)
- several patterns separated by `;` (`*.jpg; *.png`)

Case does not matter. Arrow keys return to the list with the filter still on; **Esc** removes it.
The **?** next to the field shows this help.

## Columns

Name, **Ext** (extension), Size, Modified — click a column header to sort, click again to reverse.

## Archives

- **Enter an archive** (Enter): zip, tar, tar.gz, tar.bz2, tar.xz, tar.zst, 7z, rar and single .gz/.xz/.bz2/.zst.
  Browse it like a folder. Selected items are extracted to the other panel with F5 or Ctrl+C/Ctrl+V.
  Enter on a file inside an archive extracts it temporarily and opens it.
- **Pack** (Alt+F5): zip, tar.gz, tar.xz or tar.zst, created in the other panel's folder.
- **Extract** (Alt+F9): selected archives to the other panel, optionally each into its own folder.
- Archives are read-only: you cannot add files into an open archive.
- Password-protected archives are not supported yet.

## Search

The file name accepts patterns separated by `;` (e.g. `*.rs; *.toml`). If you enter text, file contents are searched
too (files up to 256 MB). “Show in panel” puts the results into the panel as a list, so you can copy, delete
and compare them.

## Compare

- **Ctrl+K**: cursor on a file in the left and the right panel (or exactly two selected files in one panel).
  Text is shown side by side, line by line, with changes highlighted. F8 / Shift+F8 jump between differences.
  For binary files you get whether they are identical and where the first difference is. Works with files inside archives.
- **Shift+F2**: selects files that exist on one side only, or are newer/different.

## Administrator rights

When you lack write permission (e.g. `/usr/local/bin`), the program asks and shows the exact command.
The password is requested by KDE (pkexec), or, without pkexec, by a sudo dialog in the program. It is never stored.
This also works for extracting and packing: the work is done in a temporary folder, then copied as root.

## Clipboard and other programs

Ctrl+C puts file paths on the system clipboard as text. Ctrl+V in Dvopanel accepts paths and
`file://` URLs from other programs. Pasting directly into Dolphin (as files) is not supported.

Settings (paths, theme, language, favorites) are stored in `~/.config/dvopanel/state`.

## Releasing a new version (development)

1. Change `version` in `Cargo.toml` (e.g. `0.4.0`), commit and push to `main`.
2. GitHub Actions notices the new version, builds the program, creates the tag and publishes a Release (5–10 minutes).
3. All installed copies of Dvopanel will offer the update.

Commits that don't change the version publish nothing.

Manual build: `cargo build --release` (Rust: https://rustup.rs), then `sh install.sh --build`.
