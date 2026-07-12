<p align="center"><img src="docs/icon.png" width="112" alt=""></p>

<h1 align="center">Diskhoji</h1>

<p align="center"><b>See what fills your disk, then get the space back.</b><br>
<a href="https://diskhoji.org">diskhoji.org</a> · <a href="https://github.com/singhpratech/diskhoji/releases/latest">Download</a> · <a href="https://diskhoji.org/#voyage">Play the game</a></p>

<p align="center">
  <img alt="release" src="https://img.shields.io/github/v/release/singhpratech/diskhoji?color=e0a43a&labelColor=0b1a24">
  <img alt="license" src="https://img.shields.io/badge/license-MIT-345aa5?labelColor=0b1a24">
  <img alt="platforms" src="https://img.shields.io/badge/platforms-Linux%20·%20macOS%20·%20Windows-1c8a5c?labelColor=0b1a24">
  <img alt="downloads" src="https://img.shields.io/github/downloads/singhpratech/diskhoji/total?color=e0a43a&labelColor=0b1a24">
</p>

![Diskhoji showing a home folder as a 3D city](docs/shots/app.webp)

Diskhoji turns your files into a 3D city. Big things take up more ground and old things stand taller, so forgotten giants are easy to spot. Click a building to see what it is, then keep it or clear it.

It is one 9 MB native program written in Rust, for Linux, macOS and Windows. No account, no tracking, no ads.

## What it does

**Four views of the same disk**

- **3D**: ground is size, height is age. Switch the height to size if you want the biggest to be tallest. Drag to turn, scroll to zoom.
- **Map**: the same city from above. Every rectangle is a file and its area is its size.
- **Rings**: the current folder at the centre, one folder deeper with every ring.
- **Grid**: one equal square per file, so crowds of small files stay visible.

Colour by kind of file, top folder or age. On a whole-disk scan you can also show free space and space that could not be measured.

**Six lists beside it**

- **Folders**, sorted by size, name, number of files or date
- **File types**, grouped into nine kinds
- **Largest files**
- **Old and large**: big files nobody has changed in a long time
- **Duplicates**: files that are really identical, found by reading them, not by comparing names. One copy is always kept
- **Clean up**: old installers, build output, app caches, large logs and more, each with a note on what happens if you remove it

**Deleting is careful.** Nothing goes without your confirmation, the trash comes first, and *Delete permanently* is a separate button. Totals and charts update at once, with no rescan. The folder you scanned can never be deleted itself.

**The numbers match your disk.** Diskhoji counts the space files really take: linked files once, and compressed, sparse and cloud-only files at what is stored locally. Links are never followed, and other disks mounted inside a folder are left out unless you scan everything together. Folders that refuse to open are listed, not silently skipped, and you can restart with administrator rights to read them.

**It is fast.** Every processor core helps. A home folder with 5.4 million files takes about 10 seconds on a Core i9-13900HK laptop with an SSD, and uses about 700 MB of memory while it is open. The start screen uses about 80 MB.

**And the rest**: search with `*` and `?`, several files at once with Ctrl-click, rescan of a single folder, CSV export, open in terminal, exclude patterns, light and dark.

## Install

**Linux and macOS**

```sh
curl -fsSL https://diskhoji.org/install.sh | sh
```

**Windows**, in PowerShell

```powershell
irm https://diskhoji.org/install.ps1 | iex
```

Or pick a file from [the latest release](https://github.com/singhpratech/diskhoji/releases/latest):

| | File |
|---|---|
| Linux, 64-bit Intel or AMD | `.AppImage` or `.tar.gz` |
| macOS, Apple silicon | `.dmg` |
| Windows, 64-bit | `.msi`, or `.zip` for a portable copy |

**First launch on macOS.** Diskhoji is not notarized by Apple yet, so the first launch is blocked. Go to System Settings, Privacy & Security, and choose **Open Anyway**, or run:

```sh
xattr -dr com.apple.quarantine /Applications/Diskhoji.app
```

**First launch on Windows.** The app is not code-signed yet, so SmartScreen may warn you. Choose **More info**, then **Run anyway**.

**Build it yourself**, for example on an Intel Mac. You need [Rust](https://rustup.rs):

```sh
git clone https://github.com/singhpratech/diskhoji && cd diskhoji
cargo build --release
./target/release/diskhoji
```

## Command line

```
diskhoji [PATH | --all] [--web] [--port N] [--no-open] [--skip-hidden] [--exclude PATTERN]
```

`--all` scans every local disk together. `--web` serves the same app at `127.0.0.1` for your own browser instead of opening a window.

| Key | |
|---|---|
| `1` `2` `3` `4` | 3D, Map, Rings, Grid |
| `↑` `↓` `←` `→` | Move in the list, open and close folders |
| `Enter` / `Backspace` | Go inside / go back up |
| `Delete` | Delete the selection, after asking |
| `Ctrl+F` | Search |
| `Ctrl+C` / `Ctrl+O` | Copy the path / open |
| `F5` | Rescan |
| `Esc` | Close or deselect |

## The Seeker's Voyage

There is a game on board, for while you wait. Sail seven seas under Varuna's moon: leap reefs, ride whales, outrun a ghost fleet and face the leviathan. Earn stars for new sails, then try the endless sea or the new voyage that opens every day. It works offline, and your progress stays on your computer.

`Space`, `↑` or click to leap, and again in the air for a second leap. `↓` or right-click dives. `P` pauses, `R` restarts.

## Privacy

Diskhoji does not go online by itself. If you turn on update checks, or press *Check for updates*, it asks GitHub for the latest version number and sends nothing about you or your files. With `--web` it listens only on your own computer and refuses requests from other websites.

## Name

*Khoji* (खोजी) means seeker. The golden rope in the emblem is the pasha of Varuna, the Vedic lord of the waters, who sees everything and holds it to account.

## License

MIT, see [LICENSE](LICENSE). The Mukta typeface is under the [Open Font License](assets/Mukta-OFL.txt). Sister app: [Kevat](https://kevat.app).
