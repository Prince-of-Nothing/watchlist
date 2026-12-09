# Watchlist build artifacts

The release builds are the recommended downloads. Debug builds are kept
because they were used for the emulator/sync verification and are easier to
debug.

| File | Platform | Notes | SHA-256 |
| --- | --- | --- | --- |
| `watchlist-android-release.apk` | Android universal | optimized, signed, all four ABIs | `E17652D6B71A71033036557B1FF464E63BF1FE6539D039F36320FA28E385256A` |
| `watchlist-linux-x64` | Linux x64, standalone | optimized, WebKitGTK 4.1, embedded UI | `3FEBAE68AFD13A34DDAD423DF9F4BE8FC248A34209B7448532E3E0EB9D655F98` |
| `watchlist_0.1.0_amd64.deb` | Debian/Ubuntu amd64 | binary + desktop entry + icon | `18AA4662ADF354E890FADE3C46A3AEC6EE08E93968BC8AA9815F840DBDD82C31` |
| `watchlist-0.1.0-1.x86_64.rpm` | Fedora/RHEL x86_64 | binary + desktop entry + icon | `5846DA13930580BCE0F69E60542602630B28A00FE8F9A9B5712EAF068947E381` |
| `watchlist-0.1.0-x86_64.AppImage` | Linux x86_64 portable | runtime-tested with `--appimage-extract-and-run` | `36B838A618AF718839BBFCA962DA54D0105476F43D0FA9332E28A35F5AC872E0` |
| `watchlist-windows-x64-release.exe` | Windows x64, standalone | optimized, embedded assets | `2DA292FE73FB6A0A789D1AD1D2AFBB5B279D5B914B2505BF6496DEF9D5E83D57` |
| `watchlist-windows-x64-release.msi` | Windows x64 installer | optimized, unsigned | `9B6961D577B9A469C7C6FADC48C7CAB9E74968B3E7686ECC8FA567FC81EC1F7E` |
| `watchlist-windows-x64.exe` | Windows x64, standalone | debug, line tables | `D06A64B27090FA8FCE448186BDC58889D87FAC8461F5E4F0F93150D3C815CAEA` |
| `watchlist-windows-x64.msi` | Windows x64 installer | debug, unsigned | `95E2DB31F27ED773DFAC87F7BE60AF3D62EF3F3A5804B7553F5033C99C60AB46` |
| `watchlist-aarch64-debug.apk` | Android arm64-v8a | debug | `97F7E61DC3609C42DC212583361585F848B85643EA493DB783FD71BC87855EF8` |
| `watchlist-x86_64-debug.apk` | Android x86_64 | debug, runtime-tested emulator build | `EF9011C4B0494D73C8A08704B6A2F857A647534AD842664F8605557D5E149966` |

## Install

- **Windows:** the release MSI is the normal install; the standalone release
  exe also runs directly. The WebView2 runtime must be present (Windows 10/11
  usually has it; the MSI can bootstrap it). Both are unsigned, so SmartScreen
  may ask for confirmation.
- **Android:** `adb install -r watchlist-android-release.apk` works on phones
  and emulators (arm64-v8a, armeabi-v7a, x86, x86_64). The app id is
  `app.watchlist`. The debug APKs are single-ABI fallbacks.
- **Linux:** install the `.deb` with `sudo apt install
  ./watchlist_0.1.0_amd64.deb`, or the RPM with `sudo dnf install
  ./watchlist-0.1.0-1.x86_64.rpm`; both pull GTK 3 and WebKitGTK 4.1.
  `watchlist-linux-x64` runs directly. The AppImage needs GTK/WebKitGTK on the
  host (it does not bundle them); on systems without FUSE 2, run it with
  `--appimage-extract-and-run`. Ubuntu 24.04+ is the tested baseline.
- The Android release APK is signed with a local self-signed key; keep that
  keystore if you want to install future builds as updates. The debug APKs are
  larger because they carry debug symbols. The Android vault is app-private, so
  use sync or export to move it.

## Verification

- Core tests: `cargo test -p watchlist-core` → 62/62, exit 0, including server
  auth, pairing lockout, LAN filtering, a 400-entry sync stress test, a
  400-row import stress test, a 100-tombstone batch, delete/restore/trash
  retention, and IMDb/Trakt CSV mapping.
- Frontend: `npm run check` → 0 errors, `npm run build` → success.
- Windows release exe launched from the artifact, loaded embedded assets, and
  saved an entry. The delete → Undo flow ran over WebView2 CDP: the entry
  disappeared from the library, the toast offered Undo, and Undo restored the
  Markdown, rebuilt the index and left `tombstones.json` empty. The Settings
  Trash panel listed deleted entries; Restore returned one and emptied the
  list, and Delete forever purged another. Trash retention with a 7-day setting
  purged a 40-day-old copy at startup while keeping a recent one; changing the
  selector to 30 days persisted. Bulk selection: 4 selected via
  Select all, 2 entries set to Completed in one call, 1 favourited, and 1
  batch-deleted into the trash. Conflict actions: two copies listed; Restore
  version restored one and removed its copy; Delete copy removed the other;
  `../vault.json` was rejected as an invalid name.
- IMDb and Trakt imports ran through the real Imports UI: each previewed and
  imported 2 rows. Titles, kinds, statuses, ratings and tags matched; the Trakt
  episode row collapsed to one show.
- Category filtering ran over the real UI: all 3 entries, Alpha 2, Beta 1.
  Bulk rating then set all 3 entries to 7 in one call.
- Windows debug exe likewise.
- Android API 37 x86_64 emulator install/launch/create/cover/theme/import passed
  with the debug build.
- The signed universal release APK installed cleanly (`adb install` success),
  launched, stayed resumed, and rendered the full library UI in a device
  screenshot. The Android Settings page also rendered the new Recently deleted
  panel. No crash or Rust panic in logcat.
- Release-to-release sync: the Windows release app paired with the Android
  release app through its LAN sync port (six-digit code), then pushed an entry;
  the Windows log reported `0 in · 1 out` and the Android library rendered the
  entry. This was repeated with the rebuilt signed APK after the write-path
  optimization: `Post-optimization Sync` transferred, and Android showed both
  that entry and the earlier `Release Sync Probe`. This exercises the release
  `usesCleartextTraffic` manifest setting and the full HTTP sync path outside
  debug builds.
- Two-device LAN sync passed between the Windows app and Android emulator:
  pairing, pull, push, covers, tombstones.
- Linux x86_64 binary launched under Xvfb with WebKitGTK 4.1, stayed alive for
  the full check, and created the Markdown vault. A captured X11 screenshot
  shows the rendered library UI. The `.deb` installed with `dpkg -i` and the
  installed `/usr/bin/watchlist` launched the same way. The AppImage also
  launched, stayed alive, and created the vault. A startup crash found in that
  test (`documents directory: unknown path` on systems without an XDG Documents
  dir) was fixed before producing these artifacts. The Linux binary is built
  with `--features tauri/custom-protocol`; without it Tauri embeds no frontend.
- The RPM installed on Fedora via `dnf install --nogpgcheck` (exit 0, all
  dependencies resolved), and the installed `/usr/bin/watchlist` launched under
  Xvfb, stayed alive for the full check, and created the Markdown vault. That
  headless test used the WebKit no-GPU flags; a normal Fedora desktop does not.
