//! CimPACK binary drawings. Adapted from the user's TROQUELES-WEB io_cad/cim reader.
//! Stored geometry is always in inches, with positive Y upwards.
mod reader;

use super::reader::{Read, Reading, Source};
use crate::EngineError;
use craft_geom::PathData;
use kurbo::{Affine, BezPath, Point, Shape};
use reader::{Drawing, Entity, Layer};
use std::f64::consts::TAU;
use std::sync::Arc;
use vectorcraft_color::{Color, Paint};
use vectorcraft_doc::{Appearance, AppearanceItem, CharStyle, Document, LayerColor, MAX_COORD, Node, NodeKind, StrokeLayer, TextObject, Unit};

pub(super) const MAGIC: &[u8] = &[1, 15, 2, 0, 15];

pub(super) fn read(file: Source<'_>, _: &Reading<'_>) -> super::Result<Read> {
    if file.len() > 64 * 1024 * 1024 {
        return Err(EngineError::Other("CIM exceeds 64 MiB".into()));
    }
    let bytes = file.whole()?;
    convert(bytes.head()).map_err(|why| EngineError::Other(format!("CimPACK: {why}")))
}

fn convert(bytes: &[u8]) -> Result<Read, String> {
    let source = reader::parse(bytes)?;
    let mut doc = Document::new(1., 1.);
    doc.units = Unit::Millimeters;
    doc.layers.clear();
    let mut builder = Builder { doc, source: &source, visited: 0, text_bytes: 0, has_text: false };
    for layer in &source.layers {
        let mut children = Vec::new();
        builder.expand(layer, Affine::scale_non_uniform(72., -72.), 0, false, &mut children)?;
        if !children.is_empty() {
            let mut group = Node::layer(builder.doc.alloc_id(), &layer.name, LayerColor::Preset(0));
            *group.children_mut().ok_or("Invalid layer")? = children;
            builder.doc.layers.push(Arc::new(group));
        }
    }
    let mut doc = builder.doc;
    let bounds = doc.art_bounds().ok_or("No visible geometry or text")?;
    if !bounds.is_finite() || bounds.width().max(bounds.height()) > 163_828. {
        return Err("Drawing exceeds the supported artboard size".into());
    }
    doc.artboards[0].rect = bounds.inflate(1., 1.);
    doc.recenter_canvas();
    let mut warnings = Vec::new();
    if source.construction > 0 {
        warnings.push(format!("CimPACK: {} construction entities omitted", source.construction));
    }
    if builder.has_text {
        warnings.push("CimPACK: text uses the default font and horizontal orientation".into());
    }
    Ok(Read::of(doc, warnings))
}

struct Builder<'a> {
    doc: Document,
    source: &'a Drawing,
    visited: usize,
    text_bytes: usize,
    has_text: bool,
}

fn paint(code: u16) -> Paint {
    let [r, g, b] = match code {
        93 | 110 => [0, 92, 197],
        120 => [229, 34, 34],
        111 => [205, 62, 165],
        164 => [6, 182, 212],
        168 => [148, 163, 184],
        40 => [217, 168, 12],
        _ => [22, 163, 120],
    };
    Paint::solid(Color::rgb8(r, g, b))
}

fn checked(p: Point) -> Result<Point, String> {
    if p.x.abs() <= MAX_COORD && p.y.abs() <= MAX_COORD { Ok(p) } else { Err("Invalid coordinates".into()) }
}

impl Builder<'_> {
    fn path(&mut self, out: &mut Vec<Arc<Node>>, p: BezPath, code: u16) {
        let stroke = StrokeLayer::new(paint(code), 0.5);
        let style = Appearance { items: vec![AppearanceItem::Stroke(stroke)], ..Default::default() };
        let mut node = Node::path(self.doc.alloc_id(), PathData::from_bezpath(&p), style);
        node.name = Some(match code {
            93 | 110 => "Corte".into(),
            120 => "Hendido".into(),
            _ => format!("CIM {code}"),
        });
        out.push(Arc::new(node));
    }

    fn expand(&mut self, layer: &Layer, xf: Affine, depth: usize, origin: bool, out: &mut Vec<Arc<Node>>) -> Result<(), String> {
        if depth > 32 {
            return Err("Recursive or deeply nested block".into());
        }
        let origin = origin || layer.name.eq_ignore_ascii_case(".ORIGIN");
        let [a, b, c, d, _, _] = xf.as_coeffs();
        let scale = a.hypot(b).max(c.hypot(d));
        for (code, item) in &layer.entities {
            self.visited += 1;
            if self.visited > 500_000 {
                return Err("Too many expanded entities".into());
            }
            if self.visited.is_multiple_of(512) {
                vectorcraft_doc::cancel::check().map_err(|_| "Cancelled")?;
            }
            let code = if origin { 0 } else { *code };
            match item {
                Entity::Insert(name, local) => {
                    let block = self.source.blocks.get(name).ok_or_else(|| format!("Missing block {name}"))?;
                    for child in block {
                        self.expand(child, xf * *local, depth + 1, origin, out)?;
                    }
                }
                Entity::Line(p, q) => {
                    let (p, q) = (checked(xf * *p)?, checked(xf * *q)?);
                    if p != q {
                        let mut path = BezPath::new();
                        path.move_to(p);
                        path.line_to(q);
                        self.path(out, path, code);
                    }
                }
                Entity::Arc { center, radius, start, sweep } => {
                    checked(xf * *center)?;
                    let r = scale * radius;
                    if !r.is_finite() || r > MAX_COORD {
                        return Err("Invalid radius".into());
                    }
                    if r == 0. || *sweep == 0. {
                        continue;
                    }
                    let arc = kurbo::Arc::new(*center, (*radius, *radius), *start, *sweep, 0.);
                    let mut path = arc.to_path(0.001 / scale);
                    path.apply_affine(xf);
                    let bounds = path.control_box();
                    checked(bounds.origin())?;
                    checked(Point::new(bounds.x1, bounds.y1))?;
                    if sweep.abs() >= TAU - 1e-6 {
                        path.close_path();
                    }
                    self.path(out, path, code);
                }
                Entity::Text { pos, height, text, leader } => {
                    let pos = checked(xf * *pos)?;
                    let size = height * c.hypot(d);
                    if !size.is_finite() || size > MAX_COORD {
                        return Err("Invalid text size".into());
                    }
                    if let Some((tip, knee)) = leader {
                        let (tip, knee) = (checked(xf * *tip)?, checked(xf * *knee)?);
                        let mut path = BezPath::new();
                        path.move_to(tip);
                        path.line_to(knee);
                        let dir = knee - tip;
                        if dir.hypot() > 0. {
                            let len = (size * 0.7).max(144. / 25.4).min(dir.hypot() * 0.35);
                            for angle in [-20_f64, 20.] {
                                path.move_to(tip);
                                path.line_to(checked(tip + kurbo::Vec2::from_angle(dir.atan2() + angle.to_radians()) * len)?);
                            }
                        }
                        self.path(out, path, 0);
                    }
                    if !text.is_empty() {
                        self.text_bytes += text.len();
                        if self.text_bytes > 16 * 1024 * 1024 {
                            return Err("Too much expanded text".into());
                        }
                        self.has_text = true;
                        let style = CharStyle { size: size.max(0.1), fill: paint(0), ..Default::default() };
                        let mut t = TextObject::point(pos, text, style);
                        crate::cmd::typecmd::refresh_bounds(&mut t);
                        out.push(Arc::new(Node::new(self.doc.alloc_id(), NodeKind::Text(Box::new(t)))));
                    }
                }
            }
        }
        Ok(())
    }
}
