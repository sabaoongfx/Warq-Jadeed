//! Which installed fonts stand in for InPage's own, which can't be used outside it.

use inp::Span;

/// Fonts that travel with the converter, so results are the same on every computer.
pub(crate) const BUILT_IN: &[&[u8]] = &[
    include_bytes!("../../../ui/fonts/gulzar/Gulzar-Regular.ttf"),
    include_bytes!("../../../ui/fonts/noto/NotoNastaliqUrdu-Regular.ttf"),
    include_bytes!("../../../ui/fonts/noto/NotoNastaliqUrdu-Bold.ttf"),
    include_bytes!("../../../ui/fonts/noto/NotoNaskhArabic-Regular.ttf"),
    include_bytes!("../../../ui/fonts/noto/NotoNaskhArabic-Bold.ttf"),
    include_bytes!("../../../ui/fonts/liberation/LiberationSans-Regular.ttf"),
    include_bytes!("../../../ui/fonts/liberation/LiberationSans-Bold.ttf"),
];

#[derive(Debug, Clone, Default)]
pub struct Fonts {
    /// The user's choice for Nastaliq text.
    pub nastaliq: Option<String>,
    /// The user's choice for Naskh and display text.
    pub naskh: Option<String>,
}

pub fn is_nastaliq(name: &str) -> bool {
    let n = name.to_lowercase();
    n.is_empty() || n.contains("noori") || n.contains("nasta") || n.contains("inpage")
}

impl Fonts {
    /// Free fonts with the same letter widths, where there are any.
    pub fn latin(name: &str) -> &str {
        match name.to_lowercase().as_str() {
            "arial" | "helvetica" => "Liberation Sans",
            "times new roman" | "times" => "Liberation Serif",
            "courier new" | "courier" => "Liberation Mono",
            _ => name,
        }
    }

    pub fn urdu(&self, name: &str) -> &str {
        if is_nastaliq(name) {
            self.nastaliq.as_deref().unwrap_or("Noto Nastaliq Urdu")
        } else {
            self.naskh.as_deref().unwrap_or("Noto Naskh Arabic")
        }
    }
}

/// InPage never joins ں to the next letter; Unicode does unless told not to.
pub fn part_noon_ghunna(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        out.push(c);
        if c == 'ں'
            && chars
                .peek()
                .is_some_and(|n| is_arabic(*n) && n.is_alphabetic())
        {
            out.push('\u{200C}');
        }
    }
    out
}

pub fn is_arabic(c: char) -> bool {
    matches!(c, '\u{0600}'..='\u{06FF}' | '\u{0750}'..='\u{077F}' | '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')
}

/// A span's text cut into Urdu (true) and other parts. Spaces and marks stay with the text before them.
pub fn by_script(s: &Span) -> Vec<(bool, String)> {
    let mut out: Vec<(bool, String)> = Vec::new();
    for c in s.text.chars() {
        let kind = if is_arabic(c) {
            Some(true)
        } else if c.is_alphanumeric() {
            Some(false)
        } else {
            None
        };
        match (out.last_mut(), kind) {
            (Some(last), None) => last.1.push(c),
            (Some(last), Some(k)) if last.0 == k => last.1.push(c),
            (Some(last), Some(k)) if !last.1.contains(|c: char| c.is_alphanumeric()) => {
                last.0 = k;
                last.1.push(c);
            }
            (_, k) => out.push((k.unwrap_or(false), c.into())),
        }
    }
    out
}
