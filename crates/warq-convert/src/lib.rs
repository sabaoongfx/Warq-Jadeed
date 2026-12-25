//! InPage documents to PDF, Word, HTML and plain text.

mod flow;
mod fonts;
mod pdf;
mod pictures;

pub use fonts::Fonts;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "cli", derive(clap::ValueEnum))]
pub enum Format {
    /// Pages as InPage laid them out
    Pdf,
    /// Editable text for Word and LibreOffice
    Docx,
    /// A web page
    Html,
    /// Plain Unicode text
    Txt,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Docx => "docx",
            Self::Html => "html",
            Self::Txt => "txt",
        }
    }
}

/// Converts a document held in memory. Gives one result per format, and notes on what may differ.
pub fn convert(
    bytes: &[u8],
    title: &str,
    formats: &[Format],
    fonts: &Fonts,
) -> Result<(Vec<Vec<u8>>, Vec<String>), String> {
    let mut doc = inp::Document::read(bytes).map_err(|e| e.to_string())?;
    let mut notes = std::mem::take(&mut doc.warnings);
    let mut out = Vec::new();
    for f in formats {
        out.push(match f {
            Format::Txt => flow::txt(&doc).into_bytes(),
            Format::Html => flow::html(&doc, title, fonts).into_bytes(),
            Format::Docx => flow::docx(&doc, fonts)?,
            Format::Pdf => {
                let mut w = pdf::Writer::new(fonts);
                let data = w.write(&doc)?;
                notes.append(&mut w.warnings);
                data
            }
        });
    }
    Ok((out, notes))
}

/// Where the results for a document go: beside it, or in `folder`.
pub fn targets(source: &Path, formats: &[Format], folder: Option<&Path>) -> Vec<PathBuf> {
    let stem = source.file_stem().unwrap_or_default().to_string_lossy();
    let folder = folder.or(source.parent()).unwrap_or(Path::new("."));
    formats
        .iter()
        .map(|f| folder.join(format!("{stem}.{}", f.extension())))
        .collect()
}

/// The InPage documents among some files and folders. A file named directly is kept whatever it's called.
pub fn find(path: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    if !path.is_dir() {
        std::fs::metadata(path)?;
        out.push(path.into());
        return Ok(());
    }
    let mut entries: Vec<_> = std::fs::read_dir(path)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.path());
    for e in entries {
        let (path, kind) = (e.path(), e.file_type()?);
        let inp = path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("inp"));
        if kind.is_dir() {
            find(&path, out)?;
        } else if kind.is_file() && inp {
            out.push(path);
        }
    }
    Ok(())
}

#[derive(Debug)]
pub enum Failure {
    /// These results are already there, and nothing was written.
    Exists(Vec<PathBuf>),
    Other(String),
}

/// Converts a file on disk. Nothing is written unless every format worked.
pub fn convert_file(
    source: &Path,
    formats: &[Format],
    folder: Option<&Path>,
    fonts: &Fonts,
    replace: bool,
) -> Result<(Vec<PathBuf>, Vec<String>), Failure> {
    let targets = targets(source, formats, folder);
    let there: Vec<_> = targets.iter().filter(|t| t.exists()).cloned().collect();
    if !replace && !there.is_empty() {
        return Err(Failure::Exists(there));
    }
    let bytes = std::fs::read(source).map_err(|e| Failure::Other(e.to_string()))?;
    let title = source.file_stem().unwrap_or_default().to_string_lossy();
    let (results, notes) = convert(&bytes, &title, formats, fonts).map_err(Failure::Other)?;
    for (to, data) in targets.iter().zip(results) {
        std::fs::write(to, data).map_err(|e| Failure::Other(format!("{}: {e}", to.display())))?;
    }
    Ok((targets, notes))
}
