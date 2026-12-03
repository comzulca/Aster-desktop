use super::*;
use serde_json::{json, Value};

fn sample() -> Value {
    json!({
        "version":1, "title":"Informe & control", "theme":"report",
        "sheets":[
            {"name":"Equipo's & Área", "columns":[
                {"label":"Referencia","format":"text","summary":"count"},
                {"label":"Importe","format":"eur","summary":"sum"},
                {"label":"Avance","format":"percentage","summary":"average"},
                {"label":"Fecha","format":"date","summary":"none"}
            ], "rows":[
                ["001","125.25","25%","2024-02-29"],
                ["=WEBSERVICE(\"https://example.test\")","-10.50","", "1900-03-01"],
                ["_x000D_ <literal>","","75",""]
            ]},
            {"name":"Indicadores","columns":[{"label":"Pendiente","format":"number","summary":"average"}],"rows":[[""]]}
        ]
    })
}

fn parse(value: Value) -> WorkbookExport {
    serde_json::from_value(value).unwrap()
}

#[test]
fn excel_stores_typed_data_fixed_formula_ranges_and_cached_values() {
    let document = parse(sample());
    let bytes = document.archive().unwrap();
    assert_eq!(bytes, document.archive().unwrap());
    assert!(bytes.starts_with(b"PK\x03\x04"));
    let package = String::from_utf8_lossy(&bytes);
    for part in [
        "<f>COUNTA(A4:A6)</f><v>3</v>",
        "<f>SUM(B4:B6)</f><v>114.75</v>",
        "<f>IF(COUNT(C4:C6)=0,0,AVERAGE(C4:C6))</f><v>0.5</v>",
        "<f>IF(COUNT(A4:A4)=0,0,AVERAGE(A4:A4))</f><v>0</v>",
        r#"ySplit="3" topLeftCell="A4""#,
        r#"autoFilter ref="A3:D6""#,
        r#"orientation="landscape" fitToWidth="1""#,
        "'Equipo&apos;&apos;s &amp; Área'!$3:$3",
    ] {
        assert!(package.contains(part), "{part}");
    }
}

#[test]
fn excel_captures_formula_shaped_and_xml_sensitive_data_as_literal_strings() {
    let bytes = parse(sample()).archive().unwrap();
    let package = String::from_utf8_lossy(&bytes);
    assert!(package.contains("=WEBSERVICE(&quot;https://example.test&quot;)"));
    assert!(package.contains("_x005F_x000D_ &lt;literal&gt;"));
    assert!(package.contains(">001</t>"));
    for forbidden in [
        "<f>WEBSERVICE",
        "<literal>",
        "TargetMode",
        "externalLink",
        "vbaProject",
        "calcChain",
    ] {
        assert!(!package.contains(forbidden), "{forbidden}");
    }
}

#[test]
fn excel_validator_rejects_executable_or_authority_fields() {
    for field in ["path", "archive", "approved", "workbookXml", "formula"] {
        let mut value = sample();
        value[field] = json!("untrusted");
        assert!(serde_json::from_value::<WorkbookExport>(value).is_err());
    }
    for style in ["untrusted", "javascript"] {
        let mut value = sample();
        value["sheets"][0]["columns"][0]["format"] = json!(style);
        assert!(serde_json::from_value::<WorkbookExport>(value).is_err());
    }
}

#[test]
fn excel_rejects_invalid_or_duplicate_sheet_names_and_invalid_column_formats() {
    for name in [
        "",
        "'leading",
        "trailing'",
        "a/b",
        "a[b",
        "History",
        "equipo's & área",
        "name\nnewline",
    ] {
        let mut value = sample();
        value["sheets"][1]["name"] = json!(name);
        assert_eq!(parse(value).archive().unwrap_err(), INVALID);
    }
    let mut value = sample();
    value["sheets"][0]["columns"][0]["summary"] = json!("sum");
    assert_eq!(parse(value).archive().unwrap_err(), INVALID);
}

#[test]
fn excel_enforces_date_and_number_domains_without_coercion() {
    assert_eq!(date_serial("1900-01-01"), Ok(1.0));
    assert_eq!(date_serial("1900-02-28"), Ok(59.0));
    assert_eq!(date_serial("1900-03-01"), Ok(61.0));
    assert_eq!(date_serial("2024-02-29"), Ok(45_351.0));
    for value in [
        " 1",
        "01",
        "1e2",
        "NaN",
        "123456789012",
        "0.12345",
        "1.",
        "1,50",
        "+2",
    ] {
        assert!(decimal(value, false).is_err(), "{value}");
    }
    for value in [
        "1900-02-29",
        "2025-02-29",
        "1899-12-31",
        "2026-1-02",
        "2026-13-01",
        "2026-00-00",
    ] {
        assert!(date_serial(value).is_err(), "{value}");
    }
    assert_eq!(decimal("12.5%", true), Ok(0.125));
    assert_eq!(decimal("12.5", true), Ok(0.125));
}

#[test]
fn excel_preserves_blank_rows_and_header_only_sheets_without_circular_formulas() {
    let mut value = sample();
    value["sheets"][0]["rows"] = json!([]);
    value["sheets"][1]["rows"] = json!([]);
    let bytes = parse(value).archive().unwrap();
    let package = String::from_utf8_lossy(&bytes);
    assert!(package.contains(r#"autoFilter ref="A3:D3""#));
    assert!(!package.contains("<f>"));
}

#[test]
fn excel_rejects_oversized_text_and_width_mismatches() {
    for rows in [
        json!([["wrong width"]]),
        json!([["\0", "1", "2", "2000-01-01"]]),
        json!([["x".repeat(241), "", "", ""]]),
    ] {
        let mut value = sample();
        value["sheets"][0]["rows"] = rows;
        assert_eq!(parse(value).archive().unwrap_err(), INVALID);
    }
    let mut value = sample();
    let row = json!(["x".repeat(240), "1", "2", "2000-01-01"]);
    value["sheets"][0]["rows"] = json!(vec![row.clone(); MAX_ROWS]);
    value["sheets"][1] = value["sheets"][0].clone();
    value["sheets"][1]["name"] = json!("Another");
    assert_eq!(parse(value).archive().unwrap_err(), INVALID);
}

#[test]
fn excel_accounts_for_headers_even_when_a_sheet_has_no_data_rows() {
    let text = json!("x".repeat(240));
    let mut book = json!({
        "version":1, "title":"Control", "theme":"tracker",
        "sheets":[{"name":"Datos", "columns":[
            {"label":"A","format":"text","summary":"none"}, {"label":"B","format":"text","summary":"none"}
        ], "rows":vec![json!([text.clone(), text]); 208]}]
    });
    assert!(parse(book.clone()).archive().is_ok());
    book["sheets"].as_array_mut().unwrap().push(json!({
        "name":"Plantilla", "columns":[
            {"label":"a".repeat(64),"format":"text","summary":"none"},
            {"label":"b".repeat(64),"format":"text","summary":"none"},
            {"label":"c".repeat(64),"format":"text","summary":"none"}
        ], "rows":[]
    }));
    assert_eq!(parse(book).archive().unwrap_err(), INVALID);
}
