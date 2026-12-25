//! InPage's text codes as Unicode.

use crate::legacy_map::letter;

/// Stands for a stored character that has no text of its own. Never leaves this crate's output functions.
pub const GONE: char = '\0';

/// A single byte in Windows code page 1252.
pub fn latin(b: u8) -> char {
    const C1: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
        'ž', 'Ÿ',
    ];
    match b {
        0x80..=0x9F => C1[b as usize - 0x80],
        _ => b as char,
    }
}

pub struct Text {
    pub chars: Vec<char>,
    /// For each byte offset (and the end), the character it falls in.
    at: Vec<usize>,
    /// Codes with no known Unicode value, and how often each occurs.
    pub unknown: std::collections::BTreeMap<u8, usize>,
    /// How many letters are in a language whose table isn't known.
    pub other_language: usize,
}

impl Text {
    pub fn index(&self, byte: usize) -> usize {
        self.at[byte.min(self.at.len() - 1)]
    }

    pub fn utf16(b: &[u8]) -> Self {
        let units = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]));
        let (mut chars, mut at) = (Vec::new(), Vec::with_capacity(b.len() + 1));
        for c in char::decode_utf16(units) {
            let c = c.unwrap_or('\u{FFFD}');
            at.extend(std::iter::repeat_n(chars.len(), 2 * c.len_utf16()));
            chars.push(c);
        }
        at.resize(b.len() + 1, chars.len());
        Self {
            chars,
            at,
            unknown: Default::default(),
            other_language: 0,
        }
    }

    pub fn legacy(b: &[u8], reversed_digits: bool) -> Self {
        let (mut chars, mut at, mut unknown) = (
            Vec::new(),
            Vec::with_capacity(b.len() + 1),
            std::collections::BTreeMap::new(),
        );
        let (mut i, mut other_language) = (0, 0);
        while i < b.len() {
            let start = chars.len();
            let used = match (b[i], b.get(i + 1)) {
                (4, Some(&code)) => {
                    match letter(code) {
                        Some("") => chars.push(GONE),
                        Some(s) => chars.extend(s.chars()),
                        None => {
                            *unknown.entry(code).or_insert(0) += 1;
                            chars.push('\u{FFFD}');
                        }
                    }
                    2
                }
                // Sindhi and Pashto letters, whose tables aren't known: marked, never passed off as other letters.
                (5..=7, Some(&code)) if code >= 0x20 => {
                    if code < 0x80 {
                        chars.push(code as char);
                    } else {
                        other_language += 1;
                        chars.push('\u{FFFD}');
                    }
                    2
                }
                (c, _) => {
                    chars.push(latin(c));
                    1
                }
            };
            at.extend(std::iter::repeat_n(start, used));
            i += used;
        }
        at.push(chars.len());
        join_letters(&mut chars);
        if reversed_digits {
            reverse_digits(&mut chars);
        }
        Self {
            chars,
            at,
            unknown,
            other_language,
        }
    }
}

fn is_letter(c: char) -> bool {
    matches!(c, '\u{0620}'..='\u{064A}' | '\u{066E}'..='\u{06D3}' | '\u{06FA}'..='\u{06FC}')
}
fn is_mark(c: char) -> bool {
    matches!(c, '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0610}'..='\u{0615}')
}

/// Letters whose Unicode value depends on what follows. Lengths don't change, so positions stay valid.
fn join_letters(c: &mut [char]) {
    for i in 0..c.len().saturating_sub(1) {
        let next = c[i + 1];
        match (c[i], next) {
            ('ء', 'و') => (c[i], c[i + 1]) = ('ؤ', GONE),
            ('ء', n) if is_letter(n) => c[i] = 'ئ',
            // ے inside a word is written ی, also when a vowel sign stands between the letters
            ('ے', n)
                if is_letter(n) || is_mark(n) && c.get(i + 2).copied().is_some_and(is_letter) =>
            {
                c[i] = 'ی'
            }
            ('ا', '\u{0653}') => (c[i], c[i + 1]) = ('آ', GONE),
            ('ا', '\u{0654}') => (c[i], c[i + 1]) = ('أ', GONE),
            ('ا', '\u{0655}') => (c[i], c[i + 1]) = ('إ', GONE),
            ('و', '\u{0654}') => (c[i], c[i + 1]) = ('ؤ', GONE),
            ('ی', '\u{0654}') => (c[i], c[i + 1]) = ('ئ', GONE),
            _ => {}
        }
    }
}

fn reverse_digits(c: &mut [char]) {
    let digit = |c: &char| matches!(c, '۰'..='۹' | '٠'..='٩');
    for run in c.chunk_by_mut(|a, b| digit(a) && digit(b)) {
        run.reverse();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(b: &[u8]) -> String {
        Text::legacy(b, true)
            .chars
            .into_iter()
            .filter(|c| *c != GONE)
            .collect()
    }

    #[test]
    fn letters_and_latin() {
        assert_eq!(read(&[4, 0x81, 4, 0xA0, b' ', b'A']), "ان A");
    }

    #[test]
    fn unknown_languages_are_marked_not_guessed() {
        let t = Text::legacy(&[5, 0x81, 5, b' ', 7, 0x9C], true);
        assert_eq!(t.chars.iter().collect::<String>(), "\u{FFFD} \u{FFFD}");
        assert_eq!(t.other_language, 2);
    }

    #[test]
    fn positions_cover_every_byte() {
        let t = Text::legacy(&[4, 0x81, b'x', 4], true);
        assert_eq!(t.index(0), t.index(1));
        assert_eq!(t.index(99), t.chars.len());
    }
}
