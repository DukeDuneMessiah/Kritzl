//! The window a new user sees first: library without notebooks, its header, the cloud and subject dialogs and the first
//! quick note (user report with a screen recording, 2026-12-23).
use super::*;

/// A Kritzl without a single notebook and without a stored cloud account.
fn first_start(name: &str) -> Bench {
    let mut b = Bench::new(name, true);
    std::fs::remove_file(b.data.join("nb1.kritzel")).unwrap();
    b.size = vec2(960.0, 560.0);
    b.app.cfg.settings.dark_mode = 2;
    b.app.lib.scan();
    b.app.onedrive.no_account_for_test();
    b
}

/// Notebook "title" in `folder` of the bench's library.
fn add_notebook(b: &Bench, id: &str, title: &str, folder: &str) {
    let new = kritzl_core::notebook_new::NewNotebook {
        title,
        folder,
        ..Default::default()
    };
    let file = kritzl_core::notebook_new::create(&new, id, 2).unwrap();
    host::save_notebook(&file, &b.data.join(format!("{id}.kritzel"))).unwrap();
}

/// "linalg › test", linked with a folder on this device.
fn link_test_folder(b: &mut Bench) -> PathBuf {
    let parent = b.root.parent().unwrap().join(format!(
        "{}-linked",
        b.root.file_name().unwrap().to_string_lossy()
    ));
    let _ = std::fs::remove_dir_all(&parent);
    std::fs::create_dir_all(&parent).unwrap();
    add_notebook(b, "calc", "Serie 1", "linalg/test");
    b.app.lib.scan();
    let target = kritzl_core::notebook_locations::NotebookLocation {
        id: format!("bench-{}", b.root.file_name().unwrap().to_string_lossy()),
        name: "Linalg".into(),
        parent: parent.clone(),
        subdirectory: "00_Kritzel".into(),
        extra: Default::default(),
    };
    b.app.link_folder("linalg/test".into(), target).unwrap();
    parent
}

type Setup = fn(&mut Bench);

/// The states of the start window that are looked at and checked for untranslated text.
fn scenes() -> Vec<(&'static str, Setup)> {
    vec![
        ("start-leer", |_| {}),
        ("start-hell", |b| b.app.cfg.settings.dark_mode = 1),
        ("start-deutsch", |b| {
            crate::i18n::set(crate::i18n::Lang::DE);
            b.app.cfg.settings.language = "de".into();
        }),
        ("start-gross", |b| b.size = vec2(1600.0, 960.0)),
        ("start-schmal", |b| b.size = vec2(480.0, 800.0)),
        ("start-klein", |b| b.size = vec2(800.0, 560.0)),
        ("start-systemrahmen", |b| {
            b.app.cfg.settings.system_frame = true
        }),
        ("start-cloud", |b| b.app.onedrive.open = true),
        ("start-cloud-onedrive", |b| {
            b.app.onedrive.open = true;
            b.settle();
            b.run(vec![]);
            b.click("OneDrive");
        }),
        ("start-faecher", |b| b.app.locations_ui.open = true),
        ("start-faecher-nextcloud", |b| {
            b.app.locations_ui.open = true;
            b.settle();
            b.run(vec![]);
            b.click("From Nextcloud …");
        }),
        ("start-klassisch-faecher-leer", |b| {
            b.app.cfg.settings.one_note_layout = false;
            b.size = vec2(480.0, 800.0);
            b.app.locations_ui.open = true;
        }),
        ("start-klassisch-onedrive-leer", |b| {
            b.app.cfg.settings.one_note_layout = false;
            b.app.locations_ui.open = true;
            b.settle();
            b.run(vec![]);
            b.click("From OneDrive …");
        }),
        ("start-ordner-verknuepfen", |b| {
            b.app.open_folder_link("linalg/test".into());
        }),
        ("start-ordner-verknuepft", |b| {
            b.app.cfg.settings.one_note_layout = false;
            b.size = vec2(480.0, 800.0);
            link_test_folder(b);
            b.app.open_folder_link("linalg/test".into());
        }),
        ("start-ordner-kachel", |b| {
            link_test_folder(b);
            b.app.lib.browse_folder("linalg");
        }),
        ("start-notiz", |b| {
            b.settle();
            let ctx = b.ctx.clone();
            b.app.create(&ctx, crate::new_menu::New::Quick, "", false);
            b.settle();
        }),
        ("start-nur-notiz", |b| {
            add_notebook(b, "e", "Quick note", "Schnelle Notizen");
            b.app.lib.scan();
            b.app.lib.mark_opened("e");
        }),
        ("start-voll", |b| {
            b.size = vec2(960.0, 800.0);
        }),
        ("start-ordner", |b| {
            b.app.lib.browse_folder("Maths/Analysis");
        }),
        ("start-suche", |b| {
            b.settle();
            b.app.lib.open_search("wee");
        }),
        ("start-auswahl", |b| {
            b.settle();
            b.app.lib.select_for_test("Shopping");
        }),
        ("start-papierkorb", |b| b.app.lib.show_trash_for_test()),
        ("start-klassisch-leer", |b| {
            b.app.cfg.settings.one_note_layout = false
        }),
        ("start-touch-cloud-klein", |b| {
            b.size = vec2(480.0, 640.0);
            b.app.onedrive.open = true;
        }),
        ("start-neu-menue", |b| {
            b.settle();
            b.run(vec![]);
            b.click("New");
        }),
        ("start-klassisch", |b| {
            b.app.cfg.settings.one_note_layout = false;
        }),
        ("start-vereinfacht", |b| {
            add_notebook(b, "simp", "Calculus I", "Studies");
            b.app.lib.scan();
            b.app.cfg.settings.one_note_layout = true;
            b.app.cfg.settings.simplified_ui = true;
            b.app.open_wait(&b.data.join("simp.kritzel"));
            b.settle();
        }),
    ]
}

/// A library with a few notebooks and two of them opened lately.
fn fill(b: &mut Bench) {
    for (id, title, folder) in [
        ("a", "Week 1", "Maths/Analysis"),
        ("b", "Week 2", "Maths/Analysis"),
        ("c", "Lab", "Physics"),
        ("d", "Shopping", ""),
        ("e", "Quick note", "Schnelle Notizen"),
    ] {
        add_notebook(b, id, title, folder);
    }
    b.app.lib.scan();
    b.app.lib.mark_opened("e");
    b.app.lib.mark_opened("a");
}

/// The app in English in the state of this scene.
fn scene(name: &str, setup: Setup, capture: bool) -> Bench {
    crate::i18n::set(crate::i18n::Lang::EN);
    let mut b = first_start(name);
    b.app.cfg.settings.language = "en".into();
    b.capture = capture;
    if [
        "voll",
        "ordner",
        "suche",
        "auswahl",
        "papierkorb",
        "klassisch",
    ]
    .iter()
    .any(|n| name.ends_with(n))
    {
        fill(&mut b);
    }
    setup(&mut b);
    // The bench lies inside this checkout; its Git sync only reports that it leaves it alone.
    for _ in 0..20 {
        b.run(vec![]);
        std::thread::sleep(Duration::from_millis(5));
    }
    b.app.toast = None;
    b
}

/// Pictures of the start window: `cargo test -p kritzl-desktop --lib start_window_snapshots -- --ignored
/// --test-threads=1`, images `start-*.png` in `qa_render::dir()`.
#[test]
#[ignore]
fn start_window_snapshots() {
    for (name, setup) in scenes() {
        scene(name, setup, true).picture(name, None);
    }
    crate::i18n::set(crate::i18n::Lang::DE);
}

/// Words and signs that only German has (names of notebooks and folders in the scenes are English).
fn looks_german(text: &str) -> bool {
    const WORDS: &str = " der die das und oder nicht kein keine mit von für auf aus ist sind wird ein eine einen zum \
        zur im den dem noch schon hier heft hefte ordner fach fächer seite notiz notizen datei abbrechen zurück \
        weiter schliessen neu suche papierkorb ablage ablagen anmelden verbinden einstellungen bibliothek zuletzt ";
    text.contains(['ä', 'ö', 'ü', 'ß', 'Ä', 'Ö', 'Ü', '„'])
        || text
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| word.len() > 1 && WORDS.contains(&format!(" {} ", word.to_lowercase())))
        || crate::i18n::english(text) != text
}

/// Runs in a process of its own (below): the language is one setting for the whole app, and the other tests look for
/// German names at the same time.
#[test]
#[ignore = "started by english_shows_no_german_text"]
fn english_texts_of_all_scenes() {
    let mut german = Vec::new();
    for (name, setup) in scenes().into_iter().filter(|(n, _)| *n != "start-deutsch") {
        let mut b = scene(name, setup, false);
        b.run(vec![]);
        let texts = b.painted().into_iter().chain(b.labels.clone());
        // "start-…" is the folder of the bench.
        for (text, _) in texts.filter(|(t, _)| !t.contains("start-")) {
            if looks_german(&text) {
                german.push(format!("{name}: {text:?}"));
            }
        }
        if name == "start-notiz" {
            assert_tabs_apart(&b, "Quick notes", "Quick note");
        }
    }
    german.sort();
    german.dedup();
    assert!(
        german.is_empty(),
        "German on screen:\n{}",
        german.join("\n")
    );
}

#[test]
fn english_shows_no_german_text() {
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "english_texts_of_all_scenes",
            "--ignored",
            "--test-threads=1",
        ])
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && log.contains("1 passed"), "{log}");
}

impl Bench {
    /// Place of this text as painted.
    fn text_at(&self, text: &str) -> Rect {
        let all = self.painted();
        let found = all.iter().find(|(t, _)| t == text);
        found
            .unwrap_or_else(|| panic!("{text:?} is not painted: {all:?}"))
            .1
    }

    /// A few passes until a dialog that just opened has its final place.
    fn rest(&mut self) {
        for _ in 0..6 {
            self.run(vec![]);
        }
    }
}

/// The chip back to the folder and the tab beside it keep to their own part of the header.
fn assert_tabs_apart(b: &Bench, chip: &str, tab: &str) {
    let (chip, tab) = (b.text_at(chip), b.text_at(tab));
    assert!(
        chip.right() + 12.0 < tab.left(),
        "{chip:?} runs into {tab:?}"
    );
}

#[test]
fn back_chip_and_tab_do_not_overlap() {
    let mut b = first_start("start-tabs");
    b.settle();
    let ctx = b.ctx.clone();
    b.app.create(&ctx, crate::new_menu::New::Quick, "", false);
    b.settle();
    b.rest();
    let title = b
        .app
        .editor
        .as_ref()
        .expect("quick note open")
        .file
        .meta
        .title
        .clone();
    assert_tabs_apart(&b, "Schnelle Notizen", &title);
}

#[test]
fn the_header_names_the_library_once_in_both_frame_modes() {
    for system_frame in [false, true] {
        let mut b = first_start("start-titel");
        b.app.cfg.settings.system_frame = system_frame;
        b.settle();
        b.rest();
        let painted = b.painted();
        let count = |name: &str| painted.iter().filter(|(t, _)| t == name).count();
        assert_eq!(count("Kritzl"), 0, "system frame: {system_frame}");
        assert_eq!(count("Bibliothek"), 1, "system frame: {system_frame}");
        // One header row, then the filters.
        assert!(b.text_at("Alle").bottom() < 100.0);
    }
}

#[test]
fn the_cloud_dialog_stays_where_it_is() {
    let mut b = first_start("start-cloud-ruhig");
    b.app.onedrive.open = true;
    b.rest();
    let place = |b: &Bench| {
        (
            b.text_at("Cloud-Abgleich"),
            b.text_at("Schliessen").center().y,
        )
    };
    let before = place(&b);
    for provider in ["OneDrive", "Nextcloud", "OneDrive"] {
        b.click(provider);
        // Already the first pass after the click, not only once it has settled.
        assert_eq!(place(&b), before, "{provider}");
        b.rest();
        assert_eq!(place(&b), before, "{provider}");
    }
    b.click("Nextcloud");
    b.rest();
    let field = b.text_at("Adresse deiner Nextcloud");
    b.press(
        field.left_bottom() + vec2(30.0, 24.0),
        egui::PointerButton::Primary,
    );
    b.rest();
    assert!(
        b.ctx.memory(|m| m.focused()).is_some(),
        "field has the cursor"
    );
    assert_eq!(place(&b), before, "with the cursor in a field");
}

#[test]
fn nextcloud_for_a_subject_stays_in_the_same_dialog() {
    let mut b = first_start("start-faecher-ruhig");
    b.app.locations_ui.open = true;
    b.rest();
    let before = b.text_at("Fächer und Ablagen");
    b.click("Aus der Nextcloud …");
    b.rest();
    assert!(!b.app.onedrive.open, "no second window");
    let page = b.text_at("Fach aus der Nextcloud");
    // The two titles have letters of different height, so their centers differ a little.
    let moved = page.left_center() - before.left_center();
    assert!(moved.length() < 3.0, "title moved by {moved:?}");
    b.click("Zurück");
    b.rest();
    assert_eq!(b.text_at("Fächer und Ablagen"), before);
}

/// Subject directly from OneDrive, in both views: its sign-in page asks for the application ID and leads back.
#[test]
fn onedrive_for_a_subject_signs_in_within_the_dialog() {
    for ribbon in [false, true] {
        let mut b = first_start(if ribbon {
            "start-onedrive-ribbon"
        } else {
            "start-onedrive-klassisch"
        });
        b.app.cfg.settings.one_note_layout = ribbon;
        b.app.locations_ui.open = true;
        b.rest();
        b.click("Aus OneDrive …");
        b.rest();
        assert!(!b.app.onedrive.open, "no second window");
        b.text_at("Fach aus OneDrive");
        b.click("Anmelden");
        b.rest();
        b.text_at("Bitte zuerst die Anwendungs-ID eintragen.");
        b.click("Zurück");
        b.rest();
        b.text_at("Fächer und Ablagen");
    }
}

/// Not signed in: the look for new PDFs that starts by itself stays silent, opening the subject says it once.
#[test]
fn looking_for_new_pdfs_without_a_sign_in_does_not_nag() {
    let mut b = first_start("start-onedrive-still");
    let parent = b.data.join("Mathe");
    std::fs::create_dir_all(parent.join("00_Kritzel")).unwrap();
    let mut location = kritzl_core::notebook_locations::NotebookLocation {
        id: "mathe".into(),
        name: "Mathe".into(),
        parent,
        subdirectory: "00_Kritzel".into(),
        extra: Default::default(),
    };
    location.set_imports_pdfs(true);
    location.set_remote(Some(&kritzl_core::notebook_locations::RemoteFolder {
        server: kritzl_core::notebook_locations::ONEDRIVE.into(),
        user: String::new(),
        path: "Mathe".into(),
    }));
    b.app.cfg.locations.insert(location).unwrap();
    b.rest();
    // It looked once and does so again after a while, not in every frame.
    assert!(b.app.ablage.refresh_in() > Duration::from_secs(30));
    let ctx = b.ctx.clone();
    b.app.toast = None;
    b.app.start_ablage_sync(&ctx, true);
    assert!(b.app.toast.is_none());
    b.app.start_ablage_sync(&ctx, false);
    assert!(b.app.toast.is_some());
}

#[test]
fn new_and_quick_note_work_from_the_tool_row() {
    let mut b = first_start("start-knoepfe");
    b.settle();
    b.rest();
    let new = b.text_at("Neu");
    assert!(
        new.top() < 100.0 && new.right() > b.size.x - 60.0,
        "{new:?}"
    );
    b.press(new.center(), egui::PointerButton::Primary);
    b.rest();
    b.text_at("Notizbuch mit Papierseiten");
    b.press(pos2(20.0, b.size.y - 20.0), egui::PointerButton::Primary);
    b.rest();
    // The button of the tool row, not the tile below it.
    let quick = b
        .painted()
        .into_iter()
        .filter(|(t, _)| t == "Schnelle Notiz");
    let quick = quick
        .min_by(|a, b| a.1.top().total_cmp(&b.1.top()))
        .unwrap();
    b.press(quick.1.center(), egui::PointerButton::Primary);
    b.settle();
    assert!(b.app.editor.is_some(), "quick note opens");
}

/// The link of a folder, in both views: it runs by itself, follows a renamed folder and ends with the folder.
#[test]
fn a_linked_folder_syncs_by_itself_and_follows_its_folder() {
    for ribbon in [false, true] {
        let mut b = first_start(if ribbon {
            "start-link-ribbon"
        } else {
            "start-link-klassisch"
        });
        b.app.cfg.settings.one_note_layout = ribbon;
        let parent = link_test_folder(&mut b);
        let there = parent.join("00_Kritzel/Serie 1.kritzel");
        let wait = |b: &mut Bench, done: &dyn Fn(&Bench) -> bool| {
            for _ in 0..300 {
                b.run(vec![]);
                if done(b) && !b.app.folder_links.running() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("the exchange did not finish");
        };
        wait(&mut b, &|_| there.exists());
        b.app.folder_action(library::Action::FolderRename(
            "linalg/test".into(),
            "Serien".into(),
        ));
        assert_eq!(b.app.cfg.locations.folders[0].folder, "linalg/Serien");
        b.app.folder_links.run_soon(false);
        b.app.toast = None;
        wait(&mut b, &|b| b.app.toast.is_some());
        assert!(
            there.exists(),
            "a new name does not remove the notebook there"
        );
        // Deleting the folder keeps the notebook on both sides.
        b.app
            .folder_action(library::Action::FolderDelete("linalg/Serien".into()));
        assert!(b.app.cfg.locations.folders.is_empty());
        for _ in 0..5 {
            b.run(vec![]);
        }
        assert!(there.exists() && b.data.join("calc.kritzel").exists());
        let _ = std::fs::remove_dir_all(parent);
    }
}

/// From the page of a folder to the sign-in and back.
#[test]
fn linking_a_folder_offers_the_clouds_and_unlinks_again() {
    let mut b = first_start("start-link-dialog");
    b.app.open_folder_link("linalg/test".into());
    b.rest();
    b.click("Ordner in OneDrive …");
    b.rest();
    b.text_at("Bei OneDrive anmelden");
    b.click("Zurück");
    b.rest();
    b.click("Abbrechen");
    b.rest();
    assert!(!b.app.locations_ui.open);
    let parent = link_test_folder(&mut b);
    b.app.open_folder_link("linalg/test".into());
    b.rest();
    b.click("Verknüpfung lösen");
    b.rest();
    assert!(b.app.cfg.locations.folders.is_empty());
    b.text_at("Ordner in OneDrive …");
    // The ordinary dialog is about the subjects again.
    b.click("Abbrechen");
    b.rest();
    b.app.locations_ui.open = true;
    b.rest();
    b.text_at("Fächer und Ablagen");
    let _ = std::fs::remove_dir_all(parent);
}

/// A second subject beside the main folder.
fn add_subject(b: &mut Bench, name: &str) {
    let subject = serde_json::from_value(serde_json::json!({
        "id": name, "name": name, "parent": b.root, "subdirectory": "other"
    }))
    .unwrap();
    b.app.cfg.locations.entries.push(subject);
}

/// The header says each thing once (user report 2026-12-30): the subject only when there are several, folder and
/// notebook not beside the side list that shows both, the notebook not beside its tab. The way to the library and
/// "new notebook" are there in every combination.
#[test]
fn the_header_names_folder_and_notebook_only_where_it_helps() {
    use kritzl_core::settings::{Layout, Switching};
    const SUBJECT: &str = "Fach wechseln, Bibliothek, neues Heft";
    const NOTEBOOK: &str = "Notizbuch wechseln";
    for several in [false, true] {
        for layout in [Layout::Ribbon, Layout::Classic, Layout::Simplified] {
            for (switching, list_open) in [
                (Switching::Open, false),
                (Switching::Folder, false),
                (Switching::Sections, true),
                (Switching::Sections, false),
                (Switching::Hidden, false),
            ] {
                let mut b = first_start("start-kopf");
                add_notebook(&b, "calc", "Calculus I", "");
                b.app.lib.scan();
                if several {
                    add_subject(&mut b, "Physics");
                }
                b.size.x = 1280.0;
                b.app.cfg.settings.set_layout(layout);
                b.app.cfg.settings.set_switching(switching);
                b.app.open_wait(&b.data.join("calc.kritzel"));
                b.settle();
                b.rest();
                if switching == Switching::Sections && !list_open {
                    b.click("Navigation ausblenden");
                    b.rest();
                }
                let case = format!("{layout:?} {switching:?} list {list_open} several {several}");
                let has = |label: &str| b.find(label).is_some();
                // The classic layout with tabs of opened notebooks has a bar of its own with the logo.
                let own_bar = !b.app.uses_notebook_head();
                assert_eq!(
                    has(SUBJECT),
                    several && !list_open && !own_bar,
                    "subject: {case}"
                );
                let named = !list_open
                    && matches!(switching, Switching::Sections | Switching::Hidden)
                    && !own_bar;
                assert_eq!(has(NOTEBOOK), named, "notebook: {case}");
                let list = has("Kritzl") || b.painted().iter().any(|(t, _)| t == "Kritzl");
                assert!(
                    has("Zurück") || has("Zur Bibliothek") || has(SUBJECT) || list_open,
                    "way to the library: {case}"
                );
                if list_open {
                    assert_eq!(list, !several, "side list: {case}");
                }
                if named && !several {
                    b.click(NOTEBOOK);
                    b.rest();
                    b.text_at("Endlosheft");
                } else if !several && has("Zur Bibliothek") {
                    b.click("Zur Bibliothek");
                    b.rest();
                    assert!(b.app.editor.is_none(), "logo leads to the library: {case}");
                }
            }
        }
    }
}

/// Pictures of the header with one and with several subjects: `cargo test -p kritzl-desktop --lib
/// header_name_snapshots -- --ignored`, images `kopfname-*.png` in `qa_render::dir()`.
#[test]
#[ignore = "explicit GPU snapshot check"]
fn header_name_snapshots() {
    use kritzl_core::settings::{Layout, Switching};
    for (name, layout, switching, several) in [
        ("ribbon-tabs-1", Layout::Ribbon, Switching::Folder, false),
        ("ribbon-tabs-2", Layout::Ribbon, Switching::Folder, true),
        ("ribbon-liste-1", Layout::Ribbon, Switching::Sections, false),
        (
            "schwebend-name-1",
            Layout::Simplified,
            Switching::Hidden,
            false,
        ),
        (
            "schwebend-name-2",
            Layout::Simplified,
            Switching::Hidden,
            true,
        ),
        (
            "schwebend-liste-2",
            Layout::Simplified,
            Switching::Sections,
            true,
        ),
    ] {
        let mut b = first_start("start-kopfname");
        b.capture = true;
        add_notebook(&b, "calc", "Calculus I", "");
        add_notebook(&b, "phys", "Mechanics", "");
        b.app.lib.scan();
        if several {
            add_subject(&mut b, "Physics");
        }
        b.size = vec2(1280.0, 256.0);
        b.app.cfg.settings.set_layout(layout);
        b.app.cfg.settings.set_switching(switching);
        b.app.open_wait(&b.data.join("calc.kritzel"));
        b.settle();
        b.picture(&format!("kopfname-{name}"), None);
    }
}

/// While the guide asks, the window can still be moved, minimized, enlarged and closed (user report 2026-12-30).
#[test]
fn the_guide_leaves_the_window_buttons_usable() {
    use egui::ViewportCommand as C;
    let mut b = first_start("start-einrichtung-fenster");
    b.size = vec2(1280.0, 800.0);
    b.app.setup = Some(crate::setup::Setup::new(&b.app.cfg.settings));
    b.rest();
    b.text_at("Wo sind die Werkzeuge?");
    if !cfg!(any(windows, target_os = "linux")) {
        return;
    }
    let mut asked = |label: &str| {
        let pos = b.at(label);
        let mut all = Vec::new();
        for pressed in [true, false] {
            b.run(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
            all.append(&mut b.commands);
        }
        all
    };
    assert!(asked("Minimieren").contains(&C::Minimized(true)));
    assert!(asked("Maximieren").contains(&C::Maximized(true)));
    assert!(asked("Schliessen").contains(&C::Close));
    assert!(b.app.setup.is_some(), "closing answers nothing");
    // Dragging the empty bar moves the window.
    let mut moved = Vec::new();
    for (i, x) in [500.0, 500.0, 520.0, 560.0].into_iter().enumerate() {
        let mut events = vec![egui::Event::PointerMoved(pos2(x, 20.0))];
        if i == 1 {
            events.push(egui::Event::PointerButton {
                pos: pos2(x, 20.0),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            });
        }
        b.run(events);
        moved.append(&mut b.commands);
    }
    assert!(moved.contains(&C::StartDrag), "{moved:?}");
    // The dialog keeps clear of the bar in every window size.
    for size in [
        vec2(1280.0, 800.0),
        vec2(1920.0, 1080.0),
        vec2(800.0, 560.0),
    ] {
        b.size = size;
        b.rest();
        let title = b.text_at("Wo sind die Werkzeuge?");
        assert!(title.top() > 48.0, "{size:?}: {title:?}");
    }
}

/// The simplified layout is chosen in the layout settings; its reduced header (back, familiar folder button,
/// notebook button, section tabs, actions) shows the notebook, and the subject menu keeps its usual entries instead
/// of another layout switch.
#[test]
fn simplified_interface_keeps_the_familiar_subject_menu() {
    let mut b = first_start("start-vereinfacht");
    add_subject(&mut b, "Physics");
    add_notebook(&b, "simp", "Calculus I", "Studies");
    b.app.lib.scan();
    b.app.cfg.settings.simplified_ui = true;
    b.app.open_wait(&b.data.join("simp.kritzel"));
    b.settle();
    b.rest();
    // The open side list names both; hidden, the header does.
    b.click("Navigation ausblenden");
    b.rest();
    // Simplified header: back, the familiar subject button, the notebook button and the centered section tabs.
    assert!(
        b.find("Zurück").is_some(),
        "back button in the simplified header"
    );
    assert!(
        b.find("Fach wechseln, Bibliothek, neues Heft").is_some(),
        "subject button stays the familiar one"
    );
    assert!(
        b.find("Notizbuch wechseln").is_some(),
        "notebook button next to the subject"
    );
    for tab in ["Zeichnen", "Einfügen", "Seite", "Lernen"] {
        b.text_at(tab);
    }
    let painted = b.painted();
    let subject: String = b
        .root
        .file_name()
        .unwrap()
        .to_string_lossy()
        .chars()
        .take(12)
        .collect();
    assert!(painted.iter().any(|(t, _)| t.contains(&subject)));
    assert!(painted.iter().any(|(t, _)| t.starts_with("Ca")));
    assert!(!painted.iter().any(|(t, _)| t == "/"), "no slash path");
    // The subject menu stays the familiar one; the layout is chosen under Settings › Appearance › Layout.
    b.click("Fach wechseln, Bibliothek, neues Heft");
    b.rest();
    b.text_at("Bibliothek öffnen");
    assert!(
        b.find("Vereinfachte Oberfläche").is_none(),
        "no layout switch in the subject menu"
    );
}

/// The simplified layout has no notebook tabs, so it always uses the sections-and-pages side list; the header has a
/// button that hides and opens it, without needing the "Notebook navigation" setting.
#[test]
fn simplified_interface_opens_the_side_tabs_with_the_navigation_button() {
    let mut b = first_start("start-vereinfacht-navigation");
    add_notebook(&b, "simp", "Calculus I", "Studies");
    b.app.lib.scan();
    b.app.cfg.settings.simplified_ui = true;
    b.app.cfg.settings.show_notebook_navigation = false;
    b.app.open_wait(&b.data.join("simp.kritzel"));
    b.settle();
    b.rest();
    // Nothing to undo yet: the buttons are muted, not missing.
    assert!(b.find("Rückgängig").is_some() && b.find("Wiederholen").is_some());
    // The side tabs start open and the header has the button to hide and open them again.
    assert!(b.app.navigation.is_expanded());
    assert!(
        b.find("Navigation ausblenden").is_some(),
        "navigation toggle in the simplified header"
    );
    b.text_at("Studies");
    b.text_at("Seite 1");
    b.click("Navigation ausblenden");
    b.rest();
    assert!(!b.app.navigation.is_expanded());
    assert!(
        b.find("Navigation anzeigen").is_some(),
        "toggle stays in the header while the side tabs are hidden"
    );
    // The separate page sidebar stays hidden while the navigation is collapsed.
    assert!(b.app.editor.as_ref().unwrap().canvas_rect().unwrap().left() < 10.0);
    b.click("Navigation anzeigen");
    b.rest();
    assert!(b.app.navigation.is_expanded());
}

/// One gear for the settings everywhere: the one of the ribbon (user wish 2026-12-23).
#[test]
fn the_settings_have_one_icon() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let old = ["\"m_", "settings\""].concat();
    for file in std::fs::read_dir(src).unwrap().flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        if name.ends_with(".rs") && name != "icons_gen.rs" {
            let code = std::fs::read_to_string(file.path()).unwrap();
            assert!(!code.contains(&old), "{name} draws the old gear");
        }
    }
}

mod clickable {
    use super::*;

    /// Every enabled button of the frame on screen: (id, label, place, visible part, layer).
    fn buttons(b: &Bench) -> Vec<(egui::Id, String, Rect, Rect, egui::LayerId)> {
        b.ctx.viewport(|v| {
            let w = &v.prev_pass.widgets;
            w.layers()
                .flat_map(|(_, list)| list)
                .filter(|r| r.enabled && r.sense.senses_click())
                .map(|r| {
                    let label = w
                        .info(r.id)
                        .and_then(|i| i.label.clone())
                        .unwrap_or_default();
                    (r.id, label, r.rect, r.interact_rect, r.layer_id)
                })
                .collect()
        })
    }

    pub fn check(b: &mut Bench, what: &str) -> Vec<String> {
        let mut found = Vec::new();
        let screen = Rect::from_min_size(egui::Pos2::ZERO, b.size);
        for (id, label, rect, hit, layer) in buttons(b) {
            if rect.width() > b.size.x * 0.6 && rect.height() > b.size.y * 0.4 {
                continue;
            }
            if !hit.is_positive() || hit.width() < 3.0 || hit.height() < 3.0 {
                continue; // scrolled away
            }
            let name = if label.is_empty() {
                format!("{id:?}")
            } else {
                label.clone()
            };
            if !screen.expand(1.0).contains_rect(hit) {
                found.push(format!("{what}: {name:?} {rect:?} sticks out"));
            }
            let at = hit.center();
            if !screen.contains(at) {
                continue;
            }
            b.run(vec![egui::Event::PointerMoved(at)]);
            b.run(vec![]);
            let (top, still) = b.ctx.viewport(|v| {
                let w = &v.prev_pass.widgets;
                (
                    v.hits.click.as_ref().map(|h| {
                        let l = w
                            .info(h.id)
                            .and_then(|i| i.label.clone())
                            .unwrap_or_default();
                        (h.id, l, h.rect, h.layer_id)
                    }),
                    w.get(id).is_some_and(|r| r.interact_rect.contains(at)),
                )
            });
            // A small button on a larger one (× on a tab) is wanted, and so is a menu or dialog above the rest.
            let wanted = top
                .as_ref()
                .is_some_and(|(_, _, r, l)| *l != layer || rect.expand(1.0).contains_rect(*r));
            if still && !wanted && top.as_ref().map(|t| t.0) != Some(id) {
                found.push(format!(
                    "{what}: {name:?} {hit:?} {layer:?} COVERED BY {top:?}"
                ));
            }
            // A press on a button never draws below it.
            let over = b
                .app
                .editor
                .as_ref()
                .and_then(|e| e.canvas_for_test())
                .is_some_and(|c| c.contains(at));
            if over && !b.app.settings_open {
                let button = |pos, pressed| egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                };
                b.run(vec![button(at, true)]);
                b.run(vec![egui::Event::PointerMoved(at + vec2(0.0, 25.0))]);
                b.run(vec![egui::Event::PointerMoved(at + vec2(0.0, 40.0))]);
                if b.app.editor.as_ref().is_some_and(|e| e.drawing_for_test()) {
                    found.push(format!("{what}: {name:?} {hit:?} DRAWS BELOW"));
                }
                b.run(vec![button(at + vec2(0.0, 40.0), false)]);
                b.run(vec![]);
            }
        }
        b.run(vec![egui::Event::PointerGone]);
        found
    }

    /// In English, like the scenes: only for the ignored audits (the language is one setting for all tests).
    fn english(name: &str, layout: usize, size: egui::Vec2) -> Bench {
        with_notebook(scene(name, |_| {}, false), layout, size)
    }

    fn with_notebook(mut b: Bench, layout: usize, size: egui::Vec2) -> Bench {
        b.size = size;
        add_notebook(&b, "simp", "Calculus I", "Studies");
        add_notebook(&b, "two", "Calculus II", "Studies");
        b.app.lib.scan();
        let s = &mut b.app.cfg.settings;
        s.one_note_layout = layout == 0 || layout == 3;
        s.simplified_ui = layout == 3;
        s.goodnotes_style = layout == 2;
        b.app.open_wait(&b.data.join("simp.kritzel"));
        b.settle();
        b.rest();
        b
    }

    /// Every view, layout and window size: writes what sticks out, is covered or draws below itself to `AUDIT_OUT`.
    /// A tool for looking, not a pass/fail test (dialogs cover the rest on purpose).
    #[test]
    #[ignore = "audit, needs AUDIT_OUT"]
    fn audit() {
        let sizes = [vec2(1366.0, 768.0), vec2(800.0, 560.0), vec2(480.0, 800.0)];
        let mut jobs: Vec<Box<dyn FnOnce() -> Vec<String> + Send>> = Vec::new();
        for (name, setup) in scenes() {
            jobs.push(Box::new(move || {
                let mut b = scene(&format!("audit-{name}"), setup, false);
                b.rest();
                check(&mut b, name)
            }));
        }
        for layout in 0..4usize {
            for (i, size) in sizes.into_iter().enumerate() {
                for state in [
                    "plain", "Insert", "Page", "Study", "search", "select", "text", "endless",
                    "split", "full", "present", "comments",
                ] {
                    jobs.push(Box::new(move || {
                        let what = format!("layout {layout} {}x{} {state}", size.x, size.y);
                        let mut b = english(&format!("audit-{layout}-{i}-{state}"), layout, size);
                        match state {
                            "Insert" | "Page" | "Study" => {
                                if b.find(state).is_none() {
                                    return vec![];
                                }
                                b.click(state);
                            }
                            other => b.app.editor.as_mut().unwrap().enter_for_test(other),
                        }
                        b.rest();
                        check(&mut b, &what)
                    }));
                }
                for page in 0..7usize {
                    jobs.push(Box::new(move || {
                        let mut b =
                            english(&format!("audit-set-{layout}-{i}-{page}"), layout, size);
                        b.app.settings_open = true;
                        b.app.settings_section = page;
                        b.rest();
                        check(
                            &mut b,
                            &format!("layout {layout} {}x{} settings {page}", size.x, size.y),
                        )
                    }));
                }
            }
        }
        let queue = std::sync::Mutex::new(jobs);
        let out = std::sync::Mutex::new(Vec::<String>::new());
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    loop {
                        let Some(job) = queue.lock().unwrap().pop() else {
                            return;
                        };
                        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                        out.lock()
                            .unwrap()
                            .extend(r.unwrap_or_else(|_| vec!["PANIC".into()]));
                    }
                });
            }
        });
        let mut out = out.into_inner().unwrap();
        out.sort();
        std::fs::write(std::env::var("AUDIT_OUT").unwrap(), out.join("\n")).unwrap();
    }

    /// Presses every button of the bars with the pen, in every combination of the layout choices (user wish
    /// 2026-12-30: "click every button in every combination"). A press on a button must neither draw nor erase on
    /// the sheet below, and it must do something. Writes the findings to `AUDIT_OUT`.
    #[test]
    #[ignore = "audit, needs AUDIT_OUT"]
    fn every_button_in_every_combination() {
        use crate::pen::{Phase, Sample, Source};
        use kritzl_core::settings::{Layout, SectionTabs, Switching};
        // These open a window of the system or leave the notebook on purpose.
        const SKIP: [&str; 22] = [
            "caption", "image", "Image", "PDF", "Export", "back", "Back", "close", "Close", "logo",
            "drag", "tab_bg", "Print", "print", "GIF", "File", "file", "ideo", "Record", "canvas",
            "icture", "resize",
        ];
        type Combination = (Layout, Switching, SectionTabs, bool, bool, &'static str);
        fn start(name: &str, c: Combination) -> Bench {
            let (layout, switching, sections, row, modern, tool) = c;
            let mut b = english(name, 0, vec2(1366.0, 768.0));
            let s = &mut b.app.cfg.settings;
            s.set_layout(layout);
            s.set_switching(switching);
            s.section_tabs = Some(sections);
            s.set_tool_row(row);
            s.tool_row_modern = modern;
            s.eraser_auto_deselect = true;
            b.rest();
            b.app.editor.as_mut().unwrap().choose_tool_for_test(tool);
            b.rest();
            b
        }
        fn walk(name: &str, c: Combination) -> Vec<String> {
            let mut out = Vec::new();
            let mut b = start(name, c);
            let first = b.app.cfg.settings.clone();
            let list = buttons(&b);
            let ids: Vec<egui::Id> = list.iter().map(|w| w.0).collect();
            for (id, label, rect, hit, _) in &list {
                let text = format!("{id:?} {label}");
                if SKIP.iter().any(|k| text.contains(k))
                    || hit.width() < 3.0
                    || hit.height() < 3.0
                    || rect.height() > 200.0
                {
                    continue;
                }
                let at = hit.center();
                b.run(vec![egui::Event::PointerMoved(at)]);
                b.run(vec![]);
                let seen = |b: &Bench| {
                    let mut v: Vec<String> =
                        b.shapes.iter().map(|s| format!("{:?}", s.shape)).collect();
                    v.sort();
                    v
                };
                let before = seen(&b);
                let mut drew = false;
                for pressed in [true, false] {
                    let sample = Sample {
                        time_ms: None,
                        captured_at: None,
                        src: Source::Stift,
                        phase: if pressed { Phase::Down } else { Phase::Up },
                        pos: at,
                        pressure: 0.5,
                    };
                    b.app.pen.inject(vec![sample], true);
                    b.run(vec![egui::Event::PointerButton {
                        pos: at,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }]);
                    drew |= b.app.editor.as_ref().is_some_and(|e| e.drawing_for_test());
                }
                for _ in 0..3 {
                    b.run(vec![]);
                }
                if drew {
                    out.push(format!("DRAWS BELOW {text} {at:?} {c:?}"));
                }
                if seen(&b) == before {
                    out.push(format!("NOTHING {text} {at:?} {c:?}"));
                }
                // Back to the start; a new window where that is not enough.
                egui::Popup::close_all(&b.ctx);
                b.app.settings_open = false;
                b.app.cfg.settings = first.clone();
                if let Some(ed) = b.app.editor.as_mut() {
                    ed.choose_tool_for_test(c.5);
                }
                b.run(vec![egui::Event::PointerGone]);
                b.run(vec![]);
                let now: Vec<egui::Id> = buttons(&b).iter().map(|w| w.0).collect();
                if now != ids {
                    b = start(name, c);
                }
            }
            out
        }
        let mut jobs: Vec<Combination> = Vec::new();
        for layout in [Layout::Ribbon, Layout::Classic, Layout::Simplified] {
            for switching in [
                Switching::Open,
                Switching::Folder,
                Switching::Sections,
                Switching::Hidden,
            ] {
                for sections in [SectionTabs::Left, SectionTabs::Center, SectionTabs::Right] {
                    if layout == Layout::Classic && sections != SectionTabs::Right {
                        continue;
                    }
                    for row in [true, false] {
                        for modern in [false, true] {
                            for tool in ["eraser", "shape", "pen"] {
                                jobs.push((layout, switching, sections, row, modern, tool));
                            }
                        }
                    }
                }
            }
            for row in [true, false] {
                for tool in ["marker", "lasso", "text", "laser", "bucket"] {
                    jobs.push((
                        layout,
                        Switching::Folder,
                        SectionTabs::Right,
                        row,
                        false,
                        tool,
                    ));
                }
            }
        }
        // `AUDIT_PART=1/4`: only a part, so several can run side by side.
        if let Ok(part) = std::env::var("AUDIT_PART") {
            let (at, of) = part.split_once('/').unwrap();
            let (at, of): (usize, usize) = (at.parse().unwrap(), of.parse().unwrap());
            let mut i = 0;
            jobs.retain(|_| {
                i += 1;
                i % of == at % of
            });
        }
        let count = jobs.len();
        let queue = std::sync::Mutex::new(jobs.into_iter().enumerate().collect::<Vec<_>>());
        let out = std::sync::Mutex::new(vec![format!("COMBINATIONS {count}")]);
        std::thread::scope(|s| {
            for _ in 0..16 {
                s.spawn(|| {
                    loop {
                        let Some((i, c)) = queue.lock().unwrap().pop() else {
                            return;
                        };
                        let found = std::panic::catch_unwind(|| walk(&format!("walk-{i}"), c))
                            .unwrap_or_else(|_| vec![format!("PANIC {c:?}")]);
                        out.lock().unwrap().extend(found);
                    }
                });
            }
        });
        let mut out = out.into_inner().unwrap();
        out.sort();
        std::fs::write(std::env::var("AUDIT_OUT").unwrap(), out.join("\n")).unwrap();
    }

    /// Opens every menu of the bars and checks what is in it.
    #[test]
    #[ignore = "audit, needs AUDIT_OUT"]
    fn menus() {
        let mut out = Vec::new();
        let work: Vec<_> = (0..4usize)
            .flat_map(|l| [vec2(1366.0, 768.0), vec2(800.0, 560.0)].map(|s| (l, s)))
            .collect();
        std::thread::scope(|s| {
            let hands: Vec<_> = work
                .into_iter()
                .map(|(layout, size)| {
                    s.spawn(move || {
                        let mut out = Vec::new();
                        let name = format!("menus-{layout}-{}", size.x);
                        let list = buttons(&english(&name, layout, size));
                        for (i, (id, label, _, hit, _)) in list.iter().enumerate() {
                            let text = format!("{id:?} {label}");
                            let skip = [
                                "caption", "image", "Bild", "mage", "PDF", "Export", "back",
                                "Back", "close", "logo", "drag", "tab_bg", "gear", "Print",
                                "print", "GIF", "File", "file", "ideo", "Record", "canvas",
                            ];
                            if skip.iter().any(|k| text.contains(k))
                                || hit.width() < 3.0
                                || hit.height() > 200.0
                            {
                                continue;
                            }
                            let mut b = english(&format!("{name}-{i}"), layout, size);
                            b.press(hit.center(), egui::PointerButton::Primary);
                            b.rest();
                            let now = buttons(&b);
                            let fresh = now
                                .iter()
                                .filter(|n| !list.iter().any(|o| o.0 == n.0))
                                .count();
                            if fresh == 0 && b.app.editor.is_some() {
                                out.push(format!("NOTHING {layout} {} {text}", size.x));
                                continue;
                            }
                            let what =
                                format!("MENU {layout} {}x{} [{label}|{id:?}]", size.x, size.y);
                            for (text, _) in b.painted() {
                                if looks_german(&text) {
                                    out.push(format!("GERMAN {what} {text}"));
                                }
                            }
                            let screen = Rect::from_min_size(egui::Pos2::ZERO, size);
                            for (nid, nl, r, nh, layer) in
                                now.iter().filter(|n| !list.iter().any(|o| o.0 == n.0))
                            {
                                if !screen.expand(1.0).contains_rect(*r)
                                    && nh.is_positive()
                                    && layer.order != egui::Order::Background
                                {
                                    out.push(format!(
                                        "{what}: {nl} {nid:?} {r:?} visible {nh:?} OUTSIDE"
                                    ));
                                }
                            }
                            for f in check(&mut b, &what) {
                                out.push(f);
                            }
                        }
                        out
                    })
                })
                .collect();
            for h in hands {
                out.extend(h.join().unwrap_or_else(|_| vec!["PANIC".into()]));
            }
        });
        std::fs::write(
            std::env::var("AUDIT_OUT").unwrap() + ".menus",
            out.join("\n"),
        )
        .unwrap();
    }

    /// In a small window the header used to put the pens over the buttons on the right (undo, search, …), and the
    /// zoom pill lay under the page sidebar: they were visible but took no click.
    #[test]
    fn header_and_pills_stay_clickable_in_a_small_window() {
        for layout in [1usize, 2] {
            for size in [vec2(800.0, 560.0), vec2(640.0, 560.0), vec2(480.0, 800.0)] {
                let what = format!("layout {layout} {}x{}", size.x, size.y);
                let name = format!("narrow-{layout}-{}", size.x);
                let found: Vec<_> =
                    check(&mut with_notebook(first_start(&name), layout, size), &what)
                        .into_iter()
                        .filter(|f| f.contains("COVERED BY Some") || f.contains("DRAWS BELOW"))
                        .collect();
                assert!(found.is_empty(), "{}", found.join("\n"));
            }
        }
    }

    /// "Weitere Befehle" of the ribbon was taller than a small window, its last entries could not be reached.
    #[test]
    fn the_ribbon_overflow_fits_a_small_window() {
        for layout in [0usize, 3] {
            let size = vec2(800.0, 560.0);
            let mut b = with_notebook(first_start(&format!("overflow-{layout}")), layout, size);
            let label = crate::i18n::t("Weitere Befehle");
            let (_, bounds) = b
                .labels
                .iter()
                .find(|(text, _)| text == label)
                .unwrap_or_else(|| panic!("layout {layout}: overflow button"));
            let more = buttons(&b)
                .into_iter()
                .find(|x| x.2 == *bounds && x.3.contains(bounds.center()))
                .expect("overflow hit target");
            let response = b.ctx.read_response(more.0).expect("overflow response");
            let popup_id = egui::Popup::default_response_id(&response);
            b.press(more.3.center(), egui::PointerButton::Primary);
            b.rest();
            let menu = b.ctx.memory(|m| m.area_rect(popup_id)).expect("menu");
            let screen = Rect::from_min_size(egui::Pos2::ZERO, size);
            assert!(screen.contains_rect(menu), "layout {layout}: {menu:?}");
        }
    }
}
