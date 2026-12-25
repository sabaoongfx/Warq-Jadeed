//! Prints what a document holds: `cargo run -p inp --example dump -- file.inp`
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let doc = inp::Document::read(&std::fs::read(
        std::env::args().nth(1).ok_or("which file?")?,
    )?)?;
    println!(
        "InPage version {}, {}×{} pt",
        doc.version, doc.width, doc.height
    );
    for p in &doc.pages {
        println!("page {}", p.number);
        for i in &p.items {
            match i {
                inp::Item::Text { piece, turn } => {
                    let s = &piece.spans[0].style;
                    println!(
                        "  text x {:.1}–{:.1} y {:.1} {:.1}pt {:?}/{:?} turn {:?} just {} {:?}",
                        piece.left,
                        piece.right,
                        piece.baseline,
                        s.size,
                        s.urdu_font,
                        s.latin_font,
                        turn,
                        piece.justified,
                        piece
                            .spans
                            .iter()
                            .map(|s| s.text.as_str())
                            .collect::<Vec<_>>()
                    );
                }
                other => println!("  {other:?}"),
            }
        }
    }
    Ok(())
}
