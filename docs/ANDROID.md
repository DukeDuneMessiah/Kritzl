# Android app

The Android app is a thin host of the shared egui UI from `kritzl-desktop` (see [ARCHITECTURE.md](../ARCHITECTURE.md)):
`kritzl-android/` contains only the launcher (`android_main`, via `android-activity`) and a small Java helper for system
dialogs. All features, rules and drawing come from the same Rust code as on the desktop.

| | |
|---|---|
| Display name | **Kritzl** (beta; "Kritzl Neu" up to v0.8.2) |
| `applicationId` | `ch.kritzel.rust` |
| Version | 2.0.0-beta.N |
| Release tag | `android-rust-v2.0.0-beta.N` |

Settings › About shows the version, the git revision and the core version. Behavior that intentionally
differs on the tablet from the PC is listed in [PLATFORM_DIFFERENCES.md](PLATFORM_DIFFERENCES.md).

## Building

```bash
bash kritzl-android/build-apk.sh          # release build (measurements, beta packages)
FAST=1 bash kritzl-android/build-apk.sh   # profile android-dev, without LTO, incremental about 30 s
KRITZL_APP_ID=ch.kritzel.rust.dev bash kritzl-android/build-apk.sh   # "Kritzl (dev)", next to the released app
```

The APK is built without Gradle (Android SDK/NDK required; javac → d8 → `classes.dex` for the Java helper). The first build
takes long (about two hours on a laptop), incremental builds about six minutes in release. `kritzl-desktop` also checks for
`aarch64-linux-android` and `x86_64-linux-android` with `cargo check`.

## Updates from GitHub Releases

Release tags `vX.Y.Z` set the APK's version name and increasing version code. To install updates over an existing
APK, GitHub Actions must sign every release with the same key. Store the release keystore as
`ANDROID_KEYSTORE_BASE64` in the repository's Actions secrets, with `ANDROID_KEY_ALIAS`,
`ANDROID_KEYSTORE_PASS` and `ANDROID_KEY_PASS`; `kritzl-android/setup-release-signing.sh` creates the key with
`openssl` (PKCS12, no Java needed), asks for the password and stores all four secrets with `gh`, and refuses to replace
a key that is already stored. Keep a private backup of that key. Without those settings,
the APK is signed with a temporary debug key and Android can reject it as an update.

Users switching from an APK signed with a different key should export a backup of their notebooks before uninstalling
the older APK. Android does not accept the new signature in place of the installed one.

## Lifecycle

The activity handles all configuration changes itself (`configChanges` in the manifest, including attaching a keyboard,
language, font size and new system colors after a wallpaper change, `assetsPaths`; this one needs platform
`android-37.0` for building), so it is not recreated for them. When Android destroys the activity anyway, the vendored winit
leaves the event loop (`KRITZL_PATCH`), the app saves, and `android_main` ends the process; the next start is a fresh
process. winit cannot run a second event loop in the same process.

## What works

- egui/wgpu runs on the device (tested on a Lenovo tablet), pressure arrives, pen latency subjectively good.
- **Pen and finger are separated** (palm rejection, the pen switches to drawing): the vendored
  `kritzl-desktop/vendor/winit` (copy of 0.30.13) puts the `MotionEvent` tool type into the upper bits of the touch ID
  (`KRITZL_PATCH`); `pen.rs` evaluates it. Pen buttons, pressure, pen prediction via the shared UI, finger gestures,
  full-screen page overview, page flipping and "new page".
- **Pen input and presentation:** the vendored winit forwards the batched `MotionEvent` history (stylus and hover) and
  each event's nanosecond time to `pen.rs`, so `PenPredictor` receives every intermediate point with its real sample
  interval instead of one point per frame at a fixed 7.5 ms. The Android surface requests `AutoNoVsync` (resolves to
  `Mailbox` on the Mali tablet) with two images. `KritzelActivity` asks for unbuffered pointer dispatch (Android 11+)
  and runs a Choreographer callback chain while frames are requested, stopping it after two idle vsyncs so a resting
  tablet does not wake the Java main thread every refresh (`requestFrame()` restarts it): the patched winit releases at
  most one redraw per display vsync (`platform::android::set_frame_requester` / `frame_granted`), and each frame is
  drawn late in the interval with an adaptive lead from an asymmetric grant-to-present estimate, so it catches the next
  vsync with fresh pen samples (on high-refresh displays the target clamps to an immediate grant instead of skipping a
  frame). The Android surface also enables `retained` partial redraws and `wants_image`, keeping present synchronous on
  `android_main`. `android_main` runs as a single ordinary thread at nice -4, the same bucket as Android's RenderThread
  (`native_latency::boost_ui`). Opt-in frame log: `adb shell settings put global kritzl_frame_log 1` before app start;
  details, measurements, the physical-stylus checklist and Redmi Pad 2 benchmark steps are in
  [PERFORMANCE_RULES.md](stift-latenz/PERFORMANCE_RULES.md).
- **Files:** notebooks live in the app's own folder (`Android/data/ch.kritzel.rust/files/Kritzel`) unless another one is
  chosen in the settings ("Choose folder …", asks for access to all files), exchange via archive or sync. Import through the system file picker (Java helper `kritzl-android/java/ch/kritzel/rust/KritzelActivity.java`);
  `pick_file` and `save_file` (via a cache file plus `commit_save` in `host::write_linked`). "Open PDF …" also accepts
  `.kritzel` archives; the notebook's own ID is kept, an identical ID creates a copy (`import_archive_notebook`). Export via
  the card menu or selection bar "Save as file (.kritzel)" (`start_archive_export`).
- **Sharing:** opening links (`ACTION_VIEW`) and "Seite als Bild teilen" (share page as image, MediaStore + `ACTION_SEND`)
  purely via JNI (`share_bytes`). PDF export: "save as", then open or share.
- **Clipboard:** copying puts text into the system `ClipboardManager` (`dialoge::clipboard_set`), pasting in the notebook reads
  it (`clipboard_text`, `settle_paste_wait`), purely via JNI.
- **Autosave:** the open notebook is saved immediately on focus loss and otherwise after 5 s of inactivity (`App::autosave`,
  also on desktop).
- **Home screen widget "Zuletzt geöffnet":** `RecentWidgetProvider` (Java, no domain logic) shows the last notebooks from
  `widget_recent.json`, which Rust writes in the background (`Library::write_widget_snapshot`, on open and once at start).
  Tapping a row, "+" (new notebook) puts the request into `KritzelActivity`; Rust takes it once via
  `dialoge::take_open_request` (`App::poll_widget_request`, at most every 250 ms). The look (accent color, background,
  number, "+" button) is set in `WidgetConfigActivity` when placing the widget. Updates on `onPause` and on "refresh", no
  periodic wake-up. Two layouts (horizontal strip by default, or list), the folder color of each notebook as a muted
  bar, time since last open on the right. A second widget "Schnelle Notiz" (`QuickNoteWidgetProvider`) opens a new quick
  note with one tap (request `QUICK`); it shares accent and background with the notebook widget.
- **Sync:** upload/download notebooks via `onedrive_host::sync_all` (device code sign-in, `sync_plan`, `sync_state.json`);
  real conflicts are left untouched.

## Open

- Device checks for file picker, save, clipboard and autosave.
- Clipboard images, pasting into text fields from outside, sharing files, on-screen keyboard details, rotation, multi-window,
  "share with covers".
- Pen path: check the pen-to-pixel latency on the device with a physical stylus (ADB injects simulated input only);
  objective frame pacing is in place (Choreographer, two images, opt-in `KRITZL_FRAME` log). Recordings go under
  `trainingsdaten/vergleich/android/` (local-only).
- Sync: PDFs, folders, deletion, snippets, backup, conflict copies, automatic sync.
- Minimum requirement Vulkan/GLES (check a GLES fallback on older tablets); IME/text fields in egui.
