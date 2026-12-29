//! Files and texts from other people: nothing in them may bring Kritzl down. Nested input runs on a small stack, as on
//! a background thread, because a stack overflow ends the whole program and cannot be caught.

#[cfg(feature = "inkml")]
use kritzl_core::interchange::{importer, ImportContext, ImportInput, NoCompanions};

fn on_small_stack(work: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(work)
        .unwrap()
        .join()
        .unwrap();
}

#[cfg(feature = "inkml")]
fn import(id: &str, name: &str, bytes: Vec<u8>) {
    let context = ImportContext {
        id: "x".into(),
        title: "x".into(),
        now: 0,
    };
    let input = ImportInput {
        name,
        bytes,
        companions: &NoCompanions,
    };
    let _ = importer(id).unwrap().import(input, context);
}

const DEEP: usize = 20_000;

#[test]
fn nested_markdown() {
    for (open, close) in [
        ("> ", ""),
        ("- ", ""),
        ("**a ", ""),
        ("[", "]"),
        ("[", "](x)"),
        ("*_", "_*"),
        ("~~", ""),
        ("`", ""),
        ("![", "](x)"),
        ("<b>", "</b>"),
    ] {
        on_small_stack(move || {
            let text = format!("{}a{}", open.repeat(DEEP), close.repeat(DEEP));
            kritzl_core::markdown_doc::parse(&text);
            kritzl_core::markdown::outline(&text);
        });
    }
    on_small_stack(|| {
        let text: String = (0..3000)
            .map(|i| format!("{}- a\n", " ".repeat(i)))
            .collect();
        kritzl_core::markdown_doc::parse(&text);
    });
}

#[test]
fn nested_formula() {
    for (open, close) in [
        ("(", ")"),
        ("sqrt(", ")"),
        ("\\frac{", "}{1}"),
        ("-", ""),
        ("2^", ""),
        ("a/", ""),
        ("√", ""),
        ("x_", ""),
        ("a(", ")"),
        ("1/abcd_(", ")"),
        ("|a", "|"),
        ("Σ_", ""),
        ("[", "]"),
        ("{", "}"),
    ] {
        on_small_stack(move || {
            let text = format!("{}1{}", open.repeat(DEEP), close.repeat(DEEP));
            kritzl_core::formula_text::parse(&text);
        });
    }
}

#[test]
fn nested_table_formula() {
    for (open, close) in [("(", ")"), ("SUM(", ")"), ("-", ""), ("1+", ""), ("2^", "")] {
        on_small_stack(move || {
            let text = format!("{}1{}", open.repeat(DEEP), close.repeat(DEEP));
            kritzl_core::linked_table::formula::parse(&text);
        });
    }
}

#[test]
fn nested_signal_text() {
    for (open, close) in [("(", ")"), ("sin(", ")"), ("-", ""), ("2*", "")] {
        on_small_stack(move || {
            let text = format!("{}t{}", open.repeat(DEEP), close.repeat(DEEP));
            kritzl_core::typed_signal::read(&text);
            kritzl_core::impulses::parse(&text);
        });
    }
}

#[cfg(all(feature = "inkml", feature = "xournal", feature = "excalidraw"))]
#[test]
fn nested_import_files() {
    on_small_stack(|| {
        let xml = format!(
            "<ink xmlns=\"http://www.w3.org/2003/InkML\">{}{}</ink>",
            "<traceGroup>".repeat(DEEP),
            "</traceGroup>".repeat(DEEP)
        );
        import("inkml", "a.inkml", xml.into_bytes());
    });
    on_small_stack(|| {
        let xml = format!(
            "<xournal>{}{}</xournal>",
            "<page>".repeat(DEEP),
            "</page>".repeat(DEEP)
        );
        import("xournalpp", "a.xopp", xml.into_bytes());
    });
    on_small_stack(|| {
        let json = format!("{}{}", "[".repeat(DEEP), "]".repeat(DEEP));
        import("excalidraw", "a.excalidraw", json.into_bytes());
    });
}

/// Damaged copies of real files: every reader answers with an error or a notebook, never with a panic.
#[cfg(all(feature = "inkml", feature = "excalidraw", feature = "pdf"))]
#[test]
fn damaged_files() {
    let examples = concat!(env!("CARGO_MANIFEST_DIR"), "/../claude/beispiele/");
    let mut seed = 1u32;
    let mut random = move |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize % below.max(1)
    };
    let odd = [
        "-1",
        "0",
        "1e308",
        "-1e308",
        "NaN",
        "null",
        "99999999999999999999",
        "\"\"",
        "[]",
        "{}",
    ];
    for (id, file) in [
        ("inkml", "svg-inkml/Beispiel InkML-Export.inkml"),
        ("excalidraw", "excalidraw/Beispiel Excalidraw.excalidraw"),
        ("pdf", "pdf-kommentare/Beispiel PDF mit Notizen.pdf"),
    ] {
        let bytes = std::fs::read(format!("{examples}{file}")).unwrap();
        for round in 0..60 {
            let mut bytes = bytes.clone();
            for _ in 0..1 + round % 4 {
                let at = random(bytes.len());
                match round % 3 {
                    0 => bytes.truncate(at.max(1)),
                    1 => bytes[at] = random(256) as u8,
                    _ => {
                        // Replaces a number by an odd one.
                        if let Some(start) = (at..bytes.len()).find(|&i| bytes[i].is_ascii_digit())
                        {
                            let end = (start..bytes.len())
                                .find(|&i| !bytes[i].is_ascii_digit())
                                .unwrap_or(bytes.len());
                            let new = odd[random(odd.len())].bytes();
                            bytes.splice(start..end, new);
                        }
                    }
                }
            }
            import(id, file, bytes);
        }
    }
}

/// Named targets in a tree that branches again and again into the same nodes: a small file with billions of ways
/// through it.
#[cfg(feature = "pdf")]
#[test]
fn a_pdf_with_endless_named_targets() {
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R /Names << /Dests 4 0 R >> >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Annots [<< /Type /Annot /Subtype /Link /Rect [0 0 9 9] /Dest (x) >>] >>".into(),
    ];
    for node in 5..19 {
        objects.push(format!(
            "<< /Kids [{}] >>",
            format!("{node} 0 R ").repeat(12)
        ));
    }
    objects.push("<< /Names [] >>".into());
    let mut pdf = String::from("%PDF-1.4\n");
    let mut places = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        places.push(pdf.len());
        pdf += &format!("{} 0 obj\n{object}\nendobj\n", i + 1);
    }
    let (table, count) = (pdf.len(), objects.len() + 1);
    pdf += &format!("xref\n0 {count}\n0000000000 65535 f \n");
    for place in places {
        pdf += &format!("{place:010} 00000 n \n");
    }
    pdf += &format!("trailer\n<< /Size {count} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n");
    assert!(kritzl_core::pdf_nav::links(std::sync::Arc::new(pdf.into_bytes())).is_ok());
}
