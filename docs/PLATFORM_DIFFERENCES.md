# Behavior of the new Android app ↔ PC (Windows/Linux) and browser

The code is a shared Rust core with one UI (`kritzl-desktop`). Where the **new Android app** (tablet, finger and pen)
intentionally behaves differently from the PC is listed here. In code these are `cfg!(target_os = "android")` branches, each with a
comment mentioning "tablet" or "legacy Android app".

## iOS build preparation (2026-12-14)

The iPad entry point starts the shared UI with winit's UIKit event loop. GitHub Actions checks
the executable for `aarch64-apple-ios`. The manual Codemagic workflow builds the executable
and packages it with `kritzl-ios/Info.plist` as `Kritzl-unsigned.ipa` for device signing.
The app uses its current sandbox's `Documents/Kritzel` for the default notebook storage and
keeps preferences in `Library/Application Support/Kritzel`.

For device testing, Codemagic pins Xcode 26.2 and uses a separate Cargo target directory.
The current winit 0.30 host uses the legacy UIKit lifecycle. Linking it with SDK 27 causes
an immediate launch trap on iPadOS 27 in
`UIApplicationEvaluateRuntimeIssueForNoSceneLifecycleAdoption`.
SDK 26 is a temporary compatibility measure. The host must adopt UIScene before
moving to SDK 27. The packaging log records the executable's SDK with `vtool`.

The patched iOS winit host reports the full UIKit view size as its drawable
inner size. Metal surface creation/resizing and egui input therefore use the
same dimensions in fullscreen and windowed mode. Touch locations are relative
to that view. The previous safe-area-sized surface scaled the drawing relative
to the touch coordinates.

The iOS input adapter queries the legacy UIKit key window's safe-area insets
on each input frame and converts UIKit points using the current egui zoom.
This follows rotation and window resizing, including decreasing insets.
egui-winit's scene-based safe-area query misses the legacy UIKit window.
The adapter reserves the status-bar and home-indicator regions in egui's content
area. The iOS host also gives
the shared app a child Ui bounded and clipped to that content rectangle:
eframe's root Ui spans the full viewport regardless of safe-area insets.
Pointer coordinates stay in the same viewport coordinate system. A headless
egui regression test checks layout bounds across rotation and a moved/resized
window. A second headless test checks visible button hits at different window
sizes and zoom levels. iPad display and touch behavior still require device verification.

The UIKit touch adapter preserves `UITouchType::Pencil` in bit 63 of winit's
touch ID. Kritzl registers those contacts as pen identities before shared
input processing, including pressureless release/cancellation. Finger contacts
keep their type regardless of pressure. Apple Pencil models without pressure
reporting therefore use the same pen classification. A headless test covers
this identity contract. Pressure and drawing latency still require device tests.

For widget interaction, the iOS adapter promotes Pencil contacts to primary
pointer events even when a resting finger owns egui-winit's first-touch pointer.
It suppresses duplicate promoted pointers during Pencil input, cancels an
existing finger press on takeover and uses the Pencil's release position.
The original touch events remain available for shared stroke processing.
Headless tests cover a resting finger, quick repeated taps within one frame,
and cancellation without selecting a tool.

| Topic | Existing hosts | iOS compatibility build | Code |
|---|---|---|---|
| eframe features | Existing GPU, fonts, Wayland, X11 and clipboard features are preserved, including Android's NativeActivity feature | GPU and fonts only; the desktop clipboard's arboard/Wayland dependency is excluded. System clipboard integration still needs an iOS implementation | `kritzl-desktop/Cargo.toml` |
| Desktop tablet drivers | Windows and Linux include octotablet. macOS, Android and browser builds exclude it | Apple Pencil input still needs device verification | `kritzl-desktop/Cargo.toml` |

The iOS compatibility build excludes `rfd`, which has no UIKit backend. Its temporary
`dialoge_ios.rs` adapter logs an unsupported request and returns cancellation for folder selection,
file selection and save dialogs. It never supplies a fake path or reports a successful export.
This is compiler bring-up only: native document selection must replace it before shipping an iOS app.
Desktop, browser and Android dialog implementations are preserved.

The iPad work includes build configuration, startup, file access, drawable geometry
and Pencil event adaptation. Device drawing latency has not been measured.
The latest input fixes still require compilation and device acceptance.

## Rule for new features

**When something new is built or changed on the PC (or in the browser), check whether it needs to be adapted for the new Android
app.** Questions:

1. Does it need mouse, keyboard, right-click, hover, Ctrl shortcuts? Then the tablet gets a touch equivalent (long press, toolbar,
   dialog) or the feature is intentionally dropped there.
2. Is the layout (menu, dialog, bar) like in the **legacy Android app** (`Kritzel/`, archived)? The tablet should resemble the
   legacy app; the PC may have its own style.
3. Are touch targets large enough (at least 48 dp), dialogs readable for touch (`material::dialog`/`material::modal`)?
4. Does the on-screen keyboard cover a text field? Does the back button work (it closes like Esc)?
5. Add the new deviation here (table below) and mention it in the commit. The other way round too: what only the new Android app
   needs is listed here.

The result of the check belongs in the commit message ("Tablet: adapted" or "Tablet: nothing needed, because …").

## Building blocks

| Building block | Purpose |
|---|---|
| `material.rs` | Dialog building blocks in the style of the legacy Android app (`dialog`, `modal`, `title`, `text_field`, `radio_row`, `slider`, `chip`, `buttons`). `modal` replaces `egui::Modal`: legacy style only on the tablet, unchanged on the PC. |
| `theme::key_hint(…)` | Show keyboard shortcuts only on the PC. |
| winit fork `vendor/winit` (`KRITZL_PATCH`) | Tool type (pen/finger), pen buttons, hover and the **back button** (`take_back_pressed`). |

## Deviations (as of 2026-11-10)

### Library

| Topic | PC | New Android app | Code |
|---|---|---|---|
| Home screen widget | none | Widget "Zuletzt geöffnet": last notebooks, tap opens, "+" new notebook, design adjustable | `kritzl-android/java/…/RecentWidgetProvider.java`, `WidgetConfigActivity.java`, `Library::write_widget_snapshot`, `App::poll_widget_request` |
| Select notebook/folder | Right-click menu (rename in the menu), Ctrl-click, text bar at the top | Long press selects; bar at the top with icons (rename, merge, solve tasks, correct, favorite, color, archive, move, duplicate, delete) and one dialog each like the legacy app | `library_select.rs`, `Library::card_with`, `folder_menu` |
| Sort button and menu | Right of the filter chips, before the view button; menu rows 32 points, 200 points wide | Same place; menu rows 44 dp, 240 dp wide; only the arrow when the chips leave no room for the label | `library.rs` (`sort_button`, `sort_choice`), rules in `kritzl-core/src/library_sort.rs` |
| "Neu" button and menu | "Neu" and "Schnelle Notiz" are buttons at the right end of the filter row; in a window narrower than 720 points they float at the bottom right | Floating buttons at the bottom above the gesture bar, 56 dp high; same menu with 48 dp rows | `library.rs` (`floating_button`), `new_menu.rs` |
| Start page without notebooks | Four tiles (notebook, endless notebook, PDF, quick note), below them "Cloud verbinden" and "Vorhandenen Ordner verknüpfen" | Same tiles, two or one beside each other depending on the width. Browser: without the two buttons (no cloud provider) | `library.rs` (`start_page`) |
| Library header | One row: with Kritzl's own window frame it is also the title bar (logo, folder path, tools, window buttons); with the system frame only path and tools | One 64 dp row with path and tools; no logo and no window buttons | `library.rs`, `lib.rs` (`library_is_title_bar`), `title_bar.rs` (`logo`) |
| "Neues Notizbuch" (new notebook) | "Neu › Notizbuch mit Papierseiten" opens the dialog (template, paper color, spacing, format); "Notizbuch nach App-Standard" and the header's "Neues Heft" create immediately | Dialog (name, template picker with paper color and spacing, format), except with the endless notebook preset | `library_notebooks.rs`, `lib.rs` (`Action::NewNote`, `NewNoteChooser`) |
| Template picker (page background, insert page, new notebook) | Preview images 84 pt, color buttons 28 pt | Preview images 104 dp, color buttons 40 dp; dialog 600 dp wide | `paper_picker.rs` (`tile_width`, `swatch`), `editor_media.rs` |
| "+" menu of the page sidebar | Preview images 54 pt, rows 34 pt | Preview images 72 dp, rows 48 dp | `editor_page_templates.rs` (`add_menu_ui`) |
| Quick notes | Context menu (append to notebook, discard) | ⋮ menu on the card (move, append to notebook, delete); when leaving a new note "Schnelle Notiz behalten?" (keep quick note?) | `library.rs` (`quick_menu`), `library_notebooks.rs` (`quick_leave_ui`) |
| Trash notice | "Rechtsklick auf ein Heft …" (right-click a notebook) | "Heft lange drücken …" (long-press a notebook) | `library.rs` |
| "Zuletzt geöffnet" (recently opened) | same | Folder path with color dots below the card (like the legacy app) | `Library::folder_crumbs` |
| Scrolling "recently opened" | The row can be dragged with mouse/finger | Only horizontal swiping moves the row, vertical swiping scrolls the page (like the legacy app) | `library.rs` (swipe detection `recent_swipe`) |
| Back button | – | Closes menu/dialog, selection, trash, search, folder, filter; on the home page quits | `App::on_back`, `Library::back` |

### Editor

| Topic | PC | New Android app | Code |
|---|---|---|---|
| Notebook search: find buttons | 30 px buttons and 40 px rows; Enter / Shift+Enter and F3 step through the hits | 44 dp buttons and 48 dp rows (no keyboard shortcuts) | `editor_search.rs` (`FIND_BUTTON`, `HIT_ROW`) |
| Experiment for independent stroke frames | Under Linux the present thread can reuse the existing UI frame with `KRITZL_INK_REPLAY=1`. | Not connected to the Linux present thread. | `native_wet.rs`, `vendor/egui-wgpu` |
| Paced presentation | Under Linux/Wayland the present thread holds frames back until just before the earliest refresh as soon as the compositor reports VRR (`refresh = 0`). Windows unchanged. | At most one redraw per display vsync: `KritzelActivity` runs Choreographer callbacks on demand (stops after two idle vsyncs, restarts in `requestFrame()`) and releases a grant after an adaptive asymmetric render lead, clamped to an immediate grant on 90/120 Hz+ frames; patched winit holds `RedrawRequested` until then. Surface uses `AutoNoVsync` (resolves to `Mailbox` on the Mali tablet) with two images, synchronous present, `retained` partial redraw and `wants_image`. | `native_latency::vrr`, `vendor/egui-wgpu`, `vendor/winit/.../android/mod.rs`, `KritzelActivity.java`, `lib.rs::run_android` |
| Pen sample history and timing | Native hosts pass history and sample times to `PenPredictor` | Batched `MotionEvent` history (stylus and hover) and nanosecond event times from the patched winit reach the predictor as individual samples; single-pointer moves only, to keep multi-touch order exact | `vendor/winit/.../android/mod.rs`, `pen.rs` (`take_touch_times`, `take_stylus_hover`) |
| Tablet window and input latency | Normal window refresh rate and buffered pointer dispatch | Unbuffered pointer dispatch on Android 11+ and the single `android_main` thread at nice -4 (ordinary scheduling, RenderThread bucket); opt-in `KRITZL_FRAME` log via `settings put global kritzl_frame_log 1` (Android-only, no log when off) | `KritzelActivity.java`, `native_latency.rs::boost_ui`, `native_latency.rs` Android frame log |
| Toolbar | Contains "PDF-Text markieren", "Lieblingsstifte", draw and hold, only the pen, ruler | These buttons are missing (settings or gestures replace them) | `Editor::show_tool` |
| Straighten handwriting | Icon in the selection bar, name as tooltip | Same icon, without a name (see "Tooltips") | `editor_sel_bar.rs` |
| Hold progress ring and "Handschrift behalten" chip | Ring around the pen tip after 150 ms rest, only if the stroke would become a shape (switch `holdAnimation`; also the pen wheel ring), small chip (34 pt) above the page bottom for 4 s | Same behaviour, chip 48 dp tall (`cfg!(target_os = "android")`); the Android app keeps the fixed 380 ms until it adopts `holdDelay` | `editor_shape_hold.rs` |
| Show angle annotation after lift-off | A button at the corner stays for 2 s, with a 34 pt target | Same pen and touch interaction, with a 48 dp target | `editor_shape_hold.rs`, `widgets::button` |
| Highlight PDF text | Tool, drag with mouse/pen | Long press with the finger highlights (line/word), two handles adjust the length, release copies | `editor_pdf_select.rs`, `editor_pointer.rs` (`tick_press_hold`) |
| Header bar | PDF icon "Teilen und exportieren" (share and export), dot after the title for unsaved changes | No PDF icon (export in the ⋮ menu), no flip/scroll icon, **image icon present** (like the legacy app), no dot after the title | `editor.rs` |
| Title and page indicator | Display only | Tapping the title = "Heft umbenennen" (rename notebook), tapping "page x of y" = "Zu Seite springen" (go to page) | `editor.rs` (`top_bar`), `editor_header_dialogs.rs` |
| Menu on the page | Shortcuts (Ctrl+V …) visible | Without shortcuts | `theme::key_hint` |
| Hint texts | "Strg+C", "Rechtsklick" | Touch wording | `editor_pdf_select.rs`, `editor_quick_clip.rs` |
| Second notebook, page overview | Side by side; the page overview fills the window (since 2026-11-24) | Overlay; the page overview full screen | `editor_split.rs`, `editor_media.rs` |
| Reading view of the window alongside (2026-12-11) | Button "Leseansicht" in its header bar: scroll continuously, lock zoom, up and down only, show on the left | Same four options, behind "⋯" in the small floating bar of the second notebook. Not checked on a device | `editor_split.rs` |
| Background of a clip (2026-11-11) | Checkerboard button in the selection bar, right-click menu; when greyed out the tooltip gives the reason | Button and long press; when greyed out it stays tappable and gives the reason as a message (no hover). Otherwise the same; background removal on the background thread like on the PC | `editor_sel_bar.rs` (`clip_background_button`), `editor_clip_bg.rs` |

### Dialogs and settings

| Topic | PC | New Android app | Code |
|---|---|---|---|
| Dialogs | egui windows, centered | `material::modal`: surface, rounding 28, large font, tonal buttons; **anchored at the top while a text field expects input** (on-screen keyboard); a dialog too tall for the room above the keyboard moves up until its text field is visible | `material.rs`, `screen_keyboard.rs` |
| On-screen keyboard | None (`covered` is 0) | `KritzelActivity` reports its height, `screen_keyboard.rs` reserves it as a safe-area inset: `content_rect` ends at the keyboard, `viewport_rect` stays the whole window (use that one for textures of window size). Dialogs, popups, settings and notes stay above it; the canvas only moves the page when the caret would be covered (`keep_caret_visible`). Give a dialog field its focus with `screen_keyboard::focus_on_open`, never with `request_focus` in every frame: that restarts the input and the keyboard blinks. Patched winit closes the keyboard 120 ms late, so a change of field does not close it | `screen_keyboard.rs`, `KritzelActivity.java`, `vendor/winit/.../android/mod.rs` |
| Comment sheet | Additionally "cancel" and "move" below the sheet | Only a header (undo, trash, done) like the legacy Android app; moving via lasso | `editor_comments.rs` |
| Lock on locked objects | Appears at the top right on hover or selection; switch "always show" (default off) | Additionally always, very faint (35 %), when the setting "Schloss an gesperrten Objekten immer zeigen" (always show lock on locked objects, `lockBadge`) applies; fully visible when selected. Default on for the tablet, off on the PC; the switch exists in both apps | `editor_pointer.rs`, `settings_ui.rs` |
| Release update hint | Click opens the GitHub release in the browser | Same link with 48 dp touch targets. Android handles APK installation. | `release_update.rs` |
| Settings | Content at most 780 wide, navigation with icons | Full screen, content across the full width, navigation without icons, 48 dp rows | `settings_ui.rs` |
| File choice | System dialog | Decision 2026-11-10 (option A), still the default: notebooks stay in the app's own folder `Android/data/ch.kritzel.rust/files/Kritzel` (like the legacy Android app in `filesDir`). **Import** (`pick_file`, e.g. PDF/image/table) via the system file picker (SAF, Java helper `kritzl-android/java`, copy in the app cache `import/`). "Choose folder" (since v0.8.3, GitHub #9) opens the system folder picker for the notebook folder, linked subjects and folder imports. Kritzl works with plain paths, so another folder needs "access to all files" (`MANAGE_EXTERNAL_STORAGE`, up to Android 10 the storage permission): it is asked for only when a folder is chosen, and without it everything stays in the app folder. The chosen tree is turned into a path (`dialoge::tree_path`, internal storage and SD card; cloud providers have no path and are refused with a message). Notebooks are not moved; "App-Ordner" in the settings leads back. If the access is taken away later, Kritzl starts with the app folder and says so. The Java part (refuse, allow, choose, cancel, write a file) was tried in the emulator with Android 17; the whole app was not tried on a device. **Save as** (`save_file`, ACTION_CREATE_DOCUMENT): Rust writes into the app cache `export/`, `host::write_linked` then copies to the chosen location (`commit_save`); applies to PDF export and "new table". A linked table created this way points to the cache copy and writes to the chosen location again on changes as long as the app runs (after a restart the mapping is gone). **Links** (http/https/mailto, `host::open_url`) open via `ACTION_VIEW`, purely via JNI from Rust (`dialoge::view_url`; before, Android fell into the `xdg-open` branch). **Save notebook as `.kritzel`** (selection bar, one notebook): "save as" like the PDF export, the file goes to the chosen address. **"Seite als Bild teilen"** (share page as image; instead of the clipboard): the PNG is created via `MediaStore.Downloads` (`Download/Kritzel/`, from Android 10) and handed to the share menu via `ACTION_SEND`, purely via JNI from Rust (`dialoge::share_bytes`, without FileProvider/Java). The file stays in Downloads. Not checked on the device. **PDF export:** "PDF nach dem Export öffnen" (open PDF after export) opens the saved PDF via `ACTION_VIEW` at the chosen target address (`dialoge::view_saved`); additional switch "PDF danach teilen" (share PDF afterwards; only the new Android app, only this export) opens the share menu (`share_saved`). Both via the address from "save as" (Java accessor `savedUri`), without MediaStore. Not checked on the device. | `dialoge.rs` |
| "PDF öffnen" (library) | Several files at once, the dialog starts in the folder of the last choice | One file per choice (the SAF helper does not support multi-selection yet) | `library_notebooks.rs`, `dialoge.rs::pick_files` |
| Scribble-to-erase sensitivity | Four choices under Writing and erasing | Same choices, with 48 dp touch targets | `settings_ui.rs` |
| Frame presentation (vsync) | Setting "Bildwechsel" under writing and erasing (applies after restart) | Hidden, Android chooses itself | `settings_ui.rs`, `lib.rs::run_native` |
| New comment: keyboard | The text field takes the keyboard at once; Enter saves, Shift+Enter makes a new line | No automatic focus: the on-screen keyboard would cover the sheet one writes on by hand; a tap on the field opens it | `editor_comments.rs` |
| Moving a comment mark | Drag with mouse or pen | Drag with finger or pen; "Kommentieren" (comment) via PDF highlight after a long press | `editor_comments.rs` |
| Custom palettes, import/export | Save dialog / file dialog | Import/export via the system file picker (SAF); colors are changed and deleted on both with the same buttons (no × on the dots) | `settings_ui.rs` (`palette_section`) |
| Autosave | In the background after 5 s without input, focus loss also in the background | Like the PC, focus loss saves directly (the app can end in the background without `on_exit`) | `lib.rs::autosave`, `Editor::save_in_background` |
| Recently opened | Notebooks opened by the legacy Android app or this PC | All platforms: the new app remembers opened notebooks in `recent.json` next to the configuration (not in the notebook, no new change state for sync). Before, nothing that was only opened in the new app appeared there. | `library.rs` |
| Pasting into text fields | Ctrl+V | The on-screen keyboard does not deliver paste to the app. In the dialog text fields (`material::text_field`: name, folder, OneDrive client ID) there is a "Einfügen" (paste) button next to them: it reads the system clipboard and gives the field an `Event::Paste` (`App::raw_input_hook`). Other fields (search, link, text in the notebook) do not have this yet. | `material.rs`, `lib.rs` |
| Typing umlauts, accents, emoji | The window system delivers the text with the key event | The on-screen keyboard sends such characters (and whole words) as an `ACTION_MULTIPLE` event whose text the native layer cannot read: patched winit reports it as unhandled, `KritzelActivity.dispatchKeyEvent` keeps the text, the UI fetches it over the next frames and passes it on as `Event::Text`. Not checked on the device. | `KritzelActivity.java`, `dialoge.rs`, `lib.rs` (`android_typed_text`), `vendor/winit` |
| New menu (2026-12-11) | One menu everywhere (library, `+` of the tabs, subject menu, section navigation): infinite canvas, pages, template, Markdown note, quick note, then open and import. A click on the `+` creates the default; right click, two-finger tap or resting the pointer for 0.65 s opens the menu | Same menu with 48 dp rows, opened by a long press on the `+`. No entry for templates, because "Notizbuch mit Seiten" opens the dialog with them in the library | `new_menu.rs` |
| Nextcloud | The Nextcloud client is detected (state per notebook, files on demand, conflict files, sharing); Nextcloud storage locations possible | No Nextcloud client: subjects from the Nextcloud only as a **Nextcloud storage location** (local copy in the app data, sync by Kritzl). Sign-in opens the browser via `dialoge::view_url`; polling continues even if Android briefly blocks the network for the app in the background. Not checked on the device. | `nextcloud_client_host.rs` (`cfg` without Android), `nextcloud_ablage.rs` |
| Change view (history, conflict compare) | "Verlauf"/"Ansehen" shows a Git version with its changes marked on the pages; "Im Heft vergleichen …" for conflict copies | Not offered (no Git); conflict copies are resolved with a tap on the warning sign ("Konflikt lösen": merge, keep one, keep both), as on the PC but without comparing | `versions_ui.rs`, `editor_changes.rs` (`cfg` without Android and browser) |
| Git storage location | A notebook folder inside a Git working tree is committed, pulled, merged (notebooks element by element) and pushed with the system `git`; clone dialog in the settings | Not offered: Android has no `git` program (a later `gitoxide` port in Rust is the candidate) | `git_ablage.rs`, `git_ui.rs` (`cfg` without Android and browser) |
| Clipboard | System clipboard via egui | Text via `ClipboardManager` via JNI (`dialoge.rs`): copying writes at the end of the frame, pasting in the notebook (menu, bar, pen button) reads it; Kritzl selections travel as tagged text. Copied images (also a frame clip that is a picture) go through the app's own content provider (`ClipImageProvider.java`), written in the background. Pasting into text fields from outside is missing. Not checked on the device. | `editor_clipboard.rs`, `lib.rs` |
| Markdown notes (`.md`) | Page with writing and reading side by side from 720 pt on, below that one of the two. "Markdown öffnen …" and files dropped on the window edit the file where it is | Same page with 48 dp buttons. The system picker only hands out a copy, so a picked file is copied into the library (the browser does the same) | `markdown.rs`, `markdown_app.rs` |
| Writing in the rendered note (view "Schreiben", 2026-12-14) | Click into a block to write in it; arrow keys move between blocks, Tab between table cells; right click on a cell for its row and column menu; Shift+arrows, Shift+click or a drag over several blocks selects them | Tap into a block to write in it (on-screen keyboard); there are no arrow keys, so a tap moves to another block; a long press on a cell opens its menu; dragging from block to block selects blocks. "Beides" stays hidden below 720 pt | `markdown_write.rs`, `markdown_view.rs` |
| Slash menu in Markdown (2026-12-14) | `/` opens the block menu at the cursor; arrow keys, Enter/Tab and Escape, or a click | Same menu with 44 dp rows, a tap takes the entry; placed above the line when there is no room below | `markdown.rs` (`SlashMenu`), `editor_pointer.rs` (`menu_row_marked`) |
| Markdown cards in a notebook | Search by title across the current library or within one subject. Library notes are linked. Choosing or dropping a file from the device adds an independent copy | Same choices through the tablet dialog and system file picker, with 48 dp result rows. Writing on a card happens on the page with 48 dp buttons in two rows below 1080 pt | `editor_note_card.rs` |
| Empty canvas context menu | Right-click to show text, comments, dates and tasks. Media and table/chart actions are in side menus | Open by long press; tap the side menu rows. Targets are 48 dp. Screen clip is desktop only | `editor_pointer.rs` |
| Tooltips | Buttons show a tooltip on hover | No hover tooltips at all (`tooltip_delay` infinite): a tap leaves the pointer resting on the button and its tooltip covered the tools beside it (GitHub #2). Labels under the icons name the tools instead | `theme.rs`, `editor.rs`, `editor_ribbon.rs`, `notebook_tabs.rs` |
| Resting palm while writing | Touch contacts overlapping a pen stroke are ignored through their release; a contact that landed before the pen came close puts the view back (no page flip) | Also reject touch contacts that begin immediately after the stylus, and keep them blocked until all contacts have lifted. Open: Android's own palm verdict (`FLAG_CANCELED`, `TOOL_TYPE_PALM`) is not read by the patched winit yet | `editor.rs`, `editor_input.rs`, `vendor/winit` |
| Pills of a solution notebook ("Aufgabe hinzufügen", "Aufgaben einblenden", 2026-12-29) | As high as their text (about 40 pt) | At least 48 dp high. Not checked on a device | `editor_task_picker.rs` (`task_pills`) |
| Simplified layout (2026-12-28) | Layout tile under Settings › Darstellung › Anordnung, based on the Ribbon view with its own setting (`simplifiedPens`): shared header; tabs, side list and place of the sections are separate settings (since v0.8.4); essentials in a compact floating bar, overflow behind "⋯" | Same layout in both hosts; header actions keep 48 dp targets (including the notebook button) without hover tooltips; same shared bar and menu helpers; icons snap to the pixel grid | `kritzl-core/src/settings.rs` (`simplifiedUi`, `simplifiedPens`), `notebook_tabs.rs`, `editor_ribbon.rs`, `settings_ui.rs`, `settings_preview.rs` |
| Switching notebooks (v0.8.4) | Tabs of opened notebooks, tabs of the folder, side list or only the name | No tabs of opened notebooks yet (also in the browser): the answer is not offered, a synced setting shows only the name | `setup.rs` (`switching_answers`) |
| Title bar over the first-run guide (v0.8.4) | Kritzl's title bar stays above the guide: move, minimize, enlarge, close | None, Android and the browser have no window frame | `title_bar.rs` (`bar_over_dialog`) |
| Header with a single subject (v0.8.4) | The logo with "Kritzl" leads to the library, no folder name | Same, at least 48 dp wide and without tooltip | `notebook_tabs.rs` (`several_subjects`, `head_row`), `title_bar.rs` (`logo`) |
| First-run guide pictures (v0.8.4) | Answers beside one large picture; pointing at an answer shows it | Picture above the answers in a narrow window; a tap chooses and shows | `setup_pictures.rs` |
| PDF alongside toolbar | In the pane header | Floats over the pane while editing. It is hidden behind full-screen Settings. | `editor_split.rs`, `settings_ui.rs` |
| PDF thumbnail sidebar | Drag the right edge to resize the docked list. Zoom, fit and page controls sit below the list. | The same layout with a 48 dp drag handle and 48 dp footer buttons. Narrow panes leave more room for the PDF and keep the controls on the canvas. | `editor_zoom.rs`, `editor.rs` |
| Side of the favorites bar (classic view, 2026-12) | Settings › Lieblingsstifte (Links / Rechts / Unten) and the view menu "Stifte links / rechts / unten" | Only in the settings (the view menu has no side choice, and the bar cannot be hidden). Same bar, 60 dp wide column or 66 dp high row, so the 48 dp touch targets stay. Not checked on a device | `editor.rs` (`fav_side`, `set_fav_side`), `settings_ui.rs`, `kritzl-core/src/toolbar.rs` (`FavSide`) |
| Search settings | Search by setting name and description across all groups, then jump straight to the group | Same search with touch-size results and the system keyboard | `settings_search.rs` |
| Notebook navigation | Optional side-by-side section tree and page list in Ribbon view, above the canvas in narrow windows. The header starts with the toggle, undo, redo and the sections; the subject picker sits on top of the tree | Same responsive layout with 48 dp rows, 48 dp header buttons (undo, redo, toggle) without hover tips and long press for page actions. The rename dialog opens the keyboard when the field is tapped | `notebook_navigation.rs` |
| Sections sidebar: menus and sorting (2026-12-11, updated 2026-12-16) | Right click on a notebook, group, page or the free space opens its menu; notebooks and pages are sorted by dragging (pages dropped onto the middle of a row nest as subpages), or via the menu; double-clicking a row renames inline without single-click delay; column widths are resizable by dragging the dividers; split "Seite hinzufügen \| ▾" button picks page kind (right click or `▾`) | Long press opens the menus; a finger drag scrolls the list, so sorting and subpage indent/outdent are only in the menus; no double-click rename or drag-resize dividers; split "Seite hinzufügen \| ▾" button uses 48 dp touch targets without hover tips | `notebook_navigation.rs` |
| Page sidebar (classic view) | Plus, overview, page menu "⋯", collapse, up, down; Ctrl/Shift+click select pages, right-click opens the page menu for the selection (`editor_page_panel.rs`) | "+", page menu "⋯" and "collapse" (wish 2026-11-11); holding a preview opens the page menu, "Auswählen" there switches to tapping to select | `editor.rs` (`strip`, `cfg!(target_os = "android")`) |
| Hovering pen | A hovering stylus gets the ring (`PenInput::hover_pos`); the tool icon is off by default (switch `hoverToolIcon`, "Werkzeugsymbol an der Stiftspitze"); a mouse keeps its pointer. With `hoverDot` off no cursor dot is drawn over the page | Hover does not arrive as a pointer: the eraser circle and a small tool icon with a ring in stroke width follow `pen_hover`; the patched winit requests a frame on every hover event for this. Switch `hoverToolIcon`, on by default on the tablet. Unchecked whether every device delivers hover events. | `editor.rs` (`paint_hover_marker`), `vendor/winit/.../android/mod.rs` |
| Share pen looks | System save dialog and file picker | Via the same dialogs (`dialoge.rs`) as the palette; not checked on the device. | `settings_ui.rs` |

### Not yet adapted for the tablet (known)

Quick notes (menu per card), menu ⋮ (select pages, go to page, share), color palettes, diagram details, snippet categories,
handwriting recognition, OneDrive indicators.

### Addenda 2026-11-12 (bug list)

| Topic | PC | New Android app | Code |
|---|---|---|---|
| Holding the pen still for a long time | With a writing pen it is a thick dot, no menu; right-click remains | Same: with a writing pen no hold menu (with lasso, text, hand a long hold opens the menu) | `editor_input.rs` (`begin_press_hold`) |
| Pen wheel or lasso (setting "Stift ruhig halten", nothing by default) | Resting the writing pen on one spot opens a ring of the favorite pens around the tip; slide and lift to choose, lift in the middle cancels. With "Lasso" the pen becomes the lasso and comes back once nothing is selected; both share the hold time | Same; segments are 48 dp and the ring is larger; the pen must report its position while hovering/dragging (tool type from the patched winit) | `editor_pen_wheel.rs` |
| Favorites column | Dragging scrolls the list (mouse wheel too); reorder: first hold still for about 0.4 s, then drag away; holding longer opens the menu (edit …) | Same | `editor.rs` (`favorites`, `FAV_LIFT_S`) |
| Image from the system clipboard | egui delivers images (`PasteImage`) | Via JNI: `ClipboardManager` → URI → `ContentResolver.openInputStream` (only entries with an image type, at most 40 MB) | `dialoge.rs` (`clipboard_image`), `editor_clipboard.rs` |
| Icons of the pen bar, plus/arrow of the page sidebar | Larger (34 px or 26 px) | Same | `editor.rs` |
| Math mode functions | Right-click on "Mathe" opens the menu (fraction bars, roots, double underline individually on/off) | Long press on "Mathe"; same menu | `editor_math.rs` (`math_menu_items`) |
| Snippets | Enlarge: whole screen as a grid | Same | `editor_blocks.rs` (`expanded`) |
| Screenshots on paste (2026-12-29) | The system copies them, normal paste | Lenovo's clip tool only saves to `Pictures/Screenshots`. With the setting "Neuesten Screenshot einfügen" (off by default, asks for `READ_MEDIA_IMAGES`) paste takes the newest one if it is newer than the clipboard and the app's own copy and at most ten minutes old. With access to selected photos only, new screenshots are not found | `dialoge.rs` (`newest_screenshot`), `KritzelActivity.java`, `editor_clipboard.rs` |
| Pasting without a hovering pen | Paste into the page center | Nothing is pasted, only a hint ("Stift über die gewünschte Stelle halten", hold the pen over the desired spot); with the menu or a hovering pen at that spot | `editor_clipboard.rs` (`settle_paste_wait`) |

### Addendum 2026-11-16

| Topic | PC and browser | New Android app | Code |
|---|---|---|---|
| Links in PDFs and text boxes | Mouse shows a hand over links where it does not draw; click, finger tap or hand tool follow a link; menu rows 30 pt; Esc closes the menu | Finger tap follows a link; menu rows and the "Zurück" chip 48 dp; the back button closes the menu (`Editor::back_pending`) | `editor_links.rs` (`cfg!(target_os = "android")`) |
| Title bar and classic tabs | Own title bar with tabs and window buttons, the Kritzl logo only in the library and classic view, the name only where no library or tabs are shown (`title_bar.rs`); classic view with tabs of the opened notebooks (`classic_tabs.rs`); "Systemrahmen verwenden" for the system frame | No window frame: no title bar, no window buttons; the classic view has no tabs yet (tablet layout to be adapted). Browser: like the tablet for now | `title_bar.rs` (`custom_frame`), `classic_tabs.rs` (`classic_tab_row`) |
| Import from other apps ("Andere Dateitypen importieren") | Side menu that opens on hover or a click: OneNote, "PDF-Ordner importieren", the formats of the core registry (Xournal++, Excalidraw, InkML, Goodnotes) and the planned ones greyed out ("Kommt bald") | The same side menu, opened by a tap (48 dp rows; the menu no longer grows by unfolding in place, user wish 2026-12-15); "PDF-Ordner importieren" since v0.8.3 (folder picker, see "File choice"); planned formats drawn faded | `library.rs` (`OtherImport`, `PLANNED`, `fab_row`, `fab_row_off`) |
| PNG in "Exportieren als …" | One picture per page from the app's renderer, numbered beside the chosen file. Browser: not offered (no off-screen rendering yet) | Only the first page is saved (the system's save dialog grants one file; noted) | `export_as_dialog.rs` (`HAS_PNG`), `pdf_export.rs` (`write_pngs`) |
| Files referenced by an import (Xournal++ background PDF) and files written beside an export ("Exportieren als …", `<file>.xopp.bg.pdf`, further SVG pages) | PC: read from the referenced path or beside the imported file; written beside the exported file. Browser: not read (no paths; the import notes the missing PDF); exported as extra downloads | The system file picker grants exactly one file: referenced files are not found (noted), extra files of an export are not written (noted) | `library_notebooks.rs` (`DiskCompanions`), `lib.rs` (`export_to_disk`) |
| "Neue PDFs automatisch übernehmen" (per linked subject) | PC: every linked folder, e.g. one the OneDrive or Nextcloud client keeps in sync. Browser: not available (no linked subjects) | No local folder of a sync client: the subject is linked with "Aus OneDrive …" or "Aus der Nextcloud …" (also possible on the PC). Its local copy brings the PDFs; the active subject looks into the cloud every minute while the library is open, and PDFs wait until all notebooks have arrived | `pdf_inbox.rs`, `locations_ui.rs`, `nextcloud_ablage.rs`, `folder_cloud.rs` |
| Library folder linked with a folder ("Mit OneDrive-Ordner verknüpfen …") | In the context menu of the folder; also a folder on this device, e.g. one the OneDrive client keeps in sync. Browser: not available | The cloud icon in the selection bar after a long press on the folder. Only folders in OneDrive or the Nextcloud: the tablet has no sync client | `folder_links.rs`, `library_select.rs`, `locations_ui.rs` |
| Subject directly in OneDrive | Possible; the folder picker suggests the local folder when the OneDrive client already has it (Windows) | The only way to a OneDrive folder outside `Kritzel/`. Signs in with a code in the browser and needs the application ID, like the sync of the Kritzl folder | `folder_cloud.rs`, `onedrive_ui.rs` |
| Import OneNote, Goodnotes, PDF folder (same dialog; "PDF-Ordner importieren" not in the browser) | PC: choose sections (Goodnotes: notebooks) or whole folders, also by dragging in; target a subject's library or "Als Dateien in einen Ordner" (as files into a folder); import on a background thread. Browser: only single files (no folders), the import runs in the foreground. | One file per choice for "Abschnitte wählen" / "Notizbücher wählen"; whole folders and "Als Dateien in einen Ordner" through the folder picker since v0.8.3; dialog via `material::modal` with large targets, the back button closes it. | `folder_import.rs` (`cfg!(any(target_arch = "wasm32", target_os = "android"))`) |

### Addendum 2026-11-14

| Topic | PC and browser | New Android app | Code |
|---|---|---|---|
| Star of the favorites bar (pen sets) | Click opens the sets menu, right-click switches to the next set | Tapping switches to the next set as before, long press opens the menu; rows 48 dp high | `editor.rs` (`favorites`), `editor_pen_sets.rs` |
| Actions on the right of the classic header bar | 38 dp per action, additionally share and flip/scroll; settings right before ⋮; second notebook and presentation in the view menu, the ⋮ menu has no share or flip/scroll entries (2026-12-12) | 48 dp per action; share (PDF, page as image) and flip/scroll in the ⋮ menu. Settings have their own button again since 2026-11-24; page settings are in the page sidebar; second notebook and presentation in the view menu. | `editor.rs` (`top_bar`, `step`) |
| Configure the header bar (classic view) | Right-click on a tool or dragging between the row and the expanded part | Long press or dragging with finger/pen; otherwise the same (floating bars, one row, setting `toolbarMore`). | `editor.rs` (`rail`, `tool_drag_ui`) |
| OneNote notebook management | Compact list with ⋯. Manage tabs via right-click or via ⋯ on the active tab. | Same list. Tabs via long press or via ⋯, trash via buttons. The classic library remains authoritative for the legacy Android app. | `notebook_tabs.rs`, `library.rs` |
| Order of linked subjects | Only under "Fächer verwalten …" (manage subjects): move via drag handles or "Nach oben"/"Nach unten" (up/down). The subject menu of the header bar has been a compact list without handles since 2026-11-16. | Same interaction with 48 dp targets; 48 dp rows in the header bar menu. | `locations_ui.rs`, `notebook_tabs.rs` (`fach_row`) |

### Addendum 2026-11-19

| Topic | PC and browser | New Android app | Code |
|---|---|---|---|
| Full view (OneNote view, Seite › view on the right) | Hides header bar and ribbon, the window goes full screen; Esc or the icon in the floating bar ends it and restores the window | Same floating bar, no window switch (the app is already full screen); the back button ends it like Esc | `editor_ribbon.rs` (`full_view_bar`), `lib.rs` (`set_full_view`) |
| Screen clip from another program | Linux: Kritzl minimizes itself, the desktop's screenshot tool draws the frame (Spectacle, GNOME Screenshot, grim+slurp, maim). Windows: Kritzl takes the screenshot itself with its own windows excluded from the capture and draws the frame in its own window; the clip goes straight into the notebook (Snipping Tool only as fallback); Ctrl+Alt+K from every program and Wacom side buttons while another program is in front. On both, the clip keeps its size on screen and its background is switchable. `kritzl-desktop --bildschirmausschnitt` and the pen button action "Bildschirmausschnitt" trigger it from any app. Browser: only a hint (no screen access) | Not available (no access to other apps' screens); the command explains how to paste a system screenshot instead | `screen_clip.rs`, `pen_actions.rs` |
| Selecting PDF text | The mouse with a pen selects PDF text directly (setting "Maus markiert PDF-Text"); the pen keeps writing | Unchanged: long press with the finger selects a word, or the tool "Text markieren" | `editor_pdf_select.rs` (`begin_pdf_text_mouse`) |
| Output frames (print preview of the endless canvas) | Frame edge, number, "×" and corners with about 9 pt grip | Grips twice as large for the finger | `editor_print_frames.rs` (`frame_grip_at`) |
| Canvas and object menu | Only as wide as the longest entry; paste, undo, redo and select all as an icon row with the shortcut in the tooltip | Same layout; no keyboard shortcuts | `editor_pointer.rs` (`quick_row`, `menu_width`) |
| Previews in the settings | Picture tiles for color scheme, layout, page view and endless canvas; animated previews play once and loop while the pointer rests on them, a click plays them again | Same tiles (large enough to tap); a tap plays a preview again (no hover) | `settings_preview.rs` |
| Reordering notebook tabs | Press a tab with mouse or pen and drag it; a marker shows the new place | Same with the finger (the header bar does not scroll, so dragging starts directly) | `notebook_tabs.rs` (`tab_drag`) |
| Language | Automatic from LANG (Linux) or the user locale (Windows), switchable in the settings; a system language without a catalog gets English; not set ("C") means German | Automatic from the system or per-app language (`Locale.getDefault` via JNI); if the query fails, English. Not checked on a device | `i18n.rs` (`system`), `dialoge.rs` (`system_language`) |

### Addendum 2026-11-24

| Topic | PC and browser | New Android app | Code |
|---|---|---|---|
| Classic header: "Modi" and "Ansicht" | "Modi" switches shape on hold, math mode, magnet and "Nur der Stift zeichnet"; "Ansicht" switches the page sidebar and the saved pens | "Modi" only math mode and magnet (the pen draws anyway, holding stays in the settings); "Ansicht" only the page sidebar (the saved pens stay visible) | `editor_modes.rs` |

### Addendum 2026-12-02

| Topic | PC and browser | New Android app | Code |
|---|---|---|---|
| Copying drawings | A copied selection also goes to the system clipboard as tagged text, so it can be pasted into another Kritzl window | Stays inside the app (and moves on to the next notebook opened, `App::keep_copy`): Android shows a "copied" pop-up for every system clipboard write. Pasting takes the app's own copy as long as the system clipboard is unchanged (`ClipDescription` time stamp, read without content). Text and images still go to the system (images through `ClipImageProvider.java`, `dialoge::clipboard_set_image`, since egui cannot copy images on Android) | `editor_clipboard.rs` (`publish_copy`, `own_drawing_is_newest`), `dialoge::clipboard_stamp` |
| Open page when the app goes to the background | Written on leaving the notebook or closing the app | Also written in the background when the app loses the focus, since Android can end it without `on_exit` | `lib.rs` (`autosave`), `Editor::save_leaving` |
| Buttons above a selected component (quarter turn left, mirror, quarter turn right) | 34 points apart, 14 points reach | 56 points apart, 26 points reach (finger) | `editor_pointer.rs` (`part_buttons`) |
| Free rotation handle above the mirror button of a selected component | 26 points above the button, 12 points reach | 52 points above the button, 26 points reach (finger) | `editor_pointer.rs` (`rot_handle`) |
| Snippet order and wire symbols (terminal circles, arrows) | Snippets can be dragged to a new place within a category (full-screen grid), wires get symbols from the "Marker" menu of the selection bar | Desktop only for now: the Android app ignores the new fields `order` (snippet file) and `wmarks` (wire) and keeps sorting by creation time and drawing wires plain; nothing is lost on sync. On the tablet the context menu "Nach vorne / Nach hinten" replaces dragging | `kritzl-core/src/blocks.rs` (`order`), `schematic.rs` (`wmarks`), `editor_blocks.rs`, `editor_sel_bar.rs` (`wire_marks_button`) |
| Manual connection points and snapping while resizing | Connection point dialog: "Anschluss hinzufügen" puts blue points on lines (grid steps, draggable); handles of a selection snap the dragged corner to the grid ("Beim Vergrössern einrasten" in the snapping menu) | Desktop only for now: the Android app ignores the new fields `xpins` (manual connection points as positions along the outline), `msz` (size of wire end symbols) and the setting `snapResize`; nothing is lost on sync | `kritzl-core/src/schematic.rs` (`xpins`, `spot_on_line`), `editor_blocks.rs`, `editor_pointer.rs` (`snapped_scale`) |
| Grabbing small shapes and scaling a selection | A small shape can be hit anywhere in a 24-point box around its center (click, pen, context menu), the selection menu has "Grösse …" with an exact percentage | Same, with a 40-point box for a finger (`MIN_TARGET` and `lasso_touch`); the dialog uses `material::modal` with large buttons. The Android app has no "Grösse …" entry yet and keeps the fixed 6 to 8 point tap tolerance | `kritzl-core/src/selection.rs` (`min_target`, `scaled_by`), `editor_object_touch.rs` (`MIN_TARGET`, `grip_at`), `editor_sel_bar.rs` (`SizeDialog`) |

### Addendum 2026-12-10

| Topic | PC and browser | New Android app | Code |
|---|---|---|---|
| Pen customization popup & color hex input | Anchored below the clicked pen button | Anchored near the top, scrolling in the room above the keyboard, while the on-screen keyboard is active; focused name/hex `TextEdit` scrolls into view | `editor_ribbon.rs` (`pen_props_ui`), `color_picker.rs` |
| Palm rejection & 2-/3-finger tap vs. pan/zoom | Standard pointer & touch input | Android stylus hover updates `tablet_near`; active stylus or recent pen activity (`0.45 s` cooldown) blocks accidental palm taps and multi-touch pan/zoom; `0.16 s` / `12 px` deadzone prevents short 2-finger taps from panning the page | `pen.rs`, `editor_pointer.rs`, `editor_gestures.rs`, `editor_view.rs` |
| Shape popup "Zurück zum Stift", Tab pin button, Focus timer pill | Compact desktop targets (`30–34 pt`) | `44–48 dp` touch targets; shape popup scrolls cleanly inside short viewports | `editor_tools.rs`, `notebook_tabs.rs` |
| Color swatches (shape colors in Settings › Modi) | 30 pt targets | 44 dp targets | `widgets::color_swatch` |
| Handles of signals and axis ends in coordinate systems | 12 pt reach, handles separated by 28 pt, 5 pt drag threshold | 24 dp finger reach, 50 dp separation, 9 dp drag threshold. A finger on a handle drags it instead of panning | `editor_signal` |
| Grips of a coordinate system (move, resize, axis-end pills, 2026-12-18) | Move/resize grips 25 pt round, axis pills 24 × 15 pt | Move/resize grips 34 dp, axis pills 30 × 20 dp; reach follows the finger reach above. A finger grabs every handle that shows, also after inserting or a pen tap, and drags the frame of a selected chart (24 dp to each side); a second finger turns that into zooming the page (2026-12-29, not checked on a device) | `editor_signal` (`paint_chart_grips`), `kritzl_core::chart_grips` |
| Tap on a curve in a coordinate system (first the chart, then the curve, 2026-12-18) | Pen and mouse pick within 10 pt of a curve; a mouse drag from a curve that is not selected moves the whole chart | Finger picks within 18 dp; a finger drag from a curve that is not selected moves the whole chart, a tap picks; same rule otherwise | `editor_signal` (`chart_pick`), `editor_object_touch.rs` |
| Picture menus of a coordinate system (kinds, signal forms) | Tiles 128 × 104 pt (kinds) and 92 × 70 pt (forms) | Tiles 136 × 112 dp and 104 × 84 dp | `editor_chart_menus.rs` |
| Values and formulas of signals (T, A, anchor, f(x)) | Text field takes keyboard focus; keypad below the bar with 44 pt keys, menu rows 34–42 pt | Field does not take focus (no on-screen keyboard over the page); the keypad is the input, 52 dp keys, 52 dp menu rows | `editor_signal` (`entry_ui`, `signal_keypad_ui`), `widgets::keypad`, `widgets::detail_row` |
| Formulas beside a chart (part of the page, 2026-12-22) | Shown with the chart, controls while it is selected. The line for writing is at least 46 pt high, small controls 30 pt | Same behaviour, no hover needed. The pen writes on the line, a finger tap opens the keypad | `editor_signal/legend.rs`, `kritzl_core::chart_legend` |
| Picture tiles after drawing a wave (2026-12-23) | Tiles 94 × 74 pt in one row, two or three rows in a narrow window | Tiles 104 × 84 dp. Where the strip has no room beside them there is no ✕; it leaves by itself, and the selection bar waits until then | `editor_chart_menus.rs` (`reading_tiles`), `editor_signal.rs` (`chart_strip`) |
| Embedded audio & video clips | Extracted to temp cache off-thread and opened with OS default player (`xdg-open` / `ShellExecuteW`) | Written via `MediaStore` (`Download/Kritzel`) and opened via Android chooser (`dialoge::share_bytes`); `view_saved` resolves MIME type by extension | `editor_media.rs` (`play_media_clip`), `dialoge.rs` |
| Focus timer pill and timer menu (Pomodoro cycle, to-do app) | Pill 188 × 30 pt; menu rows 32 pt | Pill 224 × 44 dp; settings in a `material::card` dialog. Not in the browser build: no direct network access (`tasks_host.rs` skips every call) | `editor_tools.rs`, `tasks_host.rs` |

### Addendum 2026-12-30 (GitHub #5, #6, #7, #9)

| Topic | PC and browser | New Android app | Code |
|---|---|---|---|
| Hovering pen and egui's pointer | A hovering pen moves egui's pointer, so buttons light up below it | It does not: the hover arrives apart from the pointer (`kritzl_pen_hover`), and egui would see a pointer at (0, 0) after every stroke and light up the button in the top left corner | `pen.rs` (`hover_moves_pointer`) |
| Insertion caret after a finger tap | A click with the mouse on the page sets the caret | With a pen or highlighter chosen, a finger tap sets no caret (it blinked beside the handwriting). Long press › "Text schreiben" and the text tool do | `editor_tools.rs` (`inking_tool`), `editor_object_touch.rs` |
| Pen button at the edge ("Stift-Knopf am Rand", off by default) | Round 48 pt button at the left or right edge of the page | Same size, it already is a touch target; meant for the thumb of the hand that holds the tablet | `editor_edge_pen.rs` |
| Keyboard shortcuts for tools ("Tastenkürzel") | Any key or combination, per key hold, switch or toggle | Same with a connected keyboard | `settings_keys.rs`, core `key_shortcuts.rs` |
| Per-pen stabilizer and prediction | Normal sliders in the pen properties, classic pen menu and tool-row slot menu (stabilizer 0–100 %, prediction 0–80 ms) | Same controls in every layout; 44 dp rows and larger slider knobs | `widgets.rs` (`writing_aids`), `editor_ribbon.rs`, `editor.rs`, `editor_tool_row.rs` |
