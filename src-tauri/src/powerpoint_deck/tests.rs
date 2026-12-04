use super::*;
use serde_json::{json, Value};

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAYAAAD0In+KAAAAEUlEQVR4nGMUzy//z8DAwAAAC5gB/mhrexAAAAAASUVORK5CYII=";

fn deck() -> Value {
    json!({
        "version":1, "title":"Revisión & control", "theme":"executive",
        "slides":[
            {"layout":"cover","title":"Revisión & control","subtitle":"Informe mensual"},
            {"layout":"bullets","title":"Hallazgos","bullets":["<img src='https://example.test/content'>","Mantener revisión local"]},
            {"layout":"table","title":"Control","headers":["Acción","Estado"],"rows":[["Revisar","Completo"],["Archivar",""]]},
            {"layout":"chart","title":"Cumplimiento","series":"Revisión","points":[{"label":"Primera","value":32},{"label":"Segunda","value":48.5}]},
            {"layout":"picture","title":"Flujo de trabajo","picture":{"png":PNG,"width":2,"height":1},"alt":"Flujo & revisión","caption":"Proceso aprobado"}
        ]
    })
}

fn parse(value: Value) -> DeckExport {
    serde_json::from_value(value).unwrap()
}

fn admit_known_picture(_: &Picture, bytes: &[u8]) -> Result<()> {
    if bytes == STANDARD.decode(PNG).unwrap() {
        Ok(())
    } else {
        Err(INVALID_PICTURE)
    }
}

#[test]
fn pptx_is_deterministic_and_preserves_editable_objects_and_fixed_relationships() {
    let input = parse(deck());
    let (bytes, review) = input.archive(admit_known_picture).unwrap();
    assert!(bytes.starts_with(b"PK\x03\x04"));
    assert_eq!(
        (bytes.clone(), review.clone()),
        input.archive(admit_known_picture).unwrap()
    );
    let text = String::from_utf8_lossy(&bytes);
    for expected in [
        r#"cx="12192000" cy="6858000" type="screen16x9""#,
        "<a:buChar",
        "<a:tbl>",
        "<c:barChart>",
        r#"<c:showCatName val="0"/><c:showSerName val="0"/>"#,
        "Data!$B$2:$B$3",
        "ppt/embeddings/data4.xlsx",
        "ppt/media/image5.png",
        "descr=\"Flujo &amp; revisión\"",
    ] {
        assert!(text.contains(expected), "{expected}");
    }
    assert!(!text.contains("TargetMode"));
    assert_eq!(review["slides"][4]["picture"]["width"], 2);
    assert_eq!(
        review["slides"][4]["picture"]["sha256"]
            .as_str()
            .unwrap()
            .len(),
        64
    );
    assert!(review["slides"][4]["picture"].get("png").is_none());
}

#[test]
fn pptx_escapes_slide_input_and_never_interprets_markup_as_elements() {
    let (bytes, _) = parse(deck()).archive(admit_known_picture).unwrap();
    let xml = String::from_utf8_lossy(&bytes);
    assert!(xml.contains("&lt;img src=&apos;https://example.test/content&apos;&gt;"));
    assert!(xml.contains("Revisión &amp; control"));
    assert!(!xml.contains("<img"));
    assert!(!xml.contains("vbaProject"));
    assert!(!xml.contains("<a:hlinkClick"));
}

#[test]
fn pptx_dto_rejects_caller_paths_approvals_and_unrecognised_shapes() {
    for field in ["path", "approval", "archive", "relationships"] {
        let mut value = deck();
        value[field] = json!(true);
        assert!(serde_json::from_value::<DeckExport>(value).is_err());
    }
    let mut invalid = deck();
    invalid["slides"][0]["xml"] = json!("<p:untrusted/>");
    assert!(serde_json::from_value::<DeckExport>(invalid).is_err());
    let mut invalid = deck();
    invalid["slides"][0]["layout"] = json!("executable");
    assert!(serde_json::from_value::<DeckExport>(invalid).is_err());
}

#[test]
fn pptx_rejects_invalid_text_layout_capacity_and_chart_numbers() {
    let originals = deck();
    for value in [json!(-1), json!(10_000_000.00), json!(0.001)] {
        let mut candidate = originals.clone();
        candidate["slides"][3]["points"][0]["value"] = value;
        assert_eq!(
            parse(candidate).archive(admit_known_picture).unwrap_err(),
            INVALID
        );
    }
    let mut candidate = originals.clone();
    candidate["slides"][2]["rows"][0] = json!(["one column"]);
    assert_eq!(
        parse(candidate).archive(admit_known_picture).unwrap_err(),
        INVALID
    );
    let mut candidate = originals.clone();
    candidate["slides"][0]["title"] = json!("x".repeat(81));
    assert_eq!(
        parse(candidate).archive(admit_known_picture).unwrap_err(),
        INVALID
    );
    let mut candidate = originals.clone();
    candidate["slides"][1]["bullets"] = json!(["bad\0text"]);
    assert_eq!(
        parse(candidate).archive(admit_known_picture).unwrap_err(),
        INVALID
    );
    let mut candidate = originals.clone();
    candidate["slides"] = json!(vec![originals["slides"][0].clone(); 21]);
    assert_eq!(
        parse(candidate).archive(admit_known_picture).unwrap_err(),
        INVALID
    );
}

#[test]
fn pptx_validates_picture_input_before_using_the_restricted_worker() {
    use std::cell::Cell;
    let calls = Cell::new(0);
    let reject = |_: &Picture, _: &[u8]| {
        calls.set(calls.get() + 1);
        Err(INVALID_PICTURE)
    };
    let mut wrong = deck();
    wrong["slides"][4]["picture"]["width"] = json!(3);
    assert_eq!(parse(wrong).archive(reject).unwrap_err(), INVALID_PICTURE);
    assert_eq!(calls.get(), 0);
    let mut wrong = deck();
    wrong["slides"][4]["picture"]["png"] = json!("a".repeat(MAX_IMAGE_BYTES * 2));
    assert_eq!(parse(wrong).archive(reject).unwrap_err(), INVALID_PICTURE);
    assert_eq!(calls.get(), 0);
    assert_eq!(parse(deck()).archive(reject).unwrap_err(), INVALID_PICTURE);
    assert_eq!(calls.get(), 1);
}

#[test]
fn pptx_image_limit_precedes_worker_dispatch_and_picker_validates_dimensions() {
    let picture = deck()["slides"][4].clone();
    let extra =
        json!({ "version":1, "title":"Example","theme":"editorial","slides":vec![picture; 5] });
    let forbidden = |_: &Picture, _: &[u8]| panic!("worker should not dispatch");
    assert_eq!(
        parse(extra).archive(forbidden).unwrap_err(),
        INVALID_PICTURE
    );
    let bytes = STANDARD.decode(PNG).unwrap();
    assert_eq!(Picture::canonical(&bytes, 2, 1).unwrap().png, PNG);
    assert!(Picture::canonical(&bytes, 1, 2).is_err());
}
