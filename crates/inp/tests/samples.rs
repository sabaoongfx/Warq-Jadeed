//! Tests on real documents. InPage files can't be shipped here, so set WARQ_SAMPLES to a folder of your own.
use std::panic::catch_unwind;

fn samples() -> Vec<(String, Vec<u8>)> {
    let Ok(dir) = std::env::var("WARQ_SAMPLES") else {
        eprintln!("WARQ_SAMPLES is not set: skipped");
        return Vec::new();
    };
    let files = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
    files
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("inp")))
        .map(|p| (p.display().to_string(), std::fs::read(&p).unwrap()))
        .collect()
}

#[test]
fn no_text_is_lost_from_the_pages() {
    for (name, b) in samples() {
        let d = inp::Document::read(&b).unwrap();
        let squeeze = |s: &str| s.chars().filter(|c| !c.is_whitespace()).count();
        let flowing: usize = d
            .stories
            .iter()
            .flat_map(|s| &s.paragraphs)
            .map(|p| squeeze(&p.text()))
            .sum();
        let placed: usize = d
            .pages
            .iter()
            .flat_map(|p| &p.items)
            .map(|i| match i {
                inp::Item::Text { piece, .. } => piece.spans.iter().map(|s| squeeze(&s.text)).sum(),
                _ => 0,
            })
            .sum();
        eprintln!("{name}: flowing {flowing}, placed {placed}");
        // Running heads repeat, so more may be placed than flows; less means lost text, which must be reported.
        assert!(
            flowing > 0 && (placed >= flowing || !d.warnings.is_empty()),
            "{name}"
        );
    }
}

#[test]
fn damaged_files_never_crash() {
    let mut seed = 1u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as usize
    };
    let all = samples();
    let begun = std::time::Instant::now();
    let mut n = 0;
    while !all.is_empty() && begun.elapsed().as_secs() < 25 {
        for (name, b) in &all {
            let mut b = b.clone();
            for _ in 0..1 + next() % 12 {
                let i = next() % b.len();
                b[i] = next() as u8;
            }
            if next() % 4 == 0 {
                let k = next() % b.len();
                b.truncate(k);
            }
            assert!(
                catch_unwind(|| {
                    let _ = inp::Document::read(&b);
                })
                .is_ok(),
                "{name}, try {n}"
            );
            n += 1;
        }
    }
    eprintln!("{n} damaged files read");
}
