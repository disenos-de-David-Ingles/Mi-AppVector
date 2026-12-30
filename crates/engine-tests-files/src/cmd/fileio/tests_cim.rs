use super::{LoadOptions, load_with};

fn record(bytes: &mut Vec<u8>, tag: u16, code: u16, flags: u16, values: &[f64]) {
    for v in [tag, code, flags, 0, 0] {
        bytes.extend(v.to_le_bytes());
    }
    for v in values {
        bytes.extend(v.to_le_bytes());
    }
}

fn drawing() -> Vec<u8> {
    let mut b = vec![0; 81];
    b[..5].copy_from_slice(&[1, 15, 2, 0, 15]);
    b[50] = b'M';
    b.extend(b"DIE");
    b.extend([0; 9]);
    record(&mut b, 2, 110, 0, &[0., 0., 2., 0.]);
    b.extend([0; 10]);
    record(&mut b, 2, 120, 0, &[2., 0., 2., 1.]);
    b.extend([0; 10]);
    record(&mut b, 2, 110, 256, &[0., 0., 999., 0.]);
    b.extend([0; 10]);
    record(&mut b, 1, 0, 0, &[0., 3., 1., 2., 1., 0.]);
    b.extend(b"stamp\0");
    b.extend([0; 13]);
    b.extend(b"\x01stamp\0");
    b.extend(b"INSIDE");
    b.extend([0; 6]);
    record(&mut b, 4, 110, 0, &[0., 0., 0., 0.5, 0.]);
    b.extend([0; 23]);
    b
}

#[test]
fn cim_opens_at_physical_scale_with_editable_block_curves() {
    let mut bytes = drawing();
    for unit in [b'M', b'I'] {
        bytes[50] = unit;
        let opened = load_with("die.CIM", &bytes, &LoadOptions::default()).unwrap();
        assert_eq!(opened.format.id, "cim");
        let layer = &opened.doc.layers[0];
        assert_eq!(layer.name.as_deref(), Some("DIE"));
        let nodes = layer.children().unwrap();
        assert_eq!(nodes.len(), 3, "construction geometry must stay out");
        let bounds = |i: usize| nodes[i].path_data().unwrap().bounds().unwrap();
        assert!((bounds(0).width() - 144.).abs() < 1e-6);
        assert!((bounds(1).y0 + 72.).abs() < 1e-6);
        let ellipse = bounds(2);
        assert!((ellipse.width() - 144.).abs() < 0.01 && (ellipse.height() - 72.).abs() < 0.01);
        assert!((ellipse.center().x - 216.).abs() < 0.01);
    }
}

#[test]
fn cim_rejects_truncated_block_and_bad_signature() {
    let mut bytes = drawing();
    assert!(load_with("bad.cim", &bytes[..bytes.len() - 8], &LoadOptions::default()).is_err());
    bytes[0] = 0;
    assert!(load_with("bad.cim", &bytes, &LoadOptions::default()).is_err());
}
