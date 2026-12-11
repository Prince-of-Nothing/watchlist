# Watchlist

A personal media library for Android, Windows and Linux. Markdown is the
database: every entry is a readable file, every cover is a JPEG next to it, and
the whole library is a folder you can copy, back up or edit by hand.

This is a standalone Rust app. It is not the old `Lab3` MAUI project; that
folder is left untouched.

## What it does

- **Library** — grid or list, search across titles, tags and notes, filters by
  status/kind/category/favourites/cover, six sort orders, live statistics.
- **Entries** — title, kind (film, series, anime, manga, book, game, music,
  podcast, course or anything custom), category, tags, status, 1–10 rating,
  progress, favourite, source link and notes. Deleting shows an **Undo** action
  that writes the Markdown back with a fresh timestamp and removes the deletion
  tombstone. A local copy also stays in **Settings → Recently deleted** until
  you restore it, empty the trash, or let the optional 7/30/90-day retention
  remove it (default: keep forever). The trash itself is never synced.
- **Bulk actions** — selection mode in grid or list: select all visible entries,
  set their status or rating, mark them favourite, or move the batch to the
  trash in one go. Batched writes rebuild `index.md` once.
- **Covers** — search AniList, MangaDex, Open Library, Google Books, TVMaze,
  iTunes, MusicBrainz/Cover Art Archive and Wikipedia; paste an image URL;
  upload a local file. Images are normalised, thumbnailed and stored inside the
  vault. Automatic lookup only accepts a confident title match.
- **Imports** — AniList username, MyAnimeList XML, Kitsu username, Letterboxd
  CSV, Goodreads CSV, StoryGraph CSV, Trakt CSV, IMDb CSV, generic CSV, generic
  JSON and the old Watchlist Markdown vault. Preview, duplicates, selection and
  cover progress before anything is written.
- **Exports** — CSV, JSON, or a full copy of the Markdown vault.
- **Local sync** — pair two devices on the same network with a six-digit code,
  then sync directly. No account, no cloud, no relay. Covers travel with the
  entries. Deletions are tombstones, and conflicting edits are kept as copies
  under `conflicts/`. The Devices **Conflicts** panel shows each losing version
  and can restore it or delete the copy.
- **Themes** — system/light/dark, AMOLED black and four accents.

## Stack

- Rust workspace: `crates/watchlist-core` (vault, covers, imports, sync) and
  `src-tauri` (commands, embedded HTTP server, discovery).
- Tauri 2 shell with a Svelte 5 + TypeScript UI.
- Markdown vault; no SQLite or database server.
- Embedded `axum` server for pairing and sync; UDP broadcast discovery.

```text
watchlist/
  crates/watchlist-core/       domain, Markdown codec, covers, imports, sync
  src-tauri/                   Tauri shell and commands
  src/                         Svelte UI
  static/fonts/                bundled Fraunces + Inter
```

## Desktop

Prerequisites: Rust (stable, edition 2024), Node 22+ and the Tauri 2
prerequisites for your OS.

- Windows: WebView2 runtime and Microsoft C++ Build Tools.
- Linux: `libwebkit2gtk-4.1-dev`, `build-essential`, `libayatana-appindicator3-dev`,
  `librsvg2-dev`.

```sh
npm install
npm run tauri dev
npm run tauri build
```

The default vault is `Documents/Watchlist` (Windows/Linux). Settings can open
another vault folder; the old folder is never moved or deleted.

A release build produces the recommended Windows installer and standalone exe:

```powershell
npm run tauri build -- --bundles msi --ci
```

Debug builds and their installers are also in `artifacts/`:

```powershell
npm run tauri build -- --debug --bundles msi --ci
```

The MSIs are unsigned; Windows SmartScreen may ask for confirmation. The
standalone exe works without the MSI as long as the WebView2 runtime is
present.

For a portable setup or a test sandbox, set `WATCHLIST_VAULT` to a folder and
`WATCHLIST_CONFIG` to a separate config folder before launching. The app then
leaves the normal settings location alone.

## Android

Install JDK 21, the Android SDK (platform 24+), platform tools, build tools,
command-line tools and an NDK. Then set:

```powershell
$env:JAVA_HOME = "C:\path\to\jdk-21"
$env:ANDROID_HOME = "$env:LOCALAPPDATA\Android\Sdk"
$env:NDK_HOME = "$env:ANDROID_HOME\ndk\<version>"
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
```

The Android project is generated and kept in the tree so the build is
repeatable. The machine must have the Rust targets on the same `cargo`/`rustup`
toolchain that the build uses; if a separate standalone Rust is first on `PATH`,
prepend `%USERPROFILE%\.cargo\bin` as shown below.

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
npm run tauri android init   # first time only
npm run tauri android build -- --debug --target aarch64 --apk --ci
```

The debug APK is
`src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk`.
Debug builds are large because they carry symbols; the workspace trims them to
line tables and the final APK is copied to `artifacts/`.

A release build is smaller. It is signed when `ANDROID_KEYSTORE_PATH`,
`ANDROID_KEYSTORE_PASSWORD` and `ANDROID_KEY_ALIAS` are set; without them the
APK is unsigned and Android will not install it:

```powershell
npm run tauri android build -- --apk --ci
```

GitHub builds are always signed. Without repository secrets each build uses a
one-time key, so installing a newer APK means uninstalling the old app first
(export your library before that). To keep one key across releases, run
`./scripts/setup-android-signing.ps1` once to upload it as repository secrets.

`artifacts/watchlist-android-release.apk` is a signed universal release APK
(arm64-v8a, armeabi-v7a, x86, x86_64) built from this source. The app is
side-loadable.

On Android the vault is app-private. The export buttons write CSV/JSON/Markdown
into the app's private export folder; sync is the recommended way to move a
library between phone and desktop, and the folder is still plain Markdown +
JPEG on disk. A user-visible save/share flow for Android is a future
improvement; the current desktop save location is `Documents/Watchlist Exports`.

## Vault format

```text
Watchlist/
  index.md                     generated overview; safe to regenerate
  entries/<uuid>-<slug>.md     one Markdown file per entry
  covers/ab/<hash>.jpg         normalised cover, content-addressed
  covers/ab/<hash>.t.jpg       thumbnail
  conflicts/                   recoverable local versions from sync conflicts
  .watchlist/
    vault.json                 format version marker
    tombstones.json            deletions, kept for sync
    import-journal.json        only while an import is being written
    trash/<uuid>.md            local copies of deleted entries (never synced)
```

An entry looks like this:

```markdown
---
id: 4f0c2a1e-7a1d-4c39-9b3d-2f6f2f1a8c44
title: The Matrix
kind: film
category: Science fiction
tags: [cyberpunk, rewatch]
status: completed
rating: 9
progress_current: 1
progress_total: 1
favorite: true
cover: covers/a3/a3f19c...e7.jpg
coverSource: https://www.themoviedb.org/movie/603
source: https://www.themoviedb.org/movie/603
created: 2026-12-05T10:30:00.000Z
updated: 2026-12-05T10:31:12.000Z
modifiedBy: 0d6f...device-uuid
---

Watched with friends. Still holds up.
```

Unknown frontmatter keys are preserved when the app rewrites a file. Invalid
files are reported in the vault-issues banner and never deleted automatically.
If you edit a file in another editor, reload from Settings or the library
toolbar; the app stamps the change so it takes part in sync.

## Sync

Both apps must be open on the same Wi-Fi.

1. On device A, open **Devices → Pair a device**. A six-digit code appears for
   two minutes.
2. On device B, choose device A under **On this network**, enter the code, and
   pair. (If discovery is blocked, add A's `host:port` manually.)
3. Use **Sync** on either device. Changes flow both ways; covers, tombstones
   and conflict copies included.

Sync runs while the app is open, on launch and every five minutes if enabled.
There is no background service when the app is closed.

**Security:** sync uses plain HTTP on your local network with a random
per-device token. It is intended for a trusted home network. Do not forward the
sync port on a router. Anyone who can sniff the LAN could read the traffic.
TLS with pinned paired certificates is future work.

## Covers

Search is keyless. Concurrency is limited per provider, and an unavailable
provider never fails the whole search. The full image is downloaded, oriented,
resized to at most 1600 px, encoded as JPEG, and thumbnailed to 480 px. The
SHA-256 hash names the file, so duplicates are automatic and sync can compare
without transferring images twice.

Automatic cover lookup is on by default for new entries but only applies a
result with at least 0.72 normalised title similarity; otherwise it leaves the
cover blank rather than guessing. **Settings → Library → Find missing covers**
uses the same rule and never overwrites a cover you chose.

## Import notes

- **Letterboxd:** the uploaded filename decides watched vs watchlist. Ratings
  are 0.5–5 stars and are stored as 1–10.
- **Goodreads / StoryGraph:** shelf/status and 0–5 star ratings map
  automatically; pages become progress totals.
- **AniList / Kitsu / MAL:** public profile or export; no OAuth.
- **Trakt:** watched rows become completed and list rows planned; ratings map
  1–10 and repeated episode rows collapse to one show row.
- **IMDb:** a `Your Rating` column means the export is ratings (completed); a
  watchlist export without it stays planned. Ratings map 1–10.
- **Generic CSV/JSON:** titles required; common column names for kind, status,
  rating, progress, tags, notes, source and cover are auto-mapped.
- **Old vault:** the old integer ids become UUIDs and are kept as
  `originalId`; local covers are normalised into the new vault when available.
- Imports are journaled. If the app dies mid-import, the next launch removes
  the partial entries instead of leaving half a list.

## Verified

- Rust workspace: 62 tests green (Markdown/codec, covers/providers, imports,
  two-vault HTTP sync with covers/conflicts/tombstones, external edits, server
  auth/input validation, pairing lockout, LAN filtering, a 400-entry sync
  stress test, a 400-row import stress test, and a 100-tombstone batch).
- Desktop UI smoke via the real WebView2 build: create entry, upload cover,
  CSV preview/import, export, search, theme/accent switching, delete with
  tombstone, 6-digit pairing dialog, and the 390 px mobile layout.
- Android API 37 x86_64 emulator: app installs and launches, entry creation,
  cover upload through the custom cover protocol, dark theme, and CSV import.
- Two-device sync over the real UI: the Windows app and the Android emulator
  paired with a six-digit code, then one sync pulled The Matrix to Android,
  pushed Android Sync Test and Emulator Import to Windows, transferred both
  covers, and applied deletion tombstones. The sync log reports the counts.
- The signed Android release APK installed and launched on the API 37 x86_64
  emulator and rendered the library UI. It completed release-to-release syncs
  twice, including once with the rebuilt APK after the write-path optimization:
  the Windows release app paired with a six-digit code, pushed an entry
  (`0 in · 1 out`), and the Android library displayed both synced titles. The
  release manifest carries `usesCleartextTraffic=true`, so pairing works
  outside debug builds. The Windows release exe also launched from
  `artifacts/`, loaded embedded assets, and saved an entry. Its delete flow was
  exercised over WebView2 CDP: the entry disappeared, an Undo action appeared,
  and Undo restored the Markdown and removed the tombstone. The Settings Trash
  panel was exercised too: Restore brought the entry back and emptied the
  trash; Delete forever removed a second deleted copy. Bulk selection was
  exercised with four entries: Select all reported 4, two selected entries were
  set to Completed together, one was favourited, and one batch-deleted entry
  appeared in the trash. Conflict recovery was exercised with two injected
  copies: Restore brought the losing version back and removed its copy, Delete
  copy removed the other, and a `../vault.json` name was rejected. IMDb and
  Trakt CSVs were imported through the UI: ratings/status/kind/tags mapped, and
  Trakt episode rows collapsed to one show. Category filtering was exercised
  (3 entries → 2 Alpha → 1 Beta), and bulk rating set all 3 to 7.
- The Linux x86_64 binary and the installed `.deb` launched under Xvfb with
  WebKitGTK 4.1, stayed running, and created the Markdown vault on a system
  with no XDG Documents folder. A captured X11 screenshot shows the rendered
  library UI. That test earlier exposed and fixed a startup crash (`documents
  directory: unknown path`); the vault falls back to `$HOME`. A later direct
  Cargo build was found to embed no frontend unless
  `--features tauri/custom-protocol` is passed; the shipped Linux artifacts use
  that feature and the embedded asset bundle was verified by name.

The Android emulator test used the x86_64 APK in `artifacts/`; the aarch64 APK
is the one to install on a phone. The emulator needed `adb reverse` only
because its host loopback alias is not reachable through Windows Firewall;
real devices pair over their LAN address or discovery.

## Artifacts

After the builds in this workspace:

```text
artifacts/
  watchlist-android-release.apk       signed universal Android release
  watchlist-linux-x64                 standalone Linux app
  watchlist_0.1.0_amd64.deb           Debian/Ubuntu installer
  watchlist-0.1.0-1.x86_64.rpm        Fedora/RHEL installer
  watchlist-0.1.0-x86_64.AppImage     portable Linux bundle
  watchlist-windows-x64-release.exe   recommended standalone Windows app
  watchlist-windows-x64-release.msi   recommended unsigned installer
  watchlist-windows-x64.exe           debug build
  watchlist-windows-x64.msi           debug installer
  watchlist-aarch64-debug.apk         phone / tablet debug build
  watchlist-x86_64-debug.apk          Android emulator / x86_64 debug build
```

The Linux binary, `.deb` and AppImage were built in Ubuntu 24.04 against
WebKitGTK 4.1 and launched under Xvfb with a real vault. The RPM was installed
on Fedora and the installed binary launched the same way. To rebuild on Linux,
install the Tauri prerequisites and run:

```sh
npm run tauri build
```

Tauri produces `.deb`, AppImage and RPM bundles from that command. The
AppImage does not bundle GTK/WebKitGTK, so they must be installed; on systems
without FUSE 2, run it with `--appimage-extract-and-run`. Supported desktop
baseline: GTK 3 and WebKitGTK 4.1 (Ubuntu 24.04+).

If you build the Rust binary directly instead of using the Tauri CLI, add
`--features tauri/custom-protocol`; without it Tauri compiles in dev mode and
embeds no frontend. `npm run tauri build` enables it automatically.

## Limitations

- Android vault is app-private in v1; export to a visible folder.
- Sync is LAN-only, plain HTTP, and only while the app is open.
- Last-writer-wins, not a CRDT merge. A losing local version is saved under
  `conflicts/` so it is recoverable.
- No iOS, cloud accounts, streaming playback, social features, ISBN scanning or
  paid metadata providers.
- Cover search for games uses Wikipedia because the good game databases need
  API keys. Local upload and URL work for any title.

## Tests

```sh
cargo test --workspace
npm run check
npm run build
```

The core suite covers Markdown round-trips, duplicate ids, vault format
refusal, external edits, image normalisation, provider parsing, imports and
rollback, the total sync ordering, conflict copies, tombstones and a full
two-vault HTTP sync with covers.

## Fonts

Fraunces and Inter are bundled under the SIL Open Font License. See
`static/fonts/`.
