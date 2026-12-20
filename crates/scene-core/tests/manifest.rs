//! Manifest parsing, structural and semantic rules (handover §3.1), and the
//! agreement between `scene-v1.schema.json` and the runtime structural checks
//! (handover §3.4, Appendix A).

mod common;

use scene_core::manifest::{Sampling, parse_manifest};
use scene_core::{Code, validate_manifest_bytes};
use serde_json::{Value, json};

/// Sets the value at a JSON pointer, creating the final key or replacing the index.
fn with(mut value: Value, pointer: &str, new: Value) -> Value {
    let (parent, last) = pointer.rsplit_once('/').unwrap();
    match value.pointer_mut(parent).unwrap() {
        Value::Object(map) => {
            map.insert(last.to_owned(), new);
        }
        Value::Array(items) => items[last.parse::<usize>().unwrap()] = new,
        _ => panic!("parent is not a container"),
    }
    value
}

/// Removes the value at a JSON pointer.
fn without(mut value: Value, pointer: &str) -> Value {
    let (parent, last) = pointer.rsplit_once('/').unwrap();
    match value.pointer_mut(parent).unwrap() {
        Value::Object(map) => {
            map.remove(last);
        }
        Value::Array(items) => {
            items.remove(last.parse::<usize>().unwrap());
        }
        _ => panic!("parent is not a container"),
    }
    value
}

fn layer(id: &str) -> Value {
    json!({"id": id, "type": "image", "file": "foreground.png", "x": 0, "y": 0, "opacity": 1})
}

fn cycle(first: u32, last: u32) -> Value {
    json!({"first": first, "last": last, "step_ms": 125, "direction": "forward", "interpolation": "step"})
}

/// Expected outcome: `None` is valid; otherwise the code, field path and message
/// key that must appear among the diagnostics.
type Expected = Option<(Code, &'static str, &'static str)>;

struct Case {
    name: &'static str,
    manifest: Value,
    expected: Expected,
}

fn case(name: &'static str, manifest: Value, expected: Expected) -> Case {
    Case {
        name,
        manifest,
        expected,
    }
}

fn bad(code: Code, path: &'static str, key: &'static str) -> Expected {
    Some((code, path, key))
}

use Code::{InvalidManifest as IM, InvalidPath as IP, ResourceLimit as RL};

/// Every JSON fixture. Each validation branch has at least one passing and one
/// failing case. This table is also the input of the schema agreement test.
fn cases() -> Vec<Case> {
    let e = common::normative_example;
    let sixteen: Vec<Value> = (0..16).map(|index| layer(&format!("l{index}"))).collect();
    let mut seventeen = sixteen.clone();
    seventeen.push(layer("l16"));
    let thirty_two: Vec<Value> = (0..32)
        .map(|index| cycle(index * 2, index * 2 + 1))
        .collect();
    let mut thirty_three = thirty_two.clone();
    thirty_three.push(cycle(100, 101));

    vec![
        // Normative example and accepted boundaries.
        case("normative example", e(), None),
        case("title 1 code point", with(e(), "/title", json!("H")), None),
        case(
            "title 120 multi-byte code points",
            with(e(), "/title", json!("é".repeat(120))),
            None,
        ),
        case(
            "author 120",
            with(e(), "/author", json!("a".repeat(120))),
            None,
        ),
        case(
            "license 160",
            with(e(), "/license", json!("l".repeat(160))),
            None,
        ),
        case(
            "source 512 URL",
            with(
                e(),
                "/source",
                json!(format!("https://example.invalid/{}", "s".repeat(488))),
            ),
            None,
        ),
        case("version as 1.0", with(e(), "/version", json!(1.0)), None),
        case(
            "canvas at pixel ceiling",
            with(
                with(e(), "/canvas/width", json!(8192)),
                "/canvas/height",
                json!(4096),
            ),
            None,
        ),
        case(
            "background lower case",
            with(e(), "/canvas/background", json!("#11a6f9")),
            None,
        ),
        case(
            "sampling linear",
            with(e(), "/canvas/sampling", json!("linear")),
            None,
        ),
        case(
            "sixteen layers",
            with(e(), "/layers", Value::Array(sixteen)),
            None,
        ),
        case(
            "x and y at bounds",
            with(
                with(e(), "/layers/0/x", json!(-8192)),
                "/layers/0/y",
                json!(8192),
            ),
            None,
        ),
        case("opacity 0", with(e(), "/layers/2/opacity", json!(0)), None),
        case(
            "thirty-two cycles",
            with(e(), "/layers/0/cycles", Value::Array(thirty_two)),
            None,
        ),
        case(
            "step_ms bounds",
            with(
                with(e(), "/layers/0/cycles/0/step_ms", json!(16)),
                "/layers/0/cycles/1/step_ms",
                json!(60000),
            ),
            None,
        ),
        case(
            "adjacent cycles do not overlap",
            with(e(), "/layers/0/cycles/1", cycle(40, 47)),
            None,
        ),
        case(
            "nested file path",
            with(e(), "/layers/2/file", json!("art/foreground.png")),
            None,
        ),
        case(
            "x written as 1e2",
            with(e(), "/layers/0/x", serde_json::from_str("1e2").unwrap()),
            None,
        ),
        case(
            "title of 120 astral code points",
            with(e(), "/title", json!("🌊".repeat(120))),
            None,
        ),
        case(
            "title of 121 astral code points",
            with(e(), "/title", json!("🌊".repeat(121))),
            bad(IM, "title", "field.length"),
        ),
        case(
            "x as huge integer",
            with(
                e(),
                "/layers/0/x",
                serde_json::from_str("18446744073709551616").unwrap(),
            ),
            bad(IM, "layers[0].x", "field.range"),
        ),
        // Root.
        case(
            "root is an array",
            json!([]),
            bad(IM, "manifest", "field.type"),
        ),
        case(
            "unknown root field",
            with(e(), "/extra", json!(1)),
            bad(IM, "manifest", "field.unknown"),
        ),
        case(
            "version 2",
            with(e(), "/version", json!(2)),
            bad(Code::UnsupportedVersion, "version", "version.unsupported"),
        ),
        case(
            "version 0",
            with(e(), "/version", json!(0)),
            bad(Code::UnsupportedVersion, "version", "version.unsupported"),
        ),
        case(
            "version string",
            with(e(), "/version", json!("1")),
            bad(IM, "version", "field.type"),
        ),
        case(
            "version 1.5",
            with(e(), "/version", json!(1.5)),
            bad(IM, "version", "field.type"),
        ),
        case(
            "version missing",
            without(e(), "/version"),
            bad(IM, "version", "field.required"),
        ),
        // Text fields.
        case(
            "title 121 code points",
            with(e(), "/title", json!("é".repeat(121))),
            bad(IM, "title", "field.length"),
        ),
        case(
            "title empty",
            with(e(), "/title", json!("")),
            bad(IM, "title", "field.length"),
        ),
        case(
            "title missing",
            without(e(), "/title"),
            bad(IM, "title", "field.required"),
        ),
        case(
            "title number",
            with(e(), "/title", json!(7)),
            bad(IM, "title", "field.type"),
        ),
        case(
            "author 121",
            with(e(), "/author", json!("a".repeat(121))),
            bad(IM, "author", "field.length"),
        ),
        case(
            "author empty",
            with(e(), "/author", json!("")),
            bad(IM, "author", "field.length"),
        ),
        case(
            "license 161",
            with(e(), "/license", json!("l".repeat(161))),
            bad(IM, "license", "field.length"),
        ),
        case(
            "source 513",
            with(e(), "/source", json!("s".repeat(513))),
            bad(IM, "source", "field.length"),
        ),
        // Canvas.
        case(
            "canvas missing",
            without(e(), "/canvas"),
            bad(IM, "canvas", "field.required"),
        ),
        case(
            "canvas not object",
            with(e(), "/canvas", json!(1)),
            bad(IM, "canvas", "field.type"),
        ),
        case(
            "unknown canvas field",
            with(e(), "/canvas/depth", json!(8)),
            bad(IM, "canvas", "field.unknown"),
        ),
        case(
            "width 0",
            with(e(), "/canvas/width", json!(0)),
            bad(IM, "canvas.width", "field.range"),
        ),
        case(
            "width 8193",
            with(e(), "/canvas/width", json!(8193)),
            bad(IM, "canvas.width", "field.range"),
        ),
        case(
            "height fractional",
            with(e(), "/canvas/height", json!(360.5)),
            bad(IM, "canvas.height", "field.type"),
        ),
        case(
            "canvas 8192 x 8192",
            with(
                with(e(), "/canvas/width", json!(8192)),
                "/canvas/height",
                json!(8192),
            ),
            bad(RL, "canvas", "canvas.pixels"),
        ),
        case(
            "background with alpha",
            with(e(), "/canvas/background", json!("#11162980")),
            bad(IM, "canvas.background", "field.format"),
        ),
        case(
            "background short",
            with(e(), "/canvas/background", json!("#11162")),
            bad(IM, "canvas.background", "field.format"),
        ),
        case(
            "background without hash",
            with(e(), "/canvas/background", json!("1116290")),
            bad(IM, "canvas.background", "field.format"),
        ),
        case(
            "background non-hex",
            with(e(), "/canvas/background", json!("#GG1629")),
            bad(IM, "canvas.background", "field.format"),
        ),
        case(
            "sampling cubic",
            with(e(), "/canvas/sampling", json!("cubic")),
            bad(IM, "canvas.sampling", "field.enum"),
        ),
        case(
            "sampling missing",
            without(e(), "/canvas/sampling"),
            bad(IM, "canvas.sampling", "field.required"),
        ),
        // Layer list.
        case(
            "layers empty",
            with(e(), "/layers", json!([])),
            bad(IM, "layers", "field.range"),
        ),
        case(
            "seventeen layers",
            with(e(), "/layers", Value::Array(seventeen)),
            bad(RL, "layers", "layers.count"),
        ),
        case(
            "layers not array",
            with(e(), "/layers", json!({})),
            bad(IM, "layers", "field.type"),
        ),
        case(
            "layer not object",
            with(e(), "/layers/1", json!("ferry")),
            bad(IM, "layers[1]", "field.type"),
        ),
        case(
            "unknown layer field",
            with(e(), "/layers/0/blend", json!("add")),
            bad(IM, "layers[0]", "field.unknown"),
        ),
        case(
            "duplicate layer id",
            with(e(), "/layers/2/id", json!("harbour")),
            bad(IM, "layers[2].id", "layer.id_duplicate"),
        ),
        case(
            "id with space",
            with(e(), "/layers/1/id", json!("a b")),
            bad(IM, "layers[1].id", "field.format"),
        ),
        case(
            "id 65 characters",
            with(e(), "/layers/1/id", json!("a".repeat(65))),
            bad(IM, "layers[1].id", "field.format"),
        ),
        case(
            "id empty",
            with(e(), "/layers/1/id", json!("")),
            bad(IM, "layers[1].id", "field.format"),
        ),
        case(
            "id non-ASCII",
            with(e(), "/layers/1/id", json!("fähre")),
            bad(IM, "layers[1].id", "field.format"),
        ),
        case(
            "id trailing newline",
            with(e(), "/layers/1/id", json!("ferry\n")),
            bad(IM, "layers[1].id", "field.format"),
        ),
        case(
            "type video",
            with(e(), "/layers/2/type", json!("video")),
            bad(IM, "layers[2].type", "field.enum"),
        ),
        case(
            "type missing",
            without(e(), "/layers/2/type"),
            bad(IM, "layers[2].type", "field.required"),
        ),
        case(
            "file empty",
            with(e(), "/layers/2/file", json!("")),
            bad(IM, "layers[2].file", "field.length"),
        ),
        case(
            "file 201 code points",
            with(e(), "/layers/2/file", json!("é".repeat(201))),
            bad(IM, "layers[2].file", "field.length"),
        ),
        case(
            "file missing",
            without(e(), "/layers/2/file"),
            bad(IM, "layers[2].file", "field.required"),
        ),
        case(
            "x 8193",
            with(e(), "/layers/0/x", json!(8193)),
            bad(IM, "layers[0].x", "field.range"),
        ),
        case(
            "y -8193",
            with(e(), "/layers/0/y", json!(-8193)),
            bad(IM, "layers[0].y", "field.range"),
        ),
        case(
            "x fractional",
            with(e(), "/layers/0/x", json!(1.5)),
            bad(IM, "layers[0].x", "field.type"),
        ),
        case(
            "y missing",
            without(e(), "/layers/1/y"),
            bad(IM, "layers[1].y", "field.required"),
        ),
        case(
            "opacity 1.5",
            with(e(), "/layers/2/opacity", json!(1.5)),
            bad(IM, "layers[2].opacity", "field.range"),
        ),
        case(
            "opacity negative",
            with(e(), "/layers/2/opacity", json!(-0.1)),
            bad(IM, "layers[2].opacity", "field.range"),
        ),
        case(
            "opacity string",
            with(e(), "/layers/2/opacity", json!("1")),
            bad(IM, "layers[2].opacity", "field.type"),
        ),
        // Paths (semantic: the schema checks only the length).
        case(
            "path parent traversal",
            with(e(), "/layers/2/file", json!("../secret.png")),
            bad(IP, "layers[2].file", "path.dot_component"),
        ),
        case(
            "path dot component",
            with(e(), "/layers/2/file", json!("./foreground.png")),
            bad(IP, "layers[2].file", "path.dot_component"),
        ),
        case(
            "path absolute",
            with(e(), "/layers/2/file", json!("/etc/foreground.png")),
            bad(IP, "layers[2].file", "path.absolute"),
        ),
        case(
            "path backslash",
            with(e(), "/layers/2/file", json!("art\\foreground.png")),
            bad(IP, "layers[2].file", "path.backslash"),
        ),
        case(
            "path control character",
            with(e(), "/layers/2/file", json!("fore\u{1}ground.png")),
            bad(IP, "layers[2].file", "path.control_character"),
        ),
        case(
            "path NUL",
            with(e(), "/layers/2/file", json!("fore\u{0}ground.png")),
            bad(IP, "layers[2].file", "path.control_character"),
        ),
        case(
            "path empty component",
            with(e(), "/layers/2/file", json!("art//foreground.png")),
            bad(IP, "layers[2].file", "path.empty_component"),
        ),
        // Cycles.
        case(
            "cycles missing on indexed",
            without(e(), "/layers/0/cycles"),
            bad(IM, "layers[0].cycles", "field.required"),
        ),
        case(
            "cycles on image",
            with(e(), "/layers/2/cycles", json!([cycle(1, 2)])),
            bad(IM, "layers[2].cycles", "field.forbidden"),
        ),
        case(
            "cycles on apng",
            with(e(), "/layers/1/cycles", json!([cycle(1, 2)])),
            bad(IM, "layers[1].cycles", "field.forbidden"),
        ),
        case(
            "cycles empty",
            with(e(), "/layers/0/cycles", json!([])),
            bad(IM, "layers[0].cycles", "field.range"),
        ),
        case(
            "thirty-three cycles",
            with(e(), "/layers/0/cycles", Value::Array(thirty_three)),
            bad(IM, "layers[0].cycles", "field.range"),
        ),
        case(
            "cycle not object",
            with(e(), "/layers/0/cycles/0", json!(32)),
            bad(IM, "layers[0].cycles[0]", "field.type"),
        ),
        case(
            "unknown cycle field",
            with(e(), "/layers/0/cycles/0/phase", json!(0)),
            bad(IM, "layers[0].cycles[0]", "field.unknown"),
        ),
        case(
            "first 256",
            with(e(), "/layers/0/cycles/0/first", json!(256)),
            bad(IM, "layers[0].cycles[0].first", "field.range"),
        ),
        case(
            "last negative",
            with(e(), "/layers/0/cycles/0/last", json!(-1)),
            bad(IM, "layers[0].cycles[0].last", "field.range"),
        ),
        case(
            "step_ms 15",
            with(e(), "/layers/0/cycles/0/step_ms", json!(15)),
            bad(IM, "layers[0].cycles[0].step_ms", "field.range"),
        ),
        case(
            "step_ms 60001",
            with(e(), "/layers/0/cycles/0/step_ms", json!(60001)),
            bad(IM, "layers[0].cycles[0].step_ms", "field.range"),
        ),
        case(
            "step_ms missing",
            without(e(), "/layers/0/cycles/0/step_ms"),
            bad(IM, "layers[0].cycles[0].step_ms", "field.required"),
        ),
        case(
            "direction up",
            with(e(), "/layers/0/cycles/0/direction", json!("up")),
            bad(IM, "layers[0].cycles[0].direction", "field.enum"),
        ),
        case(
            "interpolation linear",
            with(e(), "/layers/0/cycles/0/interpolation", json!("linear")),
            bad(IM, "layers[0].cycles[0].interpolation", "field.enum"),
        ),
        case(
            "inverted range 40-40",
            with(e(), "/layers/0/cycles/0", cycle(40, 40)),
            bad(IM, "layers[0].cycles[0]", "cycle.order"),
        ),
        case(
            "inverted range 41-40",
            with(e(), "/layers/0/cycles/0", cycle(41, 40)),
            bad(IM, "layers[0].cycles[0]", "cycle.order"),
        ),
        case(
            "overlapping ranges",
            with(
                with(e(), "/layers/0/cycles/0", cycle(32, 39)),
                "/layers/0/cycles/1",
                cycle(36, 44),
            ),
            bad(IM, "layers[0].cycles[1]", "cycle.overlap"),
        ),
        case(
            "shared end index overlaps",
            with(e(), "/layers/0/cycles/1", cycle(39, 44)),
            bad(IM, "layers[0].cycles[1]", "cycle.overlap"),
        ),
    ]
}

fn check(name: &str, bytes: &[u8], expected: Expected) {
    let result = validate_manifest_bytes(bytes);
    match (expected, result) {
        (None, Ok(_)) => {}
        (None, Err(diagnostics)) => panic!("{name}: expected valid, got {diagnostics:?}"),
        (Some(_), Ok(_)) => panic!("{name}: expected a failure, got valid"),
        (Some((code, path, key)), Err(diagnostics)) => {
            assert!(
                diagnostics.iter().any(|diagnostic| diagnostic.code == code
                    && diagnostic.field_path.to_string() == path
                    && diagnostic.message_key == key),
                "{name}: expected {code} {path} {key}, got {diagnostics:?}"
            );
        }
    }
}

#[test]
fn every_rule_has_passing_and_failing_fixtures() {
    for case in cases() {
        check(
            case.name,
            case.manifest.to_string().as_bytes(),
            case.expected,
        );
    }
}

#[test]
fn parser_level_fixtures() {
    check(
        "duplicate title",
        br#"{"version":1,"title":"a","title":"b","canvas":{},"layers":[]}"#,
        bad(IM, "manifest", "manifest.duplicate_key"),
    );
    check(
        "duplicate key in layer",
        br##"{"version":1,"title":"a","canvas":{"width":1,"height":1,"background":"#000000","sampling":"linear"},"layers":[{"id":"a","id":"b","type":"image","file":"a.png","x":0,"y":0,"opacity":1}]}"##,
        bad(IM, "manifest", "manifest.duplicate_key"),
    );
    let mut oversized = common::normative_example().to_string().into_bytes();
    oversized.resize(65_537, b' ');
    check(
        "65,537 bytes",
        &oversized,
        bad(RL, "manifest", "manifest.size"),
    );
    let mut at_limit = common::normative_example().to_string().into_bytes();
    at_limit.resize(65_536, b' ');
    check("65,536 bytes", &at_limit, None);
    let deep = format!(
        r#"{{"version":1,"title":"a","source":{}1{}}}"#,
        "[".repeat(16),
        "]".repeat(16)
    );
    check(
        "nesting 17",
        deep.as_bytes(),
        bad(RL, "manifest", "manifest.nesting"),
    );
    check(
        "not JSON",
        b"version: 1",
        bad(IM, "manifest", "manifest.syntax"),
    );
}

#[test]
fn duplicate_key_is_rejected_before_schema_validation() {
    // Both values of the duplicated key are individually valid, so only the parser can reject it.
    let text = common::normative_example().to_string().replacen(
        "\"title\":",
        "\"title\":\"First\",\"title\":",
        1,
    );
    check(
        "duplicate valid title",
        text.as_bytes(),
        bad(IM, "manifest", "manifest.duplicate_key"),
    );
}

#[test]
fn normative_example_deserialises_to_the_typed_model() {
    let manifest = parse_manifest(include_bytes!("fixtures/normative-example.json")).unwrap();
    assert_eq!(manifest.title, "Harbour at night");
    assert_eq!(manifest.canvas.width, 640);
    assert_eq!(manifest.canvas.sampling, Sampling::Nearest);
    assert_eq!(manifest.layers.len(), 3);
    let cycles = manifest.layers[0].cycles.as_ref().unwrap();
    assert_eq!(
        (cycles[1].first, cycles[1].last, cycles[1].step_ms),
        (48, 55, 400)
    );
    assert!(manifest.layers[1].cycles.is_none());
}

#[test]
fn background_is_reported_exactly_as_given() {
    let manifest = with(
        common::normative_example(),
        "/canvas/background",
        json!("#11a6f9"),
    );
    let parsed = validate_manifest_bytes(manifest.to_string().as_bytes()).unwrap();
    assert_eq!(parsed.canvas.background, "#11a6f9");
}

#[test]
fn hostile_text_never_appears_in_diagnostics() {
    let marker = "EVIL<script>\u{1b}[31m";
    let manifest = json!({
        "version": 1,
        "title": marker.repeat(20),
        marker: 1,
        "canvas": {"width": 1, "height": 1, "background": marker, "sampling": marker},
        "layers": [
            {"id": marker, "type": marker, "file": format!("../{marker}"), "x": 0, "y": 0, "opacity": 1, marker: 2},
            {"id": "b", "type": "image", "file": format!("/{marker}"), "x": 0, "y": 0, "opacity": 1}
        ]
    });
    let diagnostics = validate_manifest_bytes(manifest.to_string().as_bytes()).unwrap_err();
    assert!(diagnostics.len() >= 5);
    for diagnostic in &diagnostics {
        let shown = format!("{diagnostic} {diagnostic:?}");
        assert!(!shown.contains("EVIL"), "hostile text echoed: {shown}");
        assert!(!shown.contains("script"), "hostile text echoed: {shown}");
    }

    let paths = with(
        common::normative_example(),
        "/layers/2/file",
        json!(format!("../{marker}")),
    );
    for diagnostic in validate_manifest_bytes(paths.to_string().as_bytes()).unwrap_err() {
        assert!(!format!("{diagnostic:?}").contains("EVIL"));
    }
}

#[test]
fn schema_and_runtime_agree_on_structural_acceptance() {
    let validator = jsonschema::draft202012::new(&common::schema()).unwrap();
    let mut compared = 0;
    for case in cases() {
        let schema_accepts = validator.is_valid(&case.manifest);
        let runtime_accepts = parse_manifest(case.manifest.to_string().as_bytes()).is_ok();
        assert_eq!(
            schema_accepts, runtime_accepts,
            "{}: schema {schema_accepts}, runtime {runtime_accepts}",
            case.name
        );
        compared += 1;
    }
    assert!(compared >= 90);
}

#[test]
fn shipped_schema_matches_appendix_a_and_accepts_the_example() {
    let schema = common::schema();
    assert_eq!(
        schema["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );
    assert_eq!(schema["title"], "Palette Wallpapers scene v1");
    let validator = jsonschema::draft202012::new(&schema).unwrap();
    assert!(validator.is_valid(&common::normative_example()));
}
