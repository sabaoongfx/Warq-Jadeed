//! PDF with every line where InPage put it.

use crate::fonts::{Fonts, part_noon_ghunna};
use crate::pictures;
use inp::{Align, Document, Item, Rect, Shape, TextPiece};
use krilla::color::rgb;
use krilla::geom::{Path, PathBuilder, Point, Size, Transform};
use krilla::image::Image;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, Stroke};
use krilla::surface::Surface;
use krilla::text::{Font, GlyphId, KrillaGlyph};
use parley::style::{FontFamily, FontFamilyName, FontWeight, StyleProperty};
use parley::{FontContext, Layout, LayoutContext, PositionedLayoutItem};
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Ink {
    rgb: [u8; 3],
    shift: f32,
    outline: bool,
}

pub struct Writer<'a> {
    fonts: &'a Fonts,
    font_cx: FontContext,
    layout_cx: LayoutContext<Ink>,
    cache: HashMap<(u64, u32), Font>,
    images: HashMap<String, Option<Image>>,
    /// How much smaller or larger the stand-in for each Urdu font must be drawn to match its widths.
    scale: HashMap<String, f32>,
    pub warnings: Vec<String>,
}

fn paint(c: [u8; 3]) -> Fill {
    Fill {
        paint: rgb::Color::new(c[0], c[1], c[2]).into(),
        ..Default::default()
    }
}
fn pen(c: [u8; 3], width: f64) -> Stroke {
    Stroke {
        paint: rgb::Color::new(c[0], c[1], c[2]).into(),
        width: width as f32,
        ..Default::default()
    }
}

impl<'a> Writer<'a> {
    pub fn new(fonts: &'a Fonts) -> Self {
        let mut font_cx = FontContext::new();
        for data in crate::fonts::BUILT_IN {
            font_cx
                .collection
                .register_fonts((*data).to_vec().into(), None);
        }
        Self {
            fonts,
            font_cx,
            layout_cx: LayoutContext::new(),
            cache: HashMap::new(),
            images: HashMap::new(),
            scale: HashMap::new(),
            warnings: Vec::new(),
        }
    }

    pub fn write(&mut self, doc: &Document) -> Result<Vec<u8>, String> {
        self.measure(doc);
        let mut pdf = krilla::Document::new();
        for p in &doc.pages {
            let size = PageSettings::from_wh(doc.width as f32, doc.height as f32)
                .ok_or("the page has no size")?;
            let mut page = pdf.start_page_with(size);
            let mut s = page.surface();
            for item in &self.make_room(&p.items) {
                match item {
                    Item::Line { from, to, stroke } => {
                        let mut b = PathBuilder::new();
                        b.move_to(from.0 as f32, from.1 as f32);
                        b.line_to(to.0 as f32, to.1 as f32);
                        if let Some(path) = b.finish() {
                            s.set_fill(None);
                            s.set_stroke(Some(pen(stroke.colour, stroke.width)));
                            s.draw_path(&path);
                        }
                    }
                    Item::Box {
                        rect,
                        shape,
                        fill,
                        stroke,
                        picture,
                        angle,
                    } => {
                        s.push_transform(&turn(
                            *angle,
                            rect.x + rect.w / 2.0,
                            rect.y + rect.h / 2.0,
                        ));
                        if let (Some(c), Some(path)) = (fill, outline(shape, *rect, 0.0)) {
                            s.set_stroke(None);
                            s.set_fill(Some(paint(*c)));
                            s.draw_path(&path);
                        }
                        if let Some(pic) = picture {
                            self.picture(&mut s, doc, pic, outline(shape, *rect, 0.0));
                        }
                        if let Some(k) = stroke {
                            let inset = if k.outside {
                                -k.width / 2.0
                            } else {
                                k.width / 2.0
                            };
                            if let Some(path) = outline(shape, *rect, inset) {
                                s.set_fill(None);
                                s.set_stroke(Some(pen(k.colour, k.width)));
                                s.draw_path(&path);
                            }
                        }
                        s.pop();
                    }
                    Item::Text { piece, turn: t } => {
                        let (a, x, y) = t.unwrap_or_default();
                        s.push_transform(&turn(a, x, y));
                        self.text(&mut s, piece);
                        s.pop();
                    }
                }
            }
            s.finish();
            page.finish();
        }
        pdf.finish().map_err(|e| format!("{e:?}"))
    }

    /// Moves the words next to a page number aside when it's wider than the one InPage measured.
    fn make_room(&mut self, items: &[Item]) -> Vec<Item> {
        let mut out = items.to_vec();
        for i in 0..out.len() {
            let Item::Text { piece, .. } = &out[i] else {
                continue;
            };
            if !piece.loose {
                continue;
            }
            let piece = piece.clone();
            let (_, layout) = self.shape(&piece);
            let natural = layout.lines().next().map_or(0.0, |l| l.metrics().advance) as f64;
            let extra = natural - (piece.right - piece.left);
            let (to_left, to_right) = match piece.align {
                Align::Right => (extra, 0.0),
                Align::Centre => (extra / 2.0, extra / 2.0),
                _ => (0.0, extra),
            };
            let near = piece.spans[0].style.size;
            let (mut left, mut right) = (piece.left, piece.right);
            // Walk outwards through words that touch.
            let mut moved = vec![i];
            while let Some(k) = (0..out.len()).find(|k| {
                !moved.contains(k)
                    && matches!(&out[*k], Item::Text { piece: q, .. } if (q.baseline - piece.baseline).abs() < 0.01
                        && ((q.right - left).abs() < near || (q.left - right).abs() < near))
            }) {
                moved.push(k);
                let Item::Text { piece: q, .. } = &mut out[k] else { break };
                let by = if (q.right - left).abs() < near {
                    left = q.left;
                    -to_left
                } else {
                    right = q.right;
                    to_right
                };
                q.left += by;
                q.right += by;
            }
        }
        out
    }

    fn measure(&mut self, doc: &Document) {
        let mut ratios: HashMap<String, Vec<f32>> = HashMap::new();
        for item in doc.pages.iter().flat_map(|p| &p.items) {
            let Item::Text { piece, .. } = item else {
                continue;
            };
            let font = &piece.spans[0].style.urdu_font;
            let long = piece
                .spans
                .iter()
                .map(|s| s.text.chars().count())
                .sum::<usize>()
                >= 8;
            if !piece.rtl
                || !long
                || piece
                    .spans
                    .iter()
                    .any(|s| s.style.urdu_font != *font || s.text.contains('\u{FFFD}'))
            {
                continue;
            }
            let (_, layout) = self.shape(piece);
            if let Some(line) = layout.lines().next() {
                ratios
                    .entry(font.clone())
                    .or_default()
                    .push((piece.right - piece.left) as f32 / line.metrics().advance.max(0.01));
            }
        }
        for (font, mut r) in ratios {
            r.sort_by(f32::total_cmp);
            self.scale.insert(font, r[r.len() / 2].clamp(0.5, 1.3));
        }
    }

    fn picture(&mut self, s: &mut Surface, doc: &Document, p: &inp::Picture, clip: Option<Path>) {
        let warnings = &mut self.warnings;
        let image = self.images.entry(p.name.clone()).or_insert_with(|| {
            let png = doc.pictures.get(&p.name).and_then(|d| pictures::png(d));
            let image = png.and_then(|(b, ..)| Image::from_png(b.into(), true).ok());
            if image.is_none() {
                warnings.push(format!(
                    "picture {} is in a form this version can't read",
                    p.name
                ));
            }
            image
        });
        let (Some(image), Some(clip), Some(size)) = (
            image,
            clip,
            Size::from_wh(p.place.w as f32, p.place.h as f32),
        ) else {
            return;
        };
        let (sx, tx) = if p.mirror_x {
            (-1.0, p.place.x + p.place.w)
        } else {
            (1.0, p.place.x)
        };
        let (sy, ty) = if p.mirror_y {
            (-1.0, p.place.y + p.place.h)
        } else {
            (1.0, p.place.y)
        };
        s.push_clip_path(&clip, &FillRule::NonZero);
        s.push_transform(&Transform::from_row(sx, 0.0, 0.0, sy, tx as f32, ty as f32));
        s.draw_image(image.clone(), size);
        s.pop();
        s.pop();
    }

    fn shape(&mut self, piece: &TextPiece) -> (String, Layout<Ink>) {
        // Spaces at the ends would push the line out of place.
        let mut spans = piece.spans.clone();
        while spans.last_mut().is_some_and(|s| {
            s.text.truncate(s.text.trim_end().len());
            s.text.is_empty()
        }) {
            spans.pop();
        }
        while spans.first_mut().is_some_and(|s| {
            s.text = s.text.trim_start().into();
            s.text.is_empty()
        }) {
            spans.remove(0);
        }
        for s in &mut spans {
            s.text = part_noon_ghunna(&s.text);
        }
        // A right-to-left mark, so brackets and numbers at the start don't turn the line around.
        if let Some(s) = spans.first_mut().filter(|_| piece.rtl) {
            s.text.insert(0, '\u{200F}');
        }
        let text: String = spans.iter().map(|s| s.text.as_str()).collect();
        let mut b = self
            .layout_cx
            .ranged_builder(&mut self.font_cx, &text, 1.0, false);
        // Urdu shapes of ۴, ۶ and ۷
        b.push_default(StyleProperty::Locale(
            parley::style::Language::parse("ur").ok(),
        ));
        let mut at = 0;
        for s in &spans {
            let (range, c) = (at..at + s.text.len(), &s.style);
            at = range.end;
            let name = |n: &str| FontFamilyName::Named(Cow::Owned(n.to_string()));
            let (urdu, latin) = (
                name(self.fonts.urdu(&c.urdu_font)),
                name(Fonts::latin(&c.latin_font)),
            );
            let fallback = [
                name("Noto Nastaliq Urdu"),
                name("Noto Naskh Arabic"),
                name("Noto Sans"),
                name("Noto Serif"),
            ];
            let mut list = if piece.rtl {
                vec![urdu, latin]
            } else {
                vec![latin, fallback[2].clone(), urdu]
            };
            list.extend(fallback);
            b.push(
                StyleProperty::FontFamily(FontFamily::List(Cow::Owned(list))),
                range.clone(),
            );
            let scale = if piece.rtl {
                self.scale.get(&c.urdu_font).copied().unwrap_or(1.0)
            } else {
                1.0
            };
            b.push(
                StyleProperty::FontSize(c.size as f32 * scale),
                range.clone(),
            );
            if c.bold {
                b.push(StyleProperty::FontWeight(FontWeight::BOLD), range.clone());
            }
            if c.italic {
                b.push(
                    StyleProperty::FontStyle(parley::style::FontStyle::Italic),
                    range.clone(),
                );
            }
            b.push(
                StyleProperty::Brush(Ink {
                    rgb: c.colour,
                    shift: c.shift as f32,
                    outline: c.outline,
                }),
                range,
            );
        }
        let mut layout = b.build(&text);
        layout.break_all_lines(None);
        (text, layout)
    }

    fn text(&mut self, s: &mut Surface, piece: &TextPiece) {
        let (text, layout) = self.shape(piece);
        let Some(line) = layout.lines().next() else {
            return;
        };
        let natural = line.metrics().advance.max(0.01);
        let room = (piece.right - piece.left) as f32;
        let spaces = text.chars().filter(|c| *c == ' ').count() as f32;
        // Our font is a stand-in, so its widths differ: fill the room InPage's line had, never more.
        let (mut squeeze, mut gap) = (1.0, 0.0);
        if piece.loose {
            // drawn at its own width
        } else if room > 0.0 && natural > room {
            squeeze = room / natural;
        } else if piece.justified && spaces > 0.0 {
            gap = (room - natural) / spaces;
        }
        let width = (natural + gap * spaces) * squeeze;
        let left = if piece.loose {
            let spare = room - natural;
            piece.left as f32
                + match piece.align {
                    Align::Right => spare,
                    Align::Centre => spare / 2.0,
                    _ => 0.0,
                }
        } else if piece.rtl {
            piece.right as f32 - width
        } else {
            piece.left as f32
        };

        s.push_transform(&Transform::from_row(
            squeeze,
            0.0,
            0.0,
            1.0,
            left,
            piece.baseline as f32,
        ));
        let mut pen_x = 0.0;
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(gr) = item else {
                continue;
            };
            let run = gr.run();
            let font = run.font().clone();
            let (data, id) = font.data.into_raw_parts();
            let Some(font) = self.cached(id, font.index, data) else {
                continue;
            };
            let (size, ink) = (run.font_size(), gr.style().brush);
            // Glyph runs split where the style changes; keep only this one's part of the run.
            let style = gr.style_index();
            let mut glyphs = Vec::new();
            let start = pen_x;
            for c in run.visual_clusters().filter(|c| c.style_index() == style) {
                let space = c.is_space_or_nbsp();
                for g in c.glyphs() {
                    let advance = g.advance + if space { gap } else { 0.0 };
                    glyphs.push(KrillaGlyph::new(
                        GlyphId::new(g.id),
                        advance / size,
                        g.x / size,
                        -g.y / size,
                        0.0,
                        c.text_range(),
                        None,
                    ));
                    pen_x += advance;
                }
            }
            if ink.outline {
                s.set_fill(None);
                s.set_stroke(Some(pen(ink.rgb, size as f64 / 75.0)));
            } else {
                // A font with no bold of its own is thickened.
                let thicken = run.synthesis().embolden();
                s.set_stroke(thicken.then(|| pen(ink.rgb, size as f64 / 36.0)));
                s.set_fill(Some(paint(ink.rgb)));
            }
            s.draw_glyphs(
                Point::from_xy(start, ink.shift),
                &glyphs,
                font,
                &text,
                size,
                false,
            );
        }
        s.pop();
    }

    fn cached(
        &mut self,
        id: u64,
        index: u32,
        data: Arc<dyn AsRef<[u8]> + Send + Sync>,
    ) -> Option<Font> {
        if let Some(f) = self.cache.get(&(id, index)) {
            return Some(f.clone());
        }
        let f = Font::new(data.into(), index)?;
        self.cache.insert((id, index), f.clone());
        Some(f)
    }
}

/// A turn about a point, in degrees anticlockwise as seen on the page.
fn turn(degrees: f64, x: f64, y: f64) -> Transform {
    Transform::from_rotate_at(-degrees as f32, x as f32, y as f32)
}

fn outline(shape: &Shape, r: Rect, inset: f64) -> Option<Path> {
    let (x0, y0, x1, y1) = (
        r.x + inset,
        r.y + inset,
        r.x + r.w - inset,
        r.y + r.h - inset,
    );
    let mut b = PathBuilder::new();
    match shape {
        Shape::Rect => b.push_rect(krilla::geom::Rect::from_ltrb(
            x0 as f32, y0 as f32, x1 as f32, y1 as f32,
        )?),
        Shape::Path(points) => {
            let mut curve = Vec::new();
            for &(x, y, kind) in points {
                let (x, y) = (x as f32, y as f32);
                match kind & 6 {
                    6 => b.move_to(x, y),
                    4 => {
                        curve.push((x, y));
                        if let [p, q, e] = curve[..] {
                            b.cubic_to(p.0, p.1, q.0, q.1, e.0, e.1);
                            curve.clear();
                        }
                    }
                    _ => b.line_to(x, y),
                }
                if kind & 1 == 1 {
                    b.close();
                }
            }
        }
        Shape::Ellipse | Shape::Rounded(_) => {
            let (w, h) = (x1 - x0, y1 - y0);
            let (rx, ry) = match shape {
                Shape::Rounded(c) => {
                    let c = (c - inset).clamp(0.0, (w / 2.0).min(h / 2.0).max(0.0));
                    (c, c)
                }
                _ => (w / 2.0, h / 2.0),
            };
            // Quarter circles as curves
            let (kx, ky) = (rx * 0.44772, ry * 0.44772);
            let f = |v: f64| v as f32;
            b.move_to(f(x0 + rx), f(y0));
            b.line_to(f(x1 - rx), f(y0));
            b.cubic_to(f(x1 - kx), f(y0), f(x1), f(y0 + ky), f(x1), f(y0 + ry));
            b.line_to(f(x1), f(y1 - ry));
            b.cubic_to(f(x1), f(y1 - ky), f(x1 - kx), f(y1), f(x1 - rx), f(y1));
            b.line_to(f(x0 + rx), f(y1));
            b.cubic_to(f(x0 + kx), f(y1), f(x0), f(y1 - ky), f(x0), f(y1 - ry));
            b.line_to(f(x0), f(y0 + ry));
            b.cubic_to(f(x0), f(y0 + ky), f(x0 + kx), f(y0), f(x0 + rx), f(y0));
            b.close();
        }
    }
    b.finish()
}
