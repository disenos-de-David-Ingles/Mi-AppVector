use super::{LoadOptions, load_with, open_exts, place_exts};

#[test]
fn troqueles_imports_curves_once_and_preserves_layer_ownership() {
    let data = br#"{
        "segments":[{"id":2,"p1":{"x":0,"y":0},"p2":{"x":25.4,"y":0},"kind":"Cut","stroke_color":[0,92,197],"group_id":1}],
        "bezier_paths":[{"id":1,"kind":"Cut","closed":false,"nodes":[
            {"anchor":{"x":0,"y":0},"handle_out":{"x":0,"y":25.4}},
            {"anchor":{"x":25.4,"y":0},"handle_in":{"x":25.4,"y":25.4}}]}],
        "guides":[{"id":3,"orientation":{"Horizontal":25.4}}],
        "workspace":{"layers":{"custom":[{"locked":true}],"names":{"4":"Die A"},"owners":{"2":{"Custom":0}}}}
    }"#;
    let doc = load_with("box.tv2.JSON", data, &LoadOptions::default()).unwrap().doc;
    assert_eq!(doc.ruler_guides().len(), 1);
    assert!((doc.ruler_guides()[0].pos + 72.).abs() < 1e-6);
    let layer = doc.layers.iter().find(|l| l.name.as_deref() == Some("Die A")).unwrap();
    assert!(layer.locked);
    let paths = layer.children().unwrap();
    assert_eq!(paths.len(), 1);
    let rect = paths[0].path_data().unwrap().bounds().unwrap();
    assert!((rect.width() - 72.).abs() < 1e-6 && (rect.y0 + 54.).abs() < 1e-6);
}

#[test]
fn troqueles_prefers_a_saved_document_over_library_samples() {
    let data = br#"{"document":{"segments":[{"id":1,"p1":{"x":0,"y":0},"p2":{"x":25.4,"y":25.4},"kind":"Fold"}]},
        "geometry":{"cutSegments":[{"x1":0,"x2":100,"y1":0,"y2":100}]}}"#;
    let loaded = load_with("box.json", data, &LoadOptions::default()).unwrap();
    assert_eq!(loaded.format.id, "troqueles");
    let rect = loaded.doc.layers[0].geometric_bounds().unwrap();
    assert!((rect.width() - 72.).abs() < 1e-6 && (rect.y0 + 72.).abs() < 1e-6);
}

#[test]
fn troqueles_rejects_unrelated_or_incomplete_json() {
    assert!(open_exts().contains(&"json") && place_exts().contains(&"json"));
    for data in [r#"{"name":"other"}"#, r#"{"segments":[{"id":7}]}"#, r#"{"geometry":{}}"#, r#"{"segments":["#] {
        assert!(load_with("other.json", data.as_bytes(), &LoadOptions::default()).is_err());
    }
}

#[test]
fn troqueles_keeps_print_scale_and_editable_dimension_components() {
    // Compressed 3 by 3 solid RGBA image.
    let data = br#"{
        "segments":[], "next_id":4,
        "dimensions":[{"id":1,"p1":{"x":0,"y":0},"p2":{"x":50,"y":0},"label":"50 mm","offset":{"x":0,"y":10}}],
        "fills":[{"id":2,"polygon":[{"x":0,"y":0},{"x":20,"y":20},{"x":10,"y":20}],"color":[14,80,40,128]}],
        "texts":[{"id":3,"content":"Label","pos":{"x":0,"y":1},"size_mm":3,"color":[20,40,60]}],
        "workspace":{"artwork":{"pixels":"eJxjcTjxn4UABgBEuhJk","tex_w":3,"tex_h":3,"center":{"x":25.4,"y":0},
        "width_mm":25.4,"height_mm":50.8,"rotation_deg":90,"flip_x":false,"flip_y":true,"multiply":false,"opacity":1,"visible":true,"name":"Art"}}
    }"#;
    let doc = load_with("print.tv2.json", data, &LoadOptions::default()).unwrap().doc;
    assert_eq!(doc.images.len(), 1);
    let print = doc.layers[0].geometric_bounds().unwrap();
    assert!((print.width() - 144.).abs() < 1e-6 && (print.center().x - 72.).abs() < 1e-6);
    let die = doc.layers[1].children().unwrap();
    assert_eq!(die.len(), 2);
    assert!((die[0].opacity - 128. / 255.).abs() < 1e-5);
    let dim = &doc.layers[2].children().unwrap()[0];
    assert_eq!(dim.children().unwrap().len(), 2);
}
