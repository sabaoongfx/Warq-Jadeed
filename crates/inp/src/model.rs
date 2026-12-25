//! The document as pages and paragraphs, with formatting worked out.

use crate::Result;
use crate::raw::{Line, Lists, Object, RawDoc, Records, RecordsExt, le16, le32, points, utf16z};
use crate::text::{GONE, Text};
use std::ops::Range;

#[derive(Debug, Clone, PartialEq)]
pub struct CharStyle {
    pub urdu_font: String,
    pub latin_font: String,
    /// Points.
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub outline: bool,
    pub colour: [u8; 3],
    /// Points moved down from the baseline (negative: up).
    pub shift: f64,
    /// Horizontal scale; 1 is normal.
    pub width: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Right,
    Centre,
    Justify,
    JustifyAll,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParaStyle {
    pub name: String,
    pub align: Align,
    pub rtl: bool,
    pub start_indent: f64,
    pub end_indent: f64,
    pub first_indent: f64,
    pub space_before: f64,
    pub space_after: f64,
    /// Fixed line height in points; 0 is automatic.
    pub line_height: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub text: String,
    pub style: CharStyle,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Paragraph {
    pub spans: Vec<Span>,
    pub style: ParaStyle,
    /// Its place in a table, if it's in one.
    pub cell: Option<Cell>,
}

/// A table cell. Cells with the same `table` and `row` stand side by side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub table: u32,
    pub row: usize,
    pub cell: u32,
    pub border: bool,
    pub fill: Option<[u8; 3]>,
}

impl Paragraph {
    pub fn text(&self) -> String {
        self.spans.iter().map(|s| s.text.as_str()).collect()
    }
}

/// Text that flows through one chain of boxes.
#[derive(Debug, Clone)]
pub struct Story {
    /// Index of the page it starts on; `None` when it's on a master page or in no box.
    pub page: Option<usize>,
    pub paragraphs: Vec<Paragraph>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Part of a composed line, between two stored edges.
#[derive(Debug, Clone)]
pub struct TextPiece {
    pub left: f64,
    pub right: f64,
    pub baseline: f64,
    pub spans: Vec<Span>,
    pub rtl: bool,
    pub justified: bool,
    /// The paragraph's alignment.
    pub align: Align,
    /// The text isn't the text the edges were measured for (a page number): align it, don't fit it.
    pub loose: bool,
}

#[derive(Debug, Clone)]
pub enum Shape {
    Rect,
    Ellipse,
    Rounded(f64),
    /// Points with their kind: 6 starts, 2 line, 4 curve control; 1 is added when the figure closes.
    Path(Vec<(f64, f64, u8)>),
}

#[derive(Debug, Clone)]
pub struct Stroke {
    pub width: f64,
    pub colour: [u8; 3],
    pub outside: bool,
}

#[derive(Debug, Clone)]
pub struct Picture {
    /// Part name; look it up in [`Document::pictures`].
    pub name: String,
    pub place: Rect,
    pub mirror_x: bool,
    pub mirror_y: bool,
}

#[derive(Debug, Clone)]
pub enum Item {
    Box {
        rect: Rect,
        shape: Shape,
        fill: Option<[u8; 3]>,
        stroke: Option<Stroke>,
        picture: Option<Picture>,
        angle: f64,
    },
    Line {
        from: (f64, f64),
        to: (f64, f64),
        stroke: Stroke,
    },
    /// `turn`: the box's angle in degrees anticlockwise, and its centre.
    Text {
        piece: TextPiece,
        turn: Option<(f64, f64, f64)>,
    },
}

#[derive(Debug, Clone, Default)]
pub struct Page {
    pub number: i64,
    pub items: Vec<Item>,
}

#[derive(Debug)]
pub struct Document {
    pub version: u8,
    pub width: f64,
    pub height: f64,
    /// Left, top, right, bottom.
    pub margins: [f64; 4],
    pub rtl: bool,
    pub pages: Vec<Page>,
    pub stories: Vec<Story>,
    pub pictures: std::collections::BTreeMap<String, Vec<u8>>,
    /// Things that may not have come across as they were.
    pub warnings: Vec<String>,
}

struct FormatRun {
    range: Range<usize>,
    char: CharStyle,
    para: ParaStyle,
    cell: Option<CellFormat>,
}

#[derive(Clone)]
struct CellFormat {
    table: u32,
    cell: u32,
    fill: Option<[u8; 3]>,
    border: Option<Stroke>,
    rtl: bool,
}

/// A table cell's first byte in the text, its look, and its composed lines.
struct PlacedCell {
    start: usize,
    format: CellFormat,
    lines: Vec<Line>,
}

/// Where a story's first box is.
struct Start {
    group: usize,
    down: f64,
    across: f64,
}

struct Column {
    group: usize,
    object: usize,
    pieces: Vec<TextPiece>,
    boxes: Vec<(Rect, CellFormat)>,
}

struct Builder<'a> {
    raw: &'a RawDoc,
    text: Text,
    runs: Vec<FormatRun>,
    cells: Vec<PlacedCell>,
    /// Where each table row starts, in characters.
    rows: Vec<usize>,
    warnings: Vec<String>,
}

fn is_arabic(c: char) -> bool {
    matches!(c, '\u{0600}'..='\u{06FF}' | '\u{0750}'..='\u{077F}' | '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')
}

impl Document {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        let raw = RawDoc::read(bytes)?;
        let text = if raw.unicode {
            Text::utf16(&raw.text)
        } else {
            Text::legacy(&raw.text, raw.reversed_digits)
        };
        let mut b = Builder {
            raw: &raw,
            text,
            runs: Vec::new(),
            cells: Vec::new(),
            rows: Vec::new(),
            warnings: Vec::new(),
        };
        b.resolve_runs();
        b.find_cells();
        let (pages, stories) = b.build();
        let mut warnings = b.warnings;
        if !b.text.unknown.is_empty() {
            let codes: Vec<_> = b.text.unknown.keys().map(|c| format!("{c:02X}")).collect();
            let n: usize = b.text.unknown.values().sum();
            warnings.push(format!(
                "{n} letters have unknown codes and are shown as \u{FFFD} (codes {})",
                codes.join(" ")
            ));
        }
        if b.text.other_language > 0 {
            warnings.push(format!(
                "{} Sindhi or Pashto letters can't be read yet and are shown as \u{FFFD}",
                b.text.other_language
            ));
        }
        if raw.unknown_records > 0 {
            warnings.push(format!(
                "{} formatting lists hold records this version doesn't know",
                raw.unknown_records
            ));
        }
        let s = &raw.setup;
        let at = |code, or| s.points(code).unwrap_or(or);
        Ok(Self {
            version: raw.version,
            width: at(0x0106, 595.28),
            height: at(0x0107, 841.89),
            margins: [
                at(0x0108, 36.0),
                at(0x0109, 36.0),
                at(0x010A, 36.0),
                at(0x010B, 36.0),
            ],
            rtl: s.short(0x0111).unwrap_or(1) == 1,
            pages,
            stories,
            warnings,
            pictures: raw.pictures,
        })
    }
}

impl Builder<'_> {
    // ---- formatting

    /// A style's records on top of those of the styles it is based on (`link` names the base).
    fn style(table: &[Records], i: usize, link: u16, depth: u8) -> Records {
        let Some(own) = table.get(i) else {
            return Records::new();
        };
        let mut out = match own.long(link) {
            Some(base) if base as usize != i && depth < 16 => {
                Self::style(table, base as usize, link, depth + 1)
            }
            _ => Records::new(),
        };
        out.extend(own.iter().map(|(k, v)| (*k, v.clone())));
        out
    }

    fn colour(&self, i: usize) -> Option<[u8; 3]> {
        self.raw.colours.get(i).filter(|c| !c.none).map(|c| c.rgb)
    }

    fn resolve_runs(&mut self) {
        let raw = self.raw;
        let font = |i: Option<u16>, or: usize| {
            raw.fonts
                .get(i.map_or(or, usize::from))
                .cloned()
                .unwrap_or_default()
        };
        let mut at = 0;
        for run in &raw.runs {
            let slot = run
                .records
                .long(0x0080)
                .filter(|v| *v != u32::MAX)
                .unwrap_or(0) as usize;
            let mut r = Self::style(&raw.styles, slot, 0x0080, 0);
            let name = r
                .payload(0x7FE6)
                .map(|p| {
                    if raw.version < 3 {
                        crate::raw::latin_z(p)
                    } else {
                        utf16z(p)
                    }
                })
                .unwrap_or_default();
            if let Some(cs) = run
                .records
                .long(0x0004)
                .filter(|v| *v != 0 && (*v as usize) < raw.char_styles.len())
            {
                // A character style replaces all the paragraph style's character values.
                r.retain(|k, _| !(0x7F00..=0x7F10).contains(k) && !matches!(k, 0x0201 | 0x0202));
                r.extend(Self::style(&raw.char_styles, cs as usize, 0x0004, 0));
            }
            r.extend(run.records.iter().map(|(k, v)| (*k, v.clone())));

            let size = r.points(0x7F00).filter(|s| *s > 0.0).unwrap_or(12.0);
            let flag = |code| r.short(code).is_some_and(|v| v != 0);
            let shift = match r.long(0x7F05) {
                Some(v) if v >> 16 == 0x3FFF => size * (v as u16 as i16) as f64 / 1000.0,
                Some(v) => points(v),
                None => 0.0,
            };
            let char = CharStyle {
                urdu_font: font(r.short(0x0202), 0),
                latin_font: font(r.short(0x0201), 1),
                size,
                bold: r.short(0x7F02).unwrap_or(400) >= 600,
                italic: flag(0x7F03),
                underline: flag(0x7F04),
                outline: flag(0x7F0A) || flag(0x7F0C),
                colour: self
                    .colour(r.short(0x7F07).unwrap_or(2) as usize)
                    .unwrap_or([0; 3]),
                shift,
                width: r.short(0x7F01).filter(|w| *w > 0).unwrap_or(1000) as f64 / 1000.0,
            };
            let len = |code| r.points(code).unwrap_or(0.0);
            let para = ParaStyle {
                name,
                align: match r.short(0x7F80).unwrap_or(0) {
                    1 => Align::Right,
                    2 => Align::Centre,
                    3 => Align::Justify,
                    4 => Align::JustifyAll,
                    _ => Align::Left,
                },
                rtl: r.short(0x7F92).unwrap_or(1) != 0,
                start_indent: len(0x7F81),
                end_indent: len(0x7F82),
                first_indent: len(0x7F83),
                space_before: len(0x7F8E),
                space_after: len(0x7F8F),
                line_height: len(0x7F8A),
            };
            let cell = r
                .get(&0x7FE0)
                .and_then(|v| Some((le32(v, 0)?, le32(v, 4)?)))
                .filter(|c| c.0 != 0)
                .map(|(table, cell)| CellFormat {
                    table,
                    cell,
                    fill: self.colour(r.short(0x7F22).unwrap_or(0) as usize),
                    border: (r.short(0x7F20).unwrap_or(0) != 0).then(|| Stroke {
                        width: r.points(0x7F21).unwrap_or(1.0),
                        colour: self
                            .colour(r.short(0x7F24).unwrap_or(2) as usize)
                            .unwrap_or([0; 3]),
                        outside: false,
                    }),
                    rtl: r.short(0x7FE7).unwrap_or(1) != 0,
                });
            let (a, b) = (self.text.index(at), self.text.index(at + run.text_len));
            at += run.text_len;
            if a < b {
                self.runs.push(FormatRun {
                    range: a..b,
                    char,
                    para,
                    cell,
                });
            }
        }
        if at < self.raw.text.len() {
            self.warnings
                .push("some text at the end has no formatting stored".into());
        }
    }

    /// Pairs the cells in the text with their composed lines; both are in the same order.
    fn find_cells(&mut self) {
        let text = &self.raw.text;
        let mut found: Vec<(usize, CellFormat)> = Vec::new();
        let (mut at, mut start, mut last) = (0, 0, None);
        while at < text.len() {
            let mark = if self.raw.unicode {
                le16(text, at) == Some(13)
            } else {
                text[at] == 13
            };
            at += if self.raw.unicode || (4..=7).contains(&text[at]) {
                2
            } else {
                1
            };
            if mark || at >= text.len() {
                let cell = self
                    .run_at(self.text.index(start))
                    .and_then(|r| r.cell.clone());
                let id = cell.as_ref().map(|c| (c.table, c.cell));
                if let Some(c) = cell.filter(|_| id != last) {
                    found.push((start, c));
                }
                (last, start) = (id, at);
            }
        }
        for (id, lists) in &self.raw.tables {
            let mut lines = lists.lines.iter();
            let frames = lists.frames.iter().filter(|f| {
                le32(&f.body, 32) != Some(u32::MAX)
                    && (le32(&f.body, 4) != Some(0) || le32(&f.body, 16) != Some(0))
            });
            let mine: Vec<_> = found.iter().filter(|c| c.1.table == *id).collect();
            for ((start, format), f) in mine.into_iter().zip(frames) {
                let (mut used, mut own) = (0u32, Vec::new());
                while used < f.used {
                    let Some(l) = lines.next() else { break };
                    used = used.saturating_add(l.height);
                    own.push(l.clone());
                }
                self.cells.push(PlacedCell {
                    start: *start,
                    format: format.clone(),
                    lines: own,
                });
            }
        }
        self.cells.sort_by_key(|c| c.start);
    }

    /// A table row: one line whose segments are the row's cells. False for any other line.
    fn table_row(&mut self, l: &Line, start: usize, x: f64, y: f64, column: &mut Column) -> bool {
        let b = &l.body;
        let n = le16(b, 4).unwrap_or(0) as usize;
        let each = if self.raw.unicode { 34 } else { 30 };
        if n == 0
            || l.text_len == 0
            || b.len() < 16 + each * n
            || b[16..]
                .chunks_exact(each)
                .take(n)
                .any(|s| le16(s, 0) != Some(0x7F87))
        {
            return false;
        }
        // A merged cell leaves places of no width for the columns it covers.
        let edge = |s: &[u8], at| le32(s, at).map_or(0.0, points);
        let mut places: Vec<(f64, f64)> = b[16..]
            .chunks_exact(each)
            .take(n)
            .map(|s| (edge(s, 8), edge(s, 12)))
            .filter(|p| p.1 - p.0 > 0.01)
            .collect();
        places.sort_by(|a, b| a.0.total_cmp(&b.0));
        let cells: Vec<&PlacedCell> = self
            .cells
            .iter()
            .filter(|c| (start..start + l.text_len).contains(&c.start))
            .collect();
        if cells.first().is_some_and(|c| c.format.rtl) {
            places.reverse();
        }
        let short = cells.len() > places.len();
        for (c, (left, right)) in cells.iter().zip(places) {
            let rect = Rect {
                x: x + left,
                y,
                w: right - left,
                h: points(l.height),
            };
            let inset = c.format.border.as_ref().map_or(0.0, |s| s.width);
            let (mut down, mut at) = (y + inset, c.start);
            for l in &c.lines {
                self.line(
                    &l.body,
                    at,
                    l.text_len,
                    rect.x + inset,
                    down,
                    &mut column.pieces,
                );
                down += points(l.height);
                at += l.text_len;
            }
            column.boxes.push((rect, c.format.clone()));
        }
        if short {
            self.warnings.push(
                "a table row has more cells than places; some are in the text formats only".into(),
            );
        }
        self.rows.push(self.text.index(start));
        true
    }

    fn run_at(&self, i: usize) -> Option<&FormatRun> {
        let k = self.runs.partition_point(|r| r.range.end <= i);
        self.runs.get(k).or(self.runs.last())
    }

    /// Text split where the formatting changes. `map` turns each stored character into text, or drops it.
    fn spans(&self, range: Range<usize>, map: impl Fn(char) -> Option<char>) -> Vec<Span> {
        let mut out: Vec<Span> = Vec::new();
        for i in range {
            let (Some(c), Some(run)) = (map(self.text.chars[i]), self.run_at(i)) else {
                continue;
            };
            match out.last_mut() {
                Some(s) if s.style == run.char => s.text.push(c),
                _ => out.push(Span {
                    text: c.into(),
                    style: run.char.clone(),
                }),
            }
        }
        out
    }

    fn paragraphs(&self, range: Range<usize>) -> Vec<Paragraph> {
        let mut out = Vec::new();
        let mut start = range.start;
        while start < range.end {
            let end = (start..range.end)
                .find(|i| self.text.chars[*i] == '\r')
                .unwrap_or(range.end);
            let spans = self.spans(start..end, |c| match c {
                '\u{0B}' => Some('\n'),
                '\t' => Some('\t'),
                c if c == GONE || c < ' ' => None,
                c => Some(c),
            });
            if let Some(run) = self.run_at(start) {
                let cell = run.cell.as_ref().map(|c| Cell {
                    table: c.table,
                    row: self.rows.partition_point(|r| *r <= start),
                    cell: c.cell,
                    border: c.border.is_some(),
                    fill: c.fill,
                });
                out.push(Paragraph {
                    spans,
                    style: run.para.clone(),
                    cell,
                });
            }
            start = end + 1;
        }
        out
    }

    // ---- pages

    /// A group's objects, each on top of the master object it copies.
    fn objects(&self, group: usize) -> Vec<Object> {
        let groups = &self.raw.groups;
        let own = groups.get(group).map(Vec::as_slice).unwrap_or_default();
        own.iter()
            .map(|o| {
                let mut records = master_of(o)
                    .and_then(|(g, i)| Some(groups.get(g)?.get(i)?.records.clone()))
                    .unwrap_or_default();
                records.extend(o.records.iter().map(|(k, v)| (*k, v.clone())));
                Object {
                    kind: o.kind,
                    records,
                }
            })
            .collect()
    }

    fn margin_box(&self, group: usize) -> Rect {
        let s = &self.raw.setup;
        let at = |code, or| s.points(code).unwrap_or(or);
        let (mut left, mut right) = (at(0x0108, 36.0), at(0x010A, 36.0));
        let rtl = s.short(0x0111).unwrap_or(1) == 1;
        if s.short(0x010C).unwrap_or(0) != 0 && (group % 2 == 1) == rtl {
            std::mem::swap(&mut left, &mut right); // left-hand page of a double-sided document
        }
        let top = at(0x0109, 36.0);
        Rect {
            x: left,
            y: top,
            w: at(0x0106, 595.28) - left - right,
            h: at(0x0107, 841.89) - top - at(0x010B, 36.0),
        }
    }

    fn frame(o: &Object) -> Option<Rect> {
        let r = &o.records;
        let f = Rect {
            x: r.points(0x7E00)?,
            y: r.points(0x7E01)?,
            w: r.points(0x7E02)?,
            h: r.points(0x7E03)?,
        };
        (f.w > 0.0 && f.h > 0.0).then_some(f)
    }

    /// Reads composed lines into columns and stories. `at` is the byte position in the text.
    fn place(
        &mut self,
        lists: &Lists,
        at: &mut usize,
        columns: &mut Vec<Column>,
    ) -> Vec<(Option<Start>, Range<usize>)> {
        let mut lines = lists.lines.iter().peekable();
        let mut stories = Vec::new();
        let (mut first_group, mut start) = (None, *at);
        let mut hidden = false;
        for f in &lists.frames {
            let (h, w) = (
                le32(&f.body, 0).map_or(0.0, points),
                le32(&f.body, 4).map_or(0.0, points),
            );
            let closing = h == 0.0 && w == 0.0;
            let object = le16(&f.body, 16).unwrap_or(0) as usize;
            let group = le16(&f.body, 18).unwrap_or(0) as usize;
            let mut column = Column {
                group,
                object,
                pieces: Vec::new(),
                boxes: Vec::new(),
            };
            let objects = self.objects(group);
            let o = objects.get(object);
            let mut area = o
                .and_then(Self::frame)
                .unwrap_or_else(|| self.margin_box(group));
            if let Some(o) = o {
                let inset =
                    [0x7E08, 0x7E09, 0x7E0A, 0x7E0B].map(|c| o.records.points(c).unwrap_or(0.0));
                let borders_only = o.records.short(0x7E0C).unwrap_or(0) != 0
                    && o.records.short(0x7E15).unwrap_or(0) == 0;
                if !borders_only {
                    area.x += inset[0];
                    area.y += inset[1];
                    area.w = (area.w - inset[0] - inset[2]).max(1.0);
                }
            }
            let of = |code| {
                o.and_then(|o| o.records.get(&code).cloned())
                    .or_else(|| self.raw.setup.get(&code).cloned())
            };
            let count = of(0x0305).and_then(|v| le16(&v, 0)).unwrap_or(1).max(1) as usize;
            let gutter = of(0x0306).and_then(|v| le32(&v, 0)).map_or(12.0, points);
            let nth = (le16(&f.body, 32).unwrap_or(0) as usize).min(count - 1);
            let rtl = self.runs.first().is_none_or(|r| r.para.rtl);
            let x = area.x + if rtl { count - 1 - nth } else { nth } as f64 * (w + gutter);

            let (mut used, mut y) = (0u32, area.y);
            while used < f.used {
                let Some(l) = lines.next() else { break };
                if !closing {
                    if y - area.y + points(l.height) > h + 0.5 && l.body.len() > 16 {
                        hidden = true;
                    } else if !self.table_row(l, *at, x, y, &mut column) {
                        self.line(&l.body, *at, l.text_len, x, y, &mut column.pieces);
                    }
                }
                used = used.saturating_add(l.height);
                y += points(l.height);
                *at += l.text_len;
            }
            if closing {
                stories.push((first_group.take(), start..*at));
                start = *at;
            } else {
                let across = if rtl { -(area.x + area.w) } else { area.x };
                first_group = first_group.or(Some(Start {
                    group,
                    down: area.y,
                    across,
                }));
                columns.push(column);
            }
        }
        if *at > start {
            stories.push((first_group, start..*at));
        }
        if hidden {
            self.warnings.push("a text box holds more text than it shows; the hidden part is in the text formats only".into());
        }
        stories
    }

    fn line(&self, b: &[u8], start: usize, len: usize, x: f64, y: f64, out: &mut Vec<TextPiece>) {
        let Some(n) = le16(b, 4).map(usize::from).filter(|n| *n > 0) else {
            return;
        };
        let each = if self.raw.unicode { 34 } else { 30 };
        if b.len() < 16 + each * n {
            return;
        }
        let baseline = y + le32(b, 0).map_or(0.0, points);
        let mut segments: Vec<&[u8]> = b[16..].chunks_exact(each).take(n).collect();
        segments.sort_by_key(|s| le16(s, 4));
        let mut end = usize::MAX;
        // A stretch of spaces stored on its own, kept in case the next words follow on closely.
        let mut space: Option<(usize, usize, Vec<Span>)> = None;
        for s in segments {
            // Tabs, inline objects and paragraph marks draw nothing.
            if matches!(le16(s, 0), Some(0x7F00 | 0x7F02 | 0x7F03)) {
                continue;
            }
            let edge = |at| {
                self.text
                    .index(start + (le16(s, at).unwrap_or(0) as usize).min(len))
            };
            let (from, to) = (edge(4), edge(6));
            let spans = self.spans(from..to, |c| match c {
                GONE | '\r' => None,
                '\u{02}' => Some(c), // the page number; filled in per page
                c if c < ' ' => None,
                c => Some(c),
            });
            if spans.iter().all(|s| s.text.trim().is_empty()) {
                space = (from < to && end == from).then_some((from, to, spans));
                continue;
            }
            let has = |f: &dyn Fn(char) -> bool| spans.iter().any(|s| s.text.chars().any(f));
            // Brackets and stops on their own take the paragraph's direction.
            let rtl = has(&|c| is_arabic(c) || c == '\u{FFFD}')
                || !has(&|c| c.is_alphanumeric() || c == '\u{02}')
                    && self.run_at(from).is_some_and(|r| r.para.rtl);
            // ... unless they carry on a left-to-right phrase.
            let left = le32(s, 8).map_or(0.0, points) + x;
            let carries_on = end == from
                && out
                    .last()
                    .is_some_and(|p| !p.rtl && (left - p.right).abs() < 1.0);
            let rtl = rtl && !(carries_on && !has(&|c| is_arabic(c) || c == '\u{FFFD}'));
            let mut piece = TextPiece {
                left: x + le32(s, 8).map_or(0.0, points),
                right: x + le32(s, 12).map_or(0.0, points),
                baseline,
                rtl,
                spans,
                justified: le32(s, 22).is_some_and(|v| v as i32 > 0),
                align: self.run_at(from).map_or(Align::Left, |r| r.para.align),
                loose: false,
            };
            // InPage cuts a line wherever it adjusts the spacing. Neighbours are joined again, so words keep their shape.
            let near = piece.spans[0].style.size / 4.0;
            let mut from = from;
            if let Some((a, _, mut spans)) = space.take().filter(|s| s.1 == from) {
                if out.last().is_some_and(|p| {
                    let gap = if p.rtl {
                        p.left - piece.right
                    } else {
                        piece.left - p.right
                    };
                    p.rtl == piece.rtl && gap.abs() < near * 2.0
                }) {
                    spans.append(&mut piece.spans);
                    piece.spans = spans;
                    from = a;
                }
            }
            match out.last_mut() {
                Some(p)
                    if end == from
                        && p.rtl == piece.rtl
                        && (if p.rtl {
                            p.left - piece.right
                        } else {
                            piece.left - p.right
                        })
                        .abs()
                            < near * 2.0 =>
                {
                    (p.left, p.right) = (p.left.min(piece.left), p.right.max(piece.right));
                    p.justified |= piece.justified;
                    for s in piece.spans {
                        match p.spans.last_mut() {
                            Some(l) if l.style == s.style => l.text += &s.text,
                            _ => p.spans.push(s),
                        }
                    }
                }
                _ => out.push(piece),
            }
            end = to;
        }
    }

    fn build(&mut self) -> (Vec<Page>, Vec<Story>) {
        let raw = self.raw;
        let (mut at, mut columns) = (0, Vec::new());
        let mut found = self.place(&raw.lists, &mut at, &mut columns);
        self.rows.sort_unstable();
        if at < raw.text.len() {
            // Nothing is dropped silently: text in no composed line still goes to the text formats.
            found.push((None, at..raw.text.len()));
            if raw.text.len() - at > 4 {
                self.warnings.push(
                    "some text isn't laid out on any page; it's at the end of the text formats"
                        .into(),
                );
            }
        }
        // Reading order: down each page, boxes side by side in the document's direction.
        found.sort_by(|(a, _), (b, _)| match (a, b) {
            (Some(a), Some(b)) => (a.group.cmp(&b.group))
                .then((a.down / 12.0).round().total_cmp(&(b.down / 12.0).round()))
                .then(a.across.total_cmp(&b.across)),
            _ => a.is_none().cmp(&b.is_none()),
        });
        let mut stories: Vec<Story> = found
            .into_iter()
            .map(|(g, r)| Story {
                page: g.and_then(|g| g.group.checked_sub(raw.first_page)),
                paragraphs: self.paragraphs(self.text.index(r.start)..self.text.index(r.end)),
            })
            .filter(|s| s.paragraphs.iter().any(|p| !p.text().trim().is_empty()))
            .collect();
        stories.sort_by_key(|s| s.page.unwrap_or(usize::MAX));

        let first_number = raw.setup.short(0x0104).unwrap_or(1) as i64;
        let pages = (raw.first_page..raw.groups.len())
            .map(|g| self.page(g, first_number + (g - raw.first_page) as i64, &columns))
            .collect();
        (pages, stories)
    }

    fn page(&self, group: usize, number: i64, columns: &[Column]) -> Page {
        let objects = self.objects(group);
        let shown = |o: &Object| {
            o.records.short(0x7E10) != Some(0) && o.records.short(0x7E17).unwrap_or(0) == 0
        };
        let mut page = Page {
            number,
            items: Vec::new(),
        };
        let mut text = Vec::new();
        for (i, o) in objects.iter().enumerate().filter(|(_, o)| shown(o)) {
            self.draw(o, group, &mut page.items);
            if o.kind != 3 {
                continue;
            }
            let rect = Self::frame(o).unwrap_or_else(|| self.margin_box(group));
            let angle = o.records.long(0x7E1A).unwrap_or(0) as i32 as f64 / 1000.0;
            let turn =
                (angle != 0.0).then_some((angle, rect.x + rect.w / 2.0, rect.y + rect.h / 2.0));
            let mut own = columns
                .iter()
                .filter(|c| c.group == group && c.object == i)
                .peekable();
            // A master text box with no text of its own here (a page number, a running head) shows the master's.
            let (mut source, mut dx, mut dy) = ((group, i), 0.0, 0.0);
            if own.peek().is_none() {
                if let Some((g, k)) = master_of(&raw_object(self.raw, group, i)) {
                    let m = self
                        .objects(g)
                        .get(k)
                        .and_then(Self::frame)
                        .unwrap_or_else(|| self.margin_box(g));
                    (source, dx, dy) = ((g, k), rect.x - m.x, rect.y - m.y);
                }
            }
            for c in columns.iter().filter(|c| (c.group, c.object) == source) {
                for (r, f) in &c.boxes {
                    let mut r = Rect {
                        x: r.x + dx,
                        y: r.y + dy,
                        ..*r
                    };
                    if let Some((a, ox, oy)) = turn {
                        // Turn the cell's centre with its text box.
                        let (sin, cos) = a.to_radians().sin_cos();
                        let (cx, cy) = (r.x + r.w / 2.0 - ox, r.y + r.h / 2.0 - oy);
                        (r.x, r.y) = (
                            ox + cx * cos + cy * sin - r.w / 2.0,
                            oy + cy * cos - cx * sin - r.h / 2.0,
                        );
                    }
                    if f.fill.is_some() || f.border.is_some() {
                        let angle = turn.map_or(0.0, |t| t.0);
                        text.push(Item::Box {
                            rect: r,
                            shape: Shape::Rect,
                            fill: f.fill,
                            stroke: f.border.clone(),
                            picture: None,
                            angle,
                        });
                    }
                }
                for p in &c.pieces {
                    let mut p = p.clone();
                    (p.left, p.right, p.baseline) = (p.left + dx, p.right + dx, p.baseline + dy);
                    let numbered = p.spans.iter().any(|s| s.text.contains('\u{02}'));
                    p.loose = numbered;
                    for s in &mut p.spans {
                        if s.text.contains('\u{02}') {
                            s.text = s.text.replace('\u{02}', &number.to_string());
                        }
                    }
                    text.push(Item::Text { piece: p, turn });
                }
            }
        }
        page.items.extend(text);
        page
    }

    /// The painted part of an object: fill, picture, border.
    fn draw(&self, o: &Object, group: usize, out: &mut Vec<Item>) {
        let r = &o.records;
        let stroke = || {
            let style = r.short(0x7E15).unwrap_or(u16::from(o.kind == 4));
            let width = r.points(0x7E05).unwrap_or(1.0);
            let colour = self.colour(r.short(0x7E06).unwrap_or(2) as usize)?;
            (style != 0 && width > 0.0).then_some(Stroke {
                width,
                colour,
                outside: r.short(0x7E07) == Some(1),
            })
        };
        if o.kind == 4 {
            let (Some(x), Some(y), Some(stroke)) = (r.points(0x7E00), r.points(0x7E01), stroke())
            else {
                return;
            };
            let to = (
                x + r.points(0x7E02).unwrap_or(0.0),
                y + r.points(0x7E03).unwrap_or(0.0),
            );
            out.push(Item::Line {
                from: (x, y),
                to,
                stroke,
            });
            return;
        }
        if o.kind != 3 && o.kind != 5 {
            return;
        }
        let rect = match Self::frame(o) {
            Some(f) => f,
            None if o.kind == 3 => self.margin_box(group),
            None => return,
        };
        let shape = match r.short(0x0505).unwrap_or(0) {
            1 => Shape::Ellipse,
            2 => Shape::Rounded(r.points(0x0506).unwrap_or(18.0)),
            6 | 7 => {
                let kinds = r.payload(0x7E1C).unwrap_or_default();
                let pts = r
                    .payload(0x7E1B)
                    .unwrap_or_default()
                    .chunks_exact(8)
                    .enumerate();
                let kind = |k: usize| kinds.get(k).copied().unwrap_or(if k == 0 { 6 } else { 2 });
                Shape::Path(
                    pts.map(|(k, p)| {
                        (
                            points(le32(p, 0).unwrap_or(0)),
                            points(le32(p, 4).unwrap_or(0)),
                            kind(k),
                        )
                    })
                    .collect(),
                )
            }
            _ => Shape::Rect,
        };
        let (fill, stroke) = (self.colour(r.short(0x7E0E).unwrap_or(0) as usize), stroke());
        let picture = (o.kind == 5 && r.short(0x050C).unwrap_or(0) == 0)
            .then(|| self.picture(r, rect))
            .flatten();
        if fill.is_some() || stroke.is_some() || picture.is_some() {
            let angle = r.long(0x7E1A).unwrap_or(0) as i32 as f64 / 1000.0;
            out.push(Item::Box {
                rect,
                shape,
                fill,
                stroke,
                picture,
                angle,
            });
        }
    }

    fn picture(&self, r: &Records, frame: Rect) -> Option<Picture> {
        let p = r.payload(0x0500)?;
        let name = if self.raw.version < 3 {
            crate::raw::latin_z(p)
        } else {
            utf16z(p)
        };
        let name = name.trim_start_matches('*').to_string();
        if name.is_empty() {
            return None;
        }
        let flag = |code| r.short(code).is_some_and(|v| v != 0);
        let mut place = frame;
        // A bitmap is shown at its own size times its scale; a metafile fills its box.
        if let (Some(w), Some(h), false) = (
            r.points(0x0503),
            r.points(0x0504),
            r.short(0x050A) == Some(8),
        ) {
            if w > 0.0 && h > 0.0 {
                let scale = |code| r.short(code).filter(|v| *v > 0).unwrap_or(1000) as f64 / 1000.0;
                (place.w, place.h) = (w * scale(0x0508), h * scale(0x0509));
                let (across, down) = (
                    r.points(0x0501).unwrap_or(0.0),
                    r.points(0x0502).unwrap_or(0.0),
                );
                let rtl = self.raw.setup.short(0x0111).unwrap_or(1) == 1;
                place.x = if rtl {
                    frame.x + frame.w - across - place.w
                } else {
                    frame.x + across
                };
                place.y = frame.y + down;
            }
        }
        Some(Picture {
            name,
            place,
            mirror_x: flag(0x0512),
            mirror_y: flag(0x0513),
        })
    }
}

fn raw_object(raw: &RawDoc, group: usize, i: usize) -> Object {
    raw.groups[group][i].clone()
}

/// The master object this one copies, as group and index.
fn master_of(o: &Object) -> Option<(usize, usize)> {
    o.records
        .long(0x0080)
        .filter(|v| *v != u32::MAX)
        .map(|v| ((v >> 16) as usize, (v & 0xFFFF) as usize))
}
