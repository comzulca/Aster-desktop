use super::zip::MAX_ARCHIVE;
use super::*;
use serde_json::{json, Value};

fn sample() -> Value {
    json!({
        "version": 1,
        "title": "Revisión & control",
        "subtitle": "Entrega",
        "author": "Equipo de revisión",
        "paper": "a4",
        "theme": "report",
        "blocks": [
            {"kind":"heading", "level":2, "runs":[{"kind":"text","text":"Resumen"}]},
            {"kind":"paragraph", "runs":[{"kind":"text","text":"<img src='https://example.test/pixel'> é 🚀 & "},{"kind":"bold","text":"aprobado"},{"kind":"code","text":"a\tb"}]},
            {"kind":"list", "ordered":true, "start":4, "items":[[{"kind":"text","text":"Próximo paso"}]]},
            {"kind":"table", "headers":[[{"kind":"text","text":"Control"}],[{"kind":"text","text":"Importe"}]],
                "alignments":["left","right"],"rows":[[[{"kind":"text","text":"Primer caso"}],[]]]}
        ]
    })
}

fn parse(value: Value) -> WordExport {
    serde_json::from_value(value).unwrap()
}

#[test]
fn deterministic_package_contains_only_expected_parts_and_escaped_content() {
    let document = parse(sample());
    let archive = document.archive().unwrap();
    assert_eq!(archive, document.archive().unwrap());
    assert!(archive.starts_with(b"PK\x03\x04"));
    let readable = String::from_utf8_lossy(&archive);
    assert!(readable.contains("Revisión &amp; control"));
    assert!(readable.contains("&lt;img src='https://example.test/pixel'&gt;"));
    assert!(readable.contains("<w:tab/>"));
    assert!(!readable.contains("<img"));
    for forbidden in [
        "TargetMode=",
        "vbaProject",
        "altChunk",
        "oleObject",
        "http://example.test",
    ] {
        assert!(!readable.contains(forbidden), "{forbidden}");
    }
}

#[test]
fn package_retains_styles_numbering_dimensions_and_repeating_headers() {
    let document = parse(sample());
    let (main, numbering) = document.document_parts();
    assert!(main.contains(r#"<w:pStyle w:val="Heading1"/>"#));
    assert!(main.contains(r#"<w:pgSz w:w="11906" w:h="16838"/>"#));
    assert!(main.contains(r#"<w:jc w:val="right"/>"#));
    assert!(main.contains("<w:tblHeader/>"));
    assert!(numbering.contains(r#"<w:startOverride w:val="4"/>"#));
    assert!(footer().contains(r#"<w:fldSimple w:instr="PAGE">"#));
    let mut alternate = sample();
    alternate["paper"] = json!("letter");
    alternate["theme"] = json!("brief");
    let alternate = parse(alternate);
    assert!(alternate
        .document_parts()
        .0
        .contains(r#"<w:pgSz w:w="12240" w:h="15840"/>"#));
    assert!(styles(alternate.theme).contains("16554D"));
}

#[test]
fn ipc_rejects_path_bytes_consent_markup_and_new_block_or_run_kinds() {
    for key in [
        "path",
        "destination",
        "archive",
        "confirmation",
        "relationships",
    ] {
        let mut value = sample();
        value[key] = json!("untrusted");
        assert!(serde_json::from_value::<WordExport>(value).is_err());
    }
    for (block, key, injected) in [
        (0, "xml", json!("<w:p/>")),
        (1, "kind", json!("object")),
        (1, "runs", json!([{"kind":"field","text":"INCLUDEPICTURE"}])),
        (2, "source", json!("network")),
    ] {
        let mut value = sample();
        value["blocks"][block][key] = injected;
        assert!(serde_json::from_value::<WordExport>(value).is_err());
    }
}

#[test]
fn refuses_invalid_version_empty_content_and_invalid_formats() {
    for (key, invalid) in [
        ("version", json!(2)),
        ("title", json!("   ")),
        ("author", json!("line\nbreak")),
        ("subtitle", json!("invalid\0")),
        ("blocks", json!([])),
    ] {
        let mut value = sample();
        value[key] = invalid;
        assert_eq!(parse(value).archive().unwrap_err(), INVALID);
    }
    let mut value = sample();
    value["paper"] = json!("custom");
    assert!(serde_json::from_value::<WordExport>(value).is_err());
}

#[test]
fn rejects_invalid_table_list_structure_control_characters_and_content_overflow() {
    for (index, key, invalid) in [
        (0, "level", json!(1)),
        (1, "runs", json!([{"kind":"text","text":"\u{ffff}"}])),
        (2, "start", json!(1000)),
        (2, "items", json!([[]])),
        (3, "rows", json!([[[]]])),
        (3, "alignments", json!(["right"])),
        (3, "headers", json!([[], [{"kind":"text","text":"Other"}]])),
    ] {
        let mut value = sample();
        value["blocks"][index][key] = invalid;
        assert_eq!(parse(value).archive().unwrap_err(), INVALID);
    }
    let mut value = sample();
    value["blocks"][1]["runs"] = json!([{"kind":"text", "text":"a".repeat(MAX_BODY)}]);
    assert_eq!(parse(value).archive().unwrap_err(), INVALID);
}

#[test]
fn archive_accepts_a_full_valid_body_and_bounds_archive_sizes() {
    let mut value = sample();
    value["blocks"] =
        json!([{"kind":"paragraph","runs":[{"kind":"text","text":"&".repeat(MAX_BODY)}]}]);
    let bytes = parse(value).archive().unwrap();
    assert!(bytes.len() < MAX_ARCHIVE);
    assert!(zip::store(&[("fixed.xml", &"x".repeat(MAX_ARCHIVE))]).is_none());
}
