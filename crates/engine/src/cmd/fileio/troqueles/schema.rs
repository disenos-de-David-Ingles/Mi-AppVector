//! TROQUELES-WEB project.rs, model.rs and library.rs. Only deserialize the 2D
//! drawing and its composited print, never external paths or 3D session state.
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
pub(super) struct Project {
    pub workspace: Option<Workspace>,
    pub document: Option<Drawing>,
    pub geometry: Option<Geometry>,
    #[serde(flatten)]
    pub root: Drawing,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct Drawing {
    pub segments: Option<Vec<Segment>>,
    pub bezier_paths: Vec<Curve>,
    pub fills: Vec<Fill>,
    pub texts: Vec<Text>,
    pub guides: Vec<Ruler>,
    pub dimensions: Vec<Dimension>,
    pub next_id: Option<u64>,
}

#[derive(Deserialize, Copy, Clone, Default)]
pub(super) struct XY {
    pub x: f64,
    pub y: f64,
}

#[derive(Deserialize, Copy, Clone, PartialEq)]
pub(super) enum Kind {
    Cut,
    Fold,
    Reference,
}

#[derive(Deserialize)]
pub(super) struct Segment {
    pub id: u64,
    pub p1: XY,
    pub p2: XY,
    pub kind: Kind,
    pub stroke_color: Option<[u8; 3]>,
    pub group_id: Option<u64>,
}
#[derive(Deserialize)]
pub(super) struct Anchor {
    pub anchor: XY,
    pub handle_in: Option<XY>,
    pub handle_out: Option<XY>,
}
#[derive(Deserialize)]
pub(super) struct Curve {
    pub id: u64,
    pub nodes: Vec<Anchor>,
    pub kind: Kind,
    pub stroke_color: Option<[u8; 3]>,
    pub closed: bool,
}
#[derive(Deserialize)]
pub(super) struct Fill {
    pub id: u64,
    pub polygon: Vec<XY>,
    pub color: [u8; 4],
}
#[derive(Deserialize)]
pub(super) struct Text {
    pub id: u64,
    pub pos: XY,
    pub content: String,
    pub size_mm: f64,
    pub color: [u8; 3],
}
#[derive(Deserialize)]
pub(super) enum Orientation {
    Horizontal(f64),
    Vertical(f64),
    Angled { origin: XY, angle_deg: f64 },
}
#[derive(Deserialize)]
pub(super) struct Ruler {
    pub id: u64,
    pub orientation: Orientation,
}
#[derive(Deserialize, Default)]
pub(super) enum Measure {
    #[default]
    Linear,
    Radius,
    Diameter,
    Angle {
        vertex: XY,
        start_angle: f64,
        sweep_angle: f64,
        arc_radius: f64,
    },
}
#[derive(Deserialize)]
pub(super) struct Dimension {
    pub id: u64,
    pub p1: XY,
    pub p2: XY,
    pub label: String,
    #[serde(default)]
    pub offset: XY,
    pub text_pos: Option<XY>,
    pub color: Option<[u8; 3]>,
    #[serde(default)]
    pub kind: Measure,
    pub text_scale: Option<f64>,
    pub arrow_scale: Option<f64>,
}

#[derive(Default, Deserialize)]
pub(super) struct Workspace {
    #[serde(default)]
    pub layers: Layers,
    pub artwork: Option<Artwork>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct State {
    pub hidden: bool,
    pub locked: bool,
}
#[derive(Deserialize, Copy, Clone, PartialEq, Eq)]
pub(super) enum Owner {
    Die,
    Dims,
    Print,
    Notes,
    Custom(usize),
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct Layers {
    pub die: State,
    pub dims: State,
    pub print: State,
    pub notes: State,
    pub names: HashMap<usize, String>,
    pub custom: Vec<State>,
    pub owners: HashMap<u64, Owner>,
    pub photo: Option<Owner>,
}

#[derive(Deserialize)]
pub(super) struct Artwork {
    pub pixels: String,
    pub tex_w: u32,
    pub tex_h: u32,
    pub center: XY,
    pub width_mm: f64,
    pub height_mm: f64,
    pub rotation_deg: f64,
    pub flip_x: bool,
    pub flip_y: bool,
    pub multiply: bool,
    pub opacity: f32,
    pub visible: bool,
    pub name: String,
}

#[derive(Deserialize)]
pub(super) struct Edge {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Geometry {
    pub cut_segments_mm: Option<Vec<Edge>>,
    pub fold_segments_mm: Option<Vec<Edge>>,
    pub cut_segments: Option<Vec<Edge>>,
    pub fold_segments: Option<Vec<Edge>>,
}
