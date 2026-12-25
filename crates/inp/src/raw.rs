//! The file as stored: container, objects, formatting records, text and composed lines.
//! The structure follows Grabwell Urdu Publisher's reader (MIT); see THIRD-PARTY-NOTICES.md.

use crate::record_sizes::{group_limit, value_bytes};
use crate::{Error, Result};
use std::collections::BTreeMap;
use std::io::{Cursor, Read};

pub fn le16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}
pub fn le32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// Lengths are stored in 1/2000 of a point.
pub fn points(units: u32) -> f64 {
    units as i32 as f64 / 2000.0
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.at.checked_add(n).filter(|e| *e <= self.b.len());
        let end =
            end.ok_or_else(|| Error::Damaged(format!("the file ends early, at byte {}", self.at)))?;
        let s = &self.b[self.at..end];
        self.at = end;
        Ok(s)
    }
    fn u16(&mut self) -> Result<u16> {
        self.take(2).map(|b| u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Result<u32> {
        self.take(4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn sized(&mut self) -> Result<&'a [u8]> {
        let n = self.u32()? as usize;
        self.take(n)
    }
}

/// Formatting values by record code. A later record replaces an earlier one with the same code.
pub type Records = BTreeMap<u16, Vec<u8>>;

pub trait RecordsExt {
    fn short(&self, code: u16) -> Option<u16>;
    fn long(&self, code: u16) -> Option<u32>;
    fn points(&self, code: u16) -> Option<f64>;
    fn payload(&self, code: u16) -> Option<&[u8]>;
}

impl RecordsExt for Records {
    fn short(&self, code: u16) -> Option<u16> {
        le16(self.get(&code)?, 0)
    }
    fn long(&self, code: u16) -> Option<u32> {
        le32(self.get(&code)?, 0)
    }
    fn points(&self, code: u16) -> Option<f64> {
        self.long(code).map(points)
    }
    /// The bytes after a length-prefixed record's 4-byte length.
    fn payload(&self, code: u16) -> Option<&[u8]> {
        self.get(&code)?.get(4..)
    }
}

/// Length of the record at `at`, its code included; `None` if the code isn't known.
fn record_len(b: &[u8], at: usize, old: bool, depth: u8) -> Option<usize> {
    let code = le16(b, at)?;
    match code {
        0x7F93 if old => return Some(12), // tab stops were shorter before InPage 3
        0x2085 | 0x081D => return Some(4),
        _ => {}
    }
    if (code & 0xFF) as u8 > group_limit((code >> 8) as u8)? {
        return None;
    }
    match code {
        0x7F40 | 0x7F9A | 0x7F9B if depth < 8 => Some(2 + record_len(b, at + 2, old, depth + 1)?),
        0x0500 | 0x050E | 0x7E1B | 0x7E1C | 0x7FE6 => 6usize.checked_add(le32(b, at + 2)? as usize),
        _ => Some(2 + value_bytes(code)),
    }
}

/// Reads a run of records. The flag is false when an unknown code stopped the reading early.
pub fn parse_records(b: &[u8], old: bool) -> (Records, bool) {
    let (mut out, mut at) = (Records::new(), 0);
    while at < b.len() {
        let Some(end) = record_len(b, at, old, 0)
            .and_then(|n| at.checked_add(n))
            .filter(|e| *e <= b.len())
        else {
            return (out, false);
        };
        out.insert(le16(b, at).unwrap_or(0), b[at + 2..end].to_vec());
        at = end;
    }
    (out, true)
}

/// A page, text box, shape or picture.
#[derive(Debug, Clone)]
pub struct Object {
    pub kind: u16,
    pub records: Records,
}

impl Object {
    fn read(r: &mut Reader, old: bool) -> Result<Self> {
        let kind = r.u16()?;
        r.take(6)?; // id, flags
        let (records, _) = parse_records(r.sized()?, old);
        if kind == 3 && records.contains_key(&0x0301) {
            r.take(4)?; // link to a story
        }
        Ok(Self { kind, records })
    }
}

/// A column of a text box, as composed.
#[derive(Debug)]
pub struct Frame {
    pub used: u32,
    pub body: Vec<u8>,
}

/// A composed line.
#[derive(Debug, Clone)]
pub struct Line {
    pub text_len: usize,
    pub height: u32,
    pub body: Vec<u8>,
}

#[derive(Debug, Default)]
pub struct Lists {
    pub frames: Vec<Frame>,
    pub lines: Vec<Line>,
}

impl Lists {
    fn read(r: &mut Reader) -> Result<Self> {
        let mut out = Self::default();
        loop {
            let (n, used, _ids) = (r.u32()?, r.u32()?, r.u32()?);
            if n == u32::MAX {
                break;
            }
            out.frames.push(Frame {
                used,
                body: r.take(n as usize)?.to_vec(),
            });
        }
        loop {
            let (text_len, height, _mark, n) = (r.u32()?, r.u32()?, r.u32()?, r.u32()?);
            if text_len == u32::MAX {
                break;
            }
            out.lines.push(Line {
                text_len: text_len as usize,
                height,
                body: r.take(n as usize)?.to_vec(),
            });
        }
        Ok(out)
    }
}

#[derive(Debug)]
pub struct Run {
    pub text_len: usize,
    pub records: Records,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Colour {
    pub name: String,
    pub rgb: [u8; 3],
    pub none: bool,
}

#[derive(Debug)]
pub struct RawDoc {
    pub version: u8,
    /// Text is UTF-16 (InPage 3); otherwise InPage's own 8-bit code.
    pub unicode: bool,
    /// Digits are stored back to front.
    pub reversed_digits: bool,
    pub setup: Records,
    pub first_page: usize,
    pub groups: Vec<Vec<Object>>,
    pub colours: Vec<Colour>,
    pub styles: Vec<Records>,
    pub char_styles: Vec<Records>,
    pub fonts: Vec<String>,
    pub text: Vec<u8>,
    pub runs: Vec<Run>,
    pub lists: Lists,
    /// Each table's id and the lines in its cells.
    pub tables: Vec<(u32, Lists)>,
    /// Picture data by part name.
    pub pictures: BTreeMap<String, Vec<u8>>,
    pub unknown_records: usize,
}

pub fn utf16z(b: &[u8]) -> String {
    let units: Vec<u16> = b
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|u| *u != 0)
        .collect();
    String::from_utf16_lossy(&units)
}
pub fn latin_z(b: &[u8]) -> String {
    b.iter()
        .take_while(|c| **c != 0)
        .map(|c| crate::text::latin(*c))
        .collect()
}

const FLAT_HEADER: &[u8] = b"This is an InPage Document.\x1a\n\n\n\n";
/// More than any real document; guards against damaged or hostile files.
const MAX_PART: u64 = 512 << 20;

impl RawDoc {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        if let Some(main) = bytes.strip_prefix(FLAT_HEADER) {
            return Self::read_main(main, true);
        }
        let mut file = cfb::CompoundFile::open(Cursor::new(bytes)).map_err(|_| Error::NotInPage)?;
        let names: Vec<String> = file
            .walk()
            .filter(|e| e.is_stream())
            .map(|e| e.name().to_string())
            .collect();
        let mut part = |name: &str| -> Result<Vec<u8>> {
            let mut out = Vec::new();
            file.open_stream(format!("/{name}"))
                .and_then(|s| s.take(MAX_PART).read_to_end(&mut out))
                .map_err(|e| Error::Damaged(format!("part {name}: {e}")))?;
            Ok(out)
        };
        let main = ["InPage100", "InPage300"]
            .into_iter()
            .find(|n| names.iter().any(|x| x == n))
            .ok_or(Error::NotInPage)?;
        let mut doc = Self::read_main(&part(main)?, false)?;
        for n in names.iter().filter(|n| n.starts_with("PPict")) {
            doc.pictures.insert(n.clone(), part(n)?);
        }
        Ok(doc)
    }

    fn read_main(d: &[u8], flat: bool) -> Result<Self> {
        if d.len() < 208 {
            return Err(Error::Damaged("the main part is too short".into()));
        }
        if d[3] & 0x80 != 0 {
            return Err(Error::Unsupported("files from the old Mac edition".into()));
        }
        let version = d[2];
        let old = version < 3;
        let head = le32(d, 0).unwrap_or(0);
        let mut unknown = 0;
        let mut parse = |b: &[u8]| {
            let (r, whole) = parse_records(b, old);
            unknown += usize::from(!whole);
            r
        };
        let mut r = Reader {
            b: d,
            at: if head & 0x0FFF_FFFF == 0x10005 {
                0xD4
            } else {
                0xD0
            },
        };

        let setup = Object::read(&mut r, old)?.records;
        r.take(2 + 200 + 8)?;
        let old_colours = if version < 2 { r.take(0x360)? } else { &[] };
        let settings = r.take(0xB2)?;
        let n_groups = le16(settings, 0x32).unwrap_or(0);
        let n_refs = le16(settings, 0x38).unwrap_or(0) as usize;
        let mut colours: Vec<Colour> = old_colours
            .chunks_exact(36)
            .take_while(|e| e[0] != 0)
            .map(|e| Colour {
                name: latin_z(&e[..32]),
                rgb: [e[32], e[33], e[34]],
                none: false,
            })
            .collect();
        if version > 1 {
            let mut n = r.u32()?;
            if n == 99_999_999 {
                n = r.u32()?;
            }
            for _ in 0..n {
                colours.push(if old {
                    let e = r.take(0x2E)?;
                    Colour {
                        name: latin_z(&e[6..38]),
                        rgb: [e[38], e[39], e[40]],
                        none: e[41] == 0xFF,
                    }
                } else {
                    let e = r.take(0x4E)?;
                    Colour {
                        name: utf16z(&e[6..70]),
                        rgb: [e[70], e[71], e[72]],
                        none: e[73] == 0xFF,
                    }
                });
            }
        }
        if let Some(c) = colours.first_mut() {
            c.none = true; // slot 0 is always "None"
        }
        r.take(2)?;
        let mut groups = Vec::new();
        for _ in 0..n_groups {
            let n = r.u16()?;
            r.take(4)?;
            groups.push(
                (0..n)
                    .map(|_| Object::read(&mut r, old))
                    .collect::<Result<Vec<_>>>()?,
            );
        }
        if r.u32()? != 0 {
            Object::read(&mut r, old)?;
        }
        r.take(4 * n_refs)?;
        if r.take(22)? != b"InPage Arabic Document" {
            return Err(Error::Unsupported(
                "files from another language edition of InPage".into(),
            ));
        }

        // Styles, fonts, text
        let tv = le32(r.take(0x48)?, 0).unwrap_or(0);
        let mut style = |r: &mut Reader| -> Result<Records> {
            let b = r.sized()?;
            let headed = b.len() >= 12 && le16(b, 0) <= Some(1) && le16(b, 6) == Some(1);
            Ok(parse(if headed { &b[12..] } else { b }))
        };
        let mut styles = Vec::new();
        for _ in 0..if tv >= 0x30002 { 100 } else { 32 } + if tv >= 0x30005 { 2 } else { 0 } {
            styles.push(style(&mut r)?);
        }
        let mut char_styles = Vec::new();
        if tv > 0x30002 {
            for _ in 0..100 {
                char_styles.push(style(&mut r)?);
            }
        }
        let entry = if tv == 0x10001 {
            33
        } else if old {
            54
        } else {
            86
        };
        let font_bytes = r.sized()?;
        if font_bytes.len() % entry != 0 {
            return Err(Error::Damaged("the font list has the wrong size".into()));
        }
        let fonts = font_bytes
            .chunks_exact(entry)
            .map(|e| {
                if old {
                    latin_z(&e[..32])
                } else {
                    utf16z(&e[..64])
                }
            })
            .collect();

        let mut text = Vec::new();
        if le32(d, r.at) == Some(0) {
            r.at += 4;
            r.at += r.at & 1;
            let mut sizes = Vec::new();
            loop {
                match r.u32()? {
                    u32::MAX => break,
                    n => sizes.push(n as usize),
                }
            }
            for n in sizes {
                text.extend_from_slice(r.take(n)?);
            }
        } else {
            loop {
                match r.u32()? {
                    u32::MAX => break,
                    0 if tv != 0x10000 => drop(r.take(1)?), // an empty chunk still holds one byte
                    n => text.extend_from_slice(r.take(n as usize)?),
                }
            }
        }
        let mut runs = Vec::new();
        loop {
            let (text_len, n) = (r.u32()?, r.u32()?);
            if n == u32::MAX {
                break;
            }
            let b = r.take(n as usize)?;
            let headed = b.len() >= 6 && le16(b, 0) == Some(1);
            runs.push(Run {
                text_len: text_len as usize,
                records: parse(if headed { &b[6..] } else { b }),
            });
        }
        let n_stories = r.u16()? as usize;
        let lists = Lists::read(&mut r)?;
        let entries: Vec<&[u8]> = (0..n_stories)
            .map(|_| r.take(0x24))
            .collect::<Result<_>>()?;
        let mut tables = Vec::new();
        for e in entries {
            r.take(4 * le16(e, 4).unwrap_or(0) as usize)?;
            tables.push((le32(e, 0).unwrap_or(0), Lists::read(&mut r)?));
        }

        let first = le16(settings, 48).unwrap_or(0) as usize;
        Ok(Self {
            version,
            unicode: !old && tv >= 0x30002,
            reversed_digits: flat || head == 0x0002_0000,
            setup,
            first_page: if (2..groups.len().max(3)).contains(&first) {
                first
            } else {
                2
            },
            groups,
            colours,
            styles,
            char_styles,
            fonts,
            text,
            runs,
            lists,
            tables,
            pictures: BTreeMap::new(),
            unknown_records: unknown,
        })
    }
}
