//! The formats that hold flowing text: plain text, HTML and Word.

use crate::fonts::{Fonts, by_script, is_nastaliq, part_noon_ghunna};
use crate::pictures;
use inp::{Align, CharStyle, Document, Item, Paragraph};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{Cursor, Write as _};

pub fn txt(doc: &Document) -> String {
    let mut out = String::new();
    for s in &doc.stories {
        for p in &s.paragraphs {
            out += &p.text();
            out.push('\n');
        }
        out.push('\n');
    }
    out
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in part_noon_ghunna(s).chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            // Not allowed in XML, and meaningless in text
            c if (c < ' ' && !matches!(c, '\t' | '\n')) || matches!(c, '\u{FFFE}' | '\u{FFFF}') => {
            }
            c => out.push(c),
        }
    }
    out
}

fn hex(c: [u8; 3]) -> String {
    format!("{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

enum Block<'a> {
    Paragraph(&'a Paragraph),
    /// PNG bytes, width and height in points.
    Picture(Vec<u8>, f64, f64),
    /// Rows, cells, paragraphs.
    Table(Vec<Vec<&'a [Paragraph]>>),
    StoryEnd,
}

fn rows(p: &[Paragraph]) -> Vec<Vec<&[Paragraph]>> {
    let row = |p: &Paragraph| p.cell.map(|c| c.row);
    let cell = |p: &Paragraph| p.cell.map(|c| c.cell);
    p.chunk_by(|a, b| row(a) == row(b))
        .map(|r| r.chunk_by(|a, b| cell(a) == cell(b)).collect())
        .collect()
}

/// The document as one run of blocks: each page's pictures, then the stories that start on it.
fn blocks(doc: &Document) -> Vec<Block<'_>> {
    let mut by_page: BTreeMap<usize, Vec<Block>> = BTreeMap::new();
    for (i, p) in doc.pages.iter().enumerate() {
        for item in &p.items {
            let Item::Box {
                picture: Some(pic), ..
            } = item
            else {
                continue;
            };
            if let Some((png, ..)) = doc.pictures.get(&pic.name).and_then(|d| pictures::png(d)) {
                by_page
                    .entry(i)
                    .or_default()
                    .push(Block::Picture(png, pic.place.w, pic.place.h));
            }
        }
    }
    for s in &doc.stories {
        let to = by_page.entry(s.page.unwrap_or(usize::MAX)).or_default();
        let mut i = 0;
        while let Some(p) = s.paragraphs.get(i) {
            let table = p.cell.map(|c| c.table);
            let same = |p: &&Paragraph| p.cell.map(|c| c.table) == table;
            let n = if table.is_some() {
                s.paragraphs[i..].iter().take_while(same).count()
            } else {
                1
            };
            to.push(if table.is_some() {
                Block::Table(rows(&s.paragraphs[i..i + n]))
            } else {
                Block::Paragraph(p)
            });
            i += n;
        }
        to.push(Block::StoryEnd);
    }
    by_page.into_values().flatten().collect()
}

pub fn html(doc: &Document, title: &str, fonts: &Fonts) -> String {
    let mut out = format!(
        "<!DOCTYPE html>\n<html lang=\"ur\" dir=\"{}\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{}</title>\n<style>\n\
         body {{ max-width: 46rem; margin: 2rem auto; padding: 0 1rem; line-height: 1.7; }}\n\
         p {{ margin: 0; min-height: 1em; white-space: pre-wrap; }}\n\
         .n {{ line-height: 2.3; }}\ntable {{ width: 100%; border-collapse: collapse; }}\nimg {{ max-width: 100%; height: auto; }}\nhr {{ border: 0; margin: 1.5rem 0; }}\n\
         </style>\n</head>\n<body>\n",
        if doc.rtl { "rtl" } else { "ltr" },
        escape(title)
    );
    for b in blocks(doc) {
        match b {
            Block::StoryEnd => out += "<hr>\n",
            Block::Picture(png, w, _) => {
                let _ = writeln!(
                    out,
                    "<img alt=\"\" style=\"width:{w:.1}pt\" src=\"data:image/png;base64,{}\">",
                    base64(&png)
                );
            }
            Block::Table(rows) => {
                out += "<table>\n";
                for r in rows {
                    out += "<tr>";
                    for c in r {
                        let look = c[0].cell;
                        let border = if look.is_some_and(|c| c.border) {
                            "border:1px solid;"
                        } else {
                            ""
                        };
                        let fill = look
                            .and_then(|c| c.fill)
                            .map_or(String::new(), |f| format!("background:#{}", hex(f)));
                        let _ = write!(out, "<td style=\"{border}{fill}\">");
                        c.iter().for_each(|p| html_paragraph(&mut out, p, fonts));
                        out += "</td>";
                    }
                    out += "</tr>\n";
                }
                out += "</table>\n";
            }
            Block::Paragraph(p) => html_paragraph(&mut out, p, fonts),
        }
    }
    out + "</body>\n</html>\n"
}

fn html_paragraph(out: &mut String, p: &Paragraph, fonts: &Fonts) {
    let s = &p.style;
    let nastaliq = p
        .spans
        .iter()
        .any(|x| by_script(x).iter().any(|y| y.0) && is_nastaliq(&x.style.urdu_font));
    let align = match s.align {
        Align::Left => "left",
        Align::Right => "right",
        Align::Centre => "center",
        Align::Justify | Align::JustifyAll => "justify",
    };
    let mut css = format!("text-align:{align}");
    for (name, v) in [
        ("margin-inline-start", s.start_indent),
        ("margin-inline-end", s.end_indent),
        ("text-indent", s.first_indent),
        ("margin-top", s.space_before),
        ("margin-bottom", s.space_after),
    ] {
        if v != 0.0 {
            let _ = write!(css, ";{name}:{v:.1}pt");
        }
    }
    let class = if nastaliq { " class=\"n\"" } else { "" };
    let _ = write!(
        out,
        "<p dir=\"{}\"{class} style=\"{css}\">",
        if s.rtl { "rtl" } else { "ltr" }
    );
    for span in &p.spans {
        let _ = write!(
            out,
            "<span style=\"{}\">{}</span>",
            css_of(&span.style, fonts),
            escape(&span.text)
        );
    }
    *out += "</p>\n";
}

/// A font name safe inside a quoted CSS string in an attribute.
fn css_name(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .collect()
}

fn css_of(s: &CharStyle, fonts: &Fonts) -> String {
    let mut css = format!(
        "font-family:'{}','{}',serif;font-size:{:.1}pt;color:#{}",
        css_name(&s.latin_font),
        css_name(fonts.urdu(&s.urdu_font)),
        s.size,
        hex(s.colour)
    );
    for (on, rule) in [
        (s.bold, ";font-weight:bold"),
        (s.italic, ";font-style:italic"),
        (s.underline, ";text-decoration:underline"),
    ] {
        if on {
            css += rule;
        }
    }
    css
}

fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = u32::from(c[0]) << 16
            | u32::from(*c.get(1).unwrap_or(&0)) << 8
            | u32::from(*c.get(2).unwrap_or(&0));
        for k in 0..4 {
            out.push(if k <= c.len() {
                T[(n >> (18 - 6 * k) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    out
}

pub fn docx(doc: &Document, fonts: &Fonts) -> Result<Vec<u8>, String> {
    let twips = |pt: f64| (pt * 20.0).round() as i64;
    let mut body = String::new();
    let mut media = Vec::new();
    for b in blocks(doc) {
        match b {
            Block::StoryEnd => body += "<w:p/>",
            Block::Picture(png, w, h) => {
                media.push(png);
                let (n, w, h) = (media.len(), (w * 12700.0) as i64, (h * 12700.0) as i64);
                let _ = write!(
                    body,
                    "<w:p><w:r><w:drawing><wp:inline><wp:extent cx=\"{w}\" cy=\"{h}\"/><wp:docPr id=\"{n}\" name=\"Picture {n}\"/>\
                     <a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic>\
                     <pic:nvPicPr><pic:cNvPr id=\"{n}\" name=\"image{n}.png\"/><pic:cNvPicPr/></pic:nvPicPr>\
                     <pic:blipFill><a:blip r:embed=\"img{n}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
                     <pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm>\
                     <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic>\
                     </wp:inline></w:drawing></w:r></w:p>"
                );
            }
            Block::Table(rows) => {
                let columns = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
                let width = twips(doc.width - doc.margins[0] - doc.margins[2]) / columns as i64;
                body += "<w:tbl><w:tblPr>";
                if rows[0][0][0].style.rtl {
                    body += "<w:bidiVisual/>";
                }
                let _ = write!(
                    body,
                    "<w:tblW w:w=\"0\" w:type=\"auto\"/></w:tblPr><w:tblGrid>{}</w:tblGrid>",
                    format!("<w:gridCol w:w=\"{width}\"/>").repeat(columns)
                );
                for r in rows {
                    body += "<w:tr>";
                    let n = r.len();
                    for (i, c) in r.into_iter().enumerate() {
                        let span = if i + 1 == n { columns - i } else { 1 };
                        let _ = write!(
                            body,
                            "<w:tc><w:tcPr><w:tcW w:w=\"{}\" w:type=\"dxa\"/><w:gridSpan w:val=\"{span}\"/>",
                            width * span as i64
                        );
                        if c[0].cell.is_some_and(|c| c.border) {
                            body += "<w:tcBorders>";
                            for side in ["top", "left", "bottom", "right"] {
                                let _ = write!(
                                    body,
                                    "<w:{side} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/>"
                                );
                            }
                            body += "</w:tcBorders>";
                        }
                        if let Some(f) = c[0].cell.and_then(|c| c.fill) {
                            let _ = write!(
                                body,
                                "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{}\"/>",
                                hex(f)
                            );
                        }
                        body += "</w:tcPr>";
                        c.iter().for_each(|p| docx_paragraph(&mut body, p, fonts));
                        body += "</w:tc>";
                    }
                    body += "</w:tr>";
                }
                body += "</w:tbl>";
            }
            Block::Paragraph(p) => docx_paragraph(&mut body, p, fonts),
        }
    }
    let [l, t, r, b] = doc.margins.map(twips);
    let bidi = if doc.rtl { "<w:bidi/>" } else { "" };
    let document = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document \
         xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
         xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" \
         xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
         xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><w:body>{body}<w:sectPr>\
         <w:pgSz w:w=\"{}\" w:h=\"{}\"/><w:pgMar w:top=\"{t}\" w:right=\"{r}\" w:bottom=\"{b}\" w:left=\"{l}\" \
         w:header=\"0\" w:footer=\"0\" w:gutter=\"0\"/>{bidi}</w:sectPr></w:body></w:document>",
        twips(doc.width),
        twips(doc.height)
    );
    const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const PKG: &str = "http://schemas.openxmlformats.org/package/2006";
    const XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
    let images: String = (1..=media.len())
        .map(|n| {
            format!(
                "<Relationship Id=\"img{n}\" Type=\"{REL}/image\" Target=\"media/image{n}.png\"/>"
            )
        })
        .collect();
    let mut files: Vec<(String, Vec<u8>)> = vec![
        (
            "[Content_Types].xml".into(),
            format!(
                "{XML}<Types xmlns=\"{PKG}/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
                 <Default Extension=\"png\" ContentType=\"image/png\"/><Override PartName=\"/word/document.xml\" \
                 ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/></Types>"
            )
            .into_bytes(),
        ),
        (
            "_rels/.rels".into(),
            format!("{XML}<Relationships xmlns=\"{PKG}/relationships\"><Relationship Id=\"doc\" Type=\"{REL}/officeDocument\" Target=\"word/document.xml\"/></Relationships>").into_bytes(),
        ),
        ("word/document.xml".into(), document.into_bytes()),
        ("word/_rels/document.xml.rels".into(), format!("{XML}<Relationships xmlns=\"{PKG}/relationships\">{images}</Relationships>").into_bytes()),
    ];
    files.extend(
        media
            .into_iter()
            .enumerate()
            .map(|(i, m)| (format!("word/media/image{}.png", i + 1), m)),
    );
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in files {
        z.start_file(name, zip::write::SimpleFileOptions::default())
            .map_err(|e| e.to_string())?;
        z.write_all(&data).map_err(|e| e.to_string())?;
    }
    Ok(z.finish().map_err(|e| e.to_string())?.into_inner())
}

fn docx_paragraph(body: &mut String, p: &Paragraph, fonts: &Fonts) {
    let twips = |pt: f64| (pt * 20.0).round() as i64;
    let s = &p.style;
    // In a right-to-left paragraph Word's "left" means the starting (right) edge.
    let align = match (s.align, s.rtl) {
        (Align::Centre, _) => "center",
        (Align::Justify, _) => "both",
        (Align::JustifyAll, _) => "distribute",
        (Align::Left, false) | (Align::Right, true) => "left",
        _ => "right",
    };
    *body += "<w:p><w:pPr>";
    if s.rtl {
        *body += "<w:bidi/>";
    }
    let first = if s.first_indent < 0.0 {
        "hanging"
    } else {
        "firstLine"
    };
    let _ = write!(
        body,
        "<w:spacing w:before=\"{}\" w:after=\"{}\"/><w:ind w:left=\"{}\" w:right=\"{}\" w:{first}=\"{}\"/><w:jc w:val=\"{align}\"/></w:pPr>",
        twips(s.space_before.max(0.0)),
        twips(s.space_after.max(0.0)),
        twips(s.start_indent),
        twips(s.end_indent),
        twips(s.first_indent.abs())
    );
    for span in &p.spans {
        for (urdu, text) in by_script(span) {
            run(body, &span.style, urdu, &text, fonts);
        }
    }
    *body += "</w:p>";
}

fn run(out: &mut String, s: &CharStyle, urdu: bool, text: &str, fonts: &Fonts) {
    let font = escape(if urdu {
        fonts.urdu(&s.urdu_font)
    } else {
        &s.latin_font
    });
    let size = (s.size * 2.0).round() as i64;
    out.push_str("<w:r><w:rPr>");
    if !font.is_empty() {
        let _ = write!(
            out,
            "<w:rFonts w:ascii=\"{font}\" w:hAnsi=\"{font}\" w:cs=\"{font}\"/>"
        );
    }
    for (on, tag) in [(s.bold, "<w:b/><w:bCs/>"), (s.italic, "<w:i/><w:iCs/>")] {
        if on {
            out.push_str(tag);
        }
    }
    let _ = write!(
        out,
        "<w:color w:val=\"{}\"/><w:sz w:val=\"{size}\"/><w:szCs w:val=\"{size}\"/>",
        hex(s.colour)
    );
    if s.underline {
        out.push_str("<w:u w:val=\"single\"/>");
    }
    if urdu {
        out.push_str("<w:rtl/>");
    }
    out.push_str("</w:rPr>");
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            out.push_str("<w:br/>");
        }
        for (k, part) in line.split('\t').enumerate() {
            if k > 0 {
                out.push_str("<w:tab/>");
            }
            if !part.is_empty() {
                let _ = write!(out, "<w:t xml:space=\"preserve\">{}</w:t>", escape(part));
            }
        }
    }
    out.push_str("</w:r>");
}
