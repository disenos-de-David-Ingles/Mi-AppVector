//! TROQUELES-WEB CAD projects and library models. CAD uses millimetres and Y up.
//! The library's fallback segments use millimetres and Y down.
mod schema;
use super::reader::{Read, Reading, Source};
use crate::EngineError;
use craft_geom::PathData;
use kurbo::{Affine, BezPath, Point, Rect, Shape, Vec2};
use schema::*;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use vectorcraft_color::{BlendMode, Color, Paint};
use vectorcraft_doc::{
    Appearance, AppearanceItem, CharStyle, Document, FillLayer, Guide, ImageBlob, ImageObject, LayerColor, MAX_COORD, Node, NodeKind, StrokeLayer,
    TextObject, Unit,
};

const MM: f64 = 72.0 / 25.4;
const MAX_ITEMS: usize = 500_000;
type Result<T> = std::result::Result<T, String>;

pub(super) fn read(file: Source<'_>, _: &Reading<'_>) -> super::Result<Read> {
    if file.len() > 256 * 1024 * 1024 {
        return Err(EngineError::Other("TROQUELES-WEB: JSON exceeds 256 MiB".into()));
    }
    let bytes = file.whole()?;
    let data = bytes.head();
    let project =
        serde_json::from_slice(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data)).map_err(|e| EngineError::Other(format!("TROQUELES-WEB: {e}")))?;
    import(project).map_err(|e| EngineError::Other(format!("TROQUELES-WEB: {e}")))
}

fn valid(n: f64) -> Result<f64> {
    if n.abs() <= MAX_COORD { Ok(n) } else { Err("Coordinate outside drawing limits".into()) }
}
impl XY {
    fn pt(self) -> Result<Point> {
        Ok(Point::new(valid(self.x * MM)?, valid(-self.y * MM)?))
    }
}
impl Owner {
    fn index(self) -> usize {
        match self {
            Self::Die => 0,
            Self::Dims => 1,
            Self::Print => 2,
            Self::Notes => 3,
            Self::Custom(i) => i.saturating_add(4),
        }
    }
}

fn paint([r, g, b]: [u8; 3]) -> Paint {
    Paint::solid(Color::rgb8(r, g, b))
}
fn path(doc: &mut Document, p: &BezPath, item: AppearanceItem) -> Node {
    Node::path(doc.alloc_id(), PathData::from_bezpath(p), Appearance { items: vec![item], ..Default::default() })
}
fn stroke(doc: &mut Document, p: &BezPath, rgb: [u8; 3]) -> Node {
    path(doc, p, AppearanceItem::Stroke(StrokeLayer::new(paint(rgb), 0.5)))
}
fn line_style(kind: Kind, color: Option<[u8; 3]>) -> (&'static str, [u8; 3]) {
    let (label, rgb) = match kind {
        Kind::Cut => ("Corte", [0, 92, 197]),
        Kind::Fold => ("Hendido", [229, 34, 34]),
        Kind::Reference => ("Referencia", [22, 163, 120]),
    };
    let color = match (kind, color) {
        (Kind::Cut, Some([0, 158, 227])) | (Kind::Fold, Some([229, 0, 125])) | (_, None) => rgb,
        (_, Some(custom)) => custom,
    };
    (label, color)
}
fn line(doc: &mut Document, p: &BezPath, kind: Kind, color: Option<[u8; 3]>) -> Node {
    let (label, color) = line_style(kind, color);
    let mut node = stroke(doc, p, color);
    node.name = Some(label.into());
    node
}
fn text(doc: &mut Document, at: Point, s: &str, size: f64, rgb: [u8; 3]) -> Result<Node> {
    if !(0.0..=16383.).contains(&size) || s.len() > 1_000_000 {
        return Err("Invalid text size".into());
    }
    let mut obj = TextObject::point(at, s, CharStyle { size: size.max(0.1), fill: paint(rgb), ..Default::default() });
    crate::cmd::typecmd::refresh_bounds(&mut obj);
    Ok(Node::new(doc.alloc_id(), NodeKind::Text(Box::new(obj))))
}

struct Output {
    doc: Document,
    layers: Layers,
    nodes: Vec<Vec<Arc<Node>>>,
    ids: HashSet<u64>,
    warnings: Vec<String>,
}

impl Output {
    fn add(&mut self, id: u64, default: Owner, n: Node) -> Result<()> {
        if !self.ids.insert(id) {
            return Err(format!("Duplicate object ID {id}"));
        }
        if self.ids.len() > MAX_ITEMS {
            return Err("Too many objects".into());
        }
        if self.ids.len().is_multiple_of(512) {
            vectorcraft_doc::cancel::check().map_err(|_| "Cancelled")?;
        }
        let owner = self.layers.owners.get(&id).copied().unwrap_or(default);
        self.nodes.get_mut(owner.index()).ok_or("Unknown layer")?.push(Arc::new(n));
        Ok(())
    }

    fn finish(mut self) -> Result<Read> {
        let mut frame: Option<Rect> = None;
        let mut bounds = None;
        // The printed artwork sits behind the die. Preserve layer locks and visibility.
        for i in [2, 0].into_iter().chain(4..self.nodes.len()).chain([3, 1]) {
            let (state, label) = match i {
                0 => (&self.layers.die, "Troquel"),
                1 => (&self.layers.dims, "Cotas"),
                2 => (&self.layers.print, "Arte Final"),
                3 => (&self.layers.notes, "Apuntes"),
                _ => (&self.layers.custom[i - 4], "Capa"),
            };
            let name = self.layers.names.get(&i).map_or(label, String::as_str);
            let children = std::mem::take(&mut self.nodes[i]);
            if children.is_empty() && i < 4 && !self.layers.names.contains_key(&i) {
                continue;
            }
            let mut layer = Node::layer(self.doc.alloc_id(), name, LayerColor::Preset((i % 8) as u8));
            *layer.children_mut().ok_or("Invalid layer")? = children;
            if let Some(b) = layer.geometric_bounds() {
                frame = Some(frame.map_or(b, |r| r.union(b)));
                if !state.hidden {
                    bounds = Some(bounds.map_or(b, |r: Rect| r.union(b)));
                }
            }
            layer.visible = !state.hidden;
            layer.locked = state.locked;
            self.doc.layers.push(Arc::new(layer));
        }
        if let Some(b) = bounds.or(frame) {
            if !b.is_finite() || b.width().max(b.height()) > 163_828. {
                return Err("Drawing exceeds artboard limits".into());
            }
            self.doc.artboards[0].rect = b.inflate(1., 1.);
        }
        if self.doc.layers.is_empty() {
            self.doc.add_layer(Some("Troquel"));
        }
        self.doc.recenter_canvas();
        Ok(Read::of(self.doc, self.warnings))
    }
}

fn import(p: Project) -> Result<Read> {
    let ws = p.workspace.unwrap_or_default();
    if ws.layers.custom.len() > 4096 {
        return Err("Too many layers".into());
    }
    let mut doc = Document::new(210. * MM, 297. * MM);
    doc.layers.clear();
    doc.units = Unit::Millimeters;
    let mut out = Output { doc, nodes: vec![vec![]; 4 + ws.layers.custom.len()], layers: ws.layers, ids: HashSet::new(), warnings: vec![] };
    let mut d = p.document.unwrap_or(p.root);
    if let Some(segments) = d.segments.take() {
        if d.next_id.is_none() && segments.is_empty() && d.bezier_paths.is_empty() {
            return Err("Not a TROQUELES-WEB project".into());
        }
        if segments.len() + d.bezier_paths.len() + d.texts.len() + d.guides.len() + d.dimensions.len() + d.fills.len() > MAX_ITEMS {
            return Err("Too many objects".into());
        }
        for f in d.fills {
            let mut points = f.polygon.into_iter();
            let mut b = BezPath::new();
            b.move_to(points.next().ok_or("Empty fill")?.pt()?);
            for pt in points {
                b.line_to(pt.pt()?);
            }
            b.close_path();
            let [r, g, blue, a] = f.color;
            let mut n = path(&mut out.doc, &b, AppearanceItem::Fill(FillLayer::new(paint([r, g, blue]))));
            n.opacity = f32::from(a) / 255.;
            out.add(f.id, Owner::Die, n)?;
        }
        curves(&mut out, segments, d.bezier_paths)?;
        for t in d.texts {
            let n = text(&mut out.doc, t.pos.pt()?, &t.content, t.size_mm * MM, t.color)?;
            out.add(t.id, Owner::Die, n)?;
        }
        for g in d.guides {
            let (vertical, pos, angle) = match g.orientation {
                Orientation::Vertical(x) => (true, x * MM, 0.),
                Orientation::Horizontal(y) => (false, -y * MM, 0.),
                Orientation::Angled { origin, angle_deg } => {
                    let mut guide = Guide::new(false, 0.);
                    guide.angle = angle_deg.rem_euclid(180.);
                    (false, guide.normal().dot(origin.pt()?.to_vec2()), guide.angle)
                }
            };
            let n = Node::new(out.doc.alloc_id(), NodeKind::RulerGuide { vertical, pos: valid(pos)?, angle, artboard: None });
            out.add(g.id, Owner::Die, n)?;
        }
        for dim in d.dimensions {
            let id = dim.id;
            let n = dimension(&mut out.doc, dim)?;
            out.add(id, Owner::Dims, n)?;
        }
    } else if let Some(g) = p.geometry {
        let cuts = g.cut_segments_mm.or(g.cut_segments).unwrap_or_default();
        let folds = g.fold_segments_mm.or(g.fold_segments).unwrap_or_default();
        if cuts.is_empty() && folds.is_empty() {
            return Err("No die geometry in model".into());
        }
        for (kind, edges) in [(Kind::Cut, cuts), (Kind::Fold, folds)] {
            for e in edges {
                let mut b = BezPath::new();
                b.move_to(XY { x: e.x1, y: -e.y1 }.pt()?);
                b.line_to(XY { x: e.x2, y: -e.y2 }.pt()?);
                let n = line(&mut out.doc, &b, kind, None);
                out.add(out.ids.len() as u64 + 1, Owner::Die, n)?;
            }
        }
    } else {
        return Err("Not a TROQUELES-WEB project".into());
    }
    if let Some(a) = ws.artwork {
        let print = artwork(&mut out.doc, a)?;
        let dest = out.layers.photo.unwrap_or(Owner::Print).index();
        out.nodes.get_mut(dest).ok_or("Unknown print layer")?.insert(0, Arc::new(print));
        out.warnings.push("TROQUELES-WEB: artwork imported as a single embedded image".into());
    }
    out.finish()
}

// A curve and its sampled CAD segments share a group ID. Only substitute the
// editable path when the samples still agree with its ends, layer and style.
fn curves(out: &mut Output, segments: Vec<Segment>, curves: Vec<Curve>) -> Result<()> {
    let mut groups: HashMap<u64, Vec<&Segment>> = HashMap::new();
    for s in &segments {
        if let Some(g) = s.group_id {
            groups.entry(g).or_default().push(s);
        }
    }
    let mut replaced = HashSet::new();
    for c in curves {
        let first = c.nodes.first().ok_or("Missing curve anchor")?;
        let mut prev = first.anchor.pt()?;
        let curve_layer = out.layers.owners.get(&c.id).copied();
        let mut owner = curve_layer;
        if let Some(samples) = groups.get(&c.id) {
            let mut intact = true;
            for s in samples {
                let layer = out.layers.owners.get(&s.id).copied().or(curve_layer).unwrap_or(Owner::Die);
                if line_style(s.kind, s.stroke_color) != line_style(c.kind, c.stroke_color)
                    || s.p1.pt()?.distance(prev) > 1e-5 * MM
                    || owner.is_some_and(|o| o != layer)
                {
                    intact = false;
                    break;
                }
                owner = Some(layer);
                prev = s.p2.pt()?;
            }
            let end = if c.closed { first } else { c.nodes.last().ok_or("Missing curve end")? };
            if !intact || prev.distance(end.anchor.pt()?) > 1e-5 * MM || c.nodes.len() < 2 {
                continue;
            }
            replaced.insert(c.id);
        }
        let mut b = BezPath::new();
        b.move_to(first.anchor.pt()?);
        for (a, z) in c.nodes.iter().zip(c.nodes.iter().skip(1).chain(c.closed.then_some(first))) {
            if a.handle_out.is_some() || z.handle_in.is_some() {
                b.curve_to(a.handle_out.unwrap_or(a.anchor).pt()?, z.handle_in.unwrap_or(z.anchor).pt()?, z.anchor.pt()?);
            } else {
                b.line_to(z.anchor.pt()?);
            }
        }
        if c.closed {
            b.close_path();
        }
        let n = line(&mut out.doc, &b, c.kind, c.stroke_color);
        out.add(c.id, owner.unwrap_or(Owner::Die), n)?;
    }
    for s in segments {
        if s.group_id.is_some_and(|id| replaced.contains(&id)) {
            continue;
        }
        let mut b = BezPath::new();
        b.move_to(s.p1.pt()?);
        b.line_to(s.p2.pt()?);
        let n = line(&mut out.doc, &b, s.kind, s.stroke_color);
        out.add(s.id, Owner::Die, n)?;
    }
    Ok(())
}

fn dimension(doc: &mut Document, d: Dimension) -> Result<Node> {
    let color = d.color.unwrap_or([34, 197, 94]);
    let offset = d.offset.pt()?.to_vec2();
    let (a, b) = (d.p1.pt()?, d.p2.pt()?);
    let (p, q) = (a + offset, b + offset);
    let mut path = BezPath::new();
    let arrow = |path: &mut BezPath, tip: Point, dir: Vec2| {
        let len = (d.arrow_scale.unwrap_or(1.).clamp(0.1, 100.) * 2. * MM).min(dir.hypot() * 0.35);
        for delta in [-0.35, 0.35] {
            path.move_to(tip);
            path.line_to(tip + Vec2::from_angle(dir.angle() + delta) * len);
        }
    };
    let mid = match d.kind {
        Measure::Angle { vertex, start_angle, sweep_angle, arc_radius } => {
            let r = valid(arc_radius * MM)?;
            if r <= 0. || sweep_angle.abs() > std::f64::consts::TAU + 1e-5 {
                return Err("Invalid angular dimension".into());
            }
            let center = vertex.pt()?;
            path = kurbo::Arc::new(center, (r, r), -start_angle, -sweep_angle, 0.).to_path(0.01);
            center + Vec2::from_angle(-start_angle - sweep_angle * 0.5) * r
        }
        _ => {
            if offset != Vec2::ZERO {
                path.move_to(a);
                path.line_to(p);
                path.move_to(b);
                path.line_to(q);
            }
            path.move_to(p);
            path.line_to(q);
            arrow(&mut path, q, p - q);
            if !matches!(d.kind, Measure::Radius) {
                arrow(&mut path, p, q - p);
            }
            p.midpoint(q)
        }
    };
    let mut items = vec![Arc::new(stroke(doc, &path, color))];
    if !d.label.is_empty() {
        let pos = d.text_pos.map(XY::pt).transpose()?.unwrap_or(mid);
        let size = d.text_scale.unwrap_or(1.).clamp(0.1, 100.) * 3. * MM;
        items.push(Arc::new(text(doc, pos, &d.label, size, color)?));
    }
    let mut group = Node::group(doc.alloc_id(), items);
    group.name = Some("Cota".into());
    Ok(group)
}

fn artwork(doc: &mut Document, a: Artwork) -> Result<Node> {
    use image::ImageEncoder as _;
    use std::io::Read as _;
    let (w, h) = (a.tex_w, a.tex_h);
    let len = u64::from(w) * u64::from(h);
    if len == 0 || len > 64 * 1024 * 1024 || w.max(h) > 32768 || a.width_mm <= 0. || a.height_mm <= 0. {
        return Err("Invalid artwork dimensions".into());
    }
    let bytes = vectorcraft_format::base64_decode(&a.pixels).ok_or("Invalid artwork encoding")?;
    let mut data = Vec::new();
    flate2::read::ZlibDecoder::new(bytes.as_slice()).take(len * 4 + 1).read_to_end(&mut data).map_err(|e| e.to_string())?;
    if data.len() as u64 != len * 4 {
        return Err("Incomplete artwork".into());
    }
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png).write_image(&data, w, h, image::ExtendedColorType::Rgba8).map_err(|e| e.to_string())?;
    let key = "troqueles-print".to_owned();
    doc.images.insert(key.clone(), ImageBlob::new("image/png", png));
    let (wpx, hpx) = (f64::from(w), f64::from(h));
    let sx = valid(a.width_mm * MM)? / wpx * if a.flip_x { -1. } else { 1. };
    let sy = valid(a.height_mm * MM)? / hpx * if a.flip_y { -1. } else { 1. };
    let xf = Affine::translate(a.center.pt()?.to_vec2())
        * Affine::rotate(-a.rotation_deg.to_radians())
        * Affine::scale_non_uniform(sx, sy)
        * Affine::translate((-wpx / 2., -hpx / 2.));
    let im = ImageObject { key, width: w, height: h, xf, link: None, placement: Default::default(), pixels: None };
    let mut n = Node::new(doc.alloc_id(), NodeKind::Image(Box::new(im)));
    n.name = Some(a.name);
    n.visible = a.visible;
    n.opacity = a.opacity.clamp(0., 1.);
    if a.multiply {
        n.blend = BlendMode::Multiply;
    }
    Ok(n)
}
