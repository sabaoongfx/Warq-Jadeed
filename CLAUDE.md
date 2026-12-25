# Warq Jadeed

Open-source Urdu and Arabic desktop publishing, meant to replace InPage. So far
it is a converter for InPage documents (`.inp`); the editor comes later. The
order of work is in `PLAN.md`.

## Layout

| Path | What it is |
|---|---|
| `crates/inp` | Reads `.inp` files. `raw.rs` container and records, `text.rs` letter codes to Unicode, `model.rs` pages, stories and tables |
| `crates/warq-convert` | Library and command line. `pdf.rs` exact pages, `flow.rs` Word, HTML and text, `fonts.rs` stand-in and built-in fonts |
| `crates/warq-app` | Desktop window (Tauri 2) around the library |
| `ui` | The window's interface: plain HTML, CSS and JS, no build step. Also holds the fonts |
| `mockup` | Static picture of the future editor |

`ui/backend.js` is the only file that talks to the desktop. The web version will
replace that file and reuse the rest, so keep Tauri calls out of `app.js`.

## Commands

    cargo build --release               # command line only
    cargo build --release -p warq-app   # desktop app; the first build takes minutes
    WARQ_SAMPLES=folder cargo test      # without it, the document tests are skipped
    cargo run -p inp --example dump -- file.inp   # everything placed on each page
    cargo fmt --all

## Rules

- Never commit `.inp` files, or anything made from them. They belong to other
  people. Tests read them from `WARQ_SAMPLES`.
- Copy no InPage code, fonts, icons or artwork.
- The project is GPL-3.0-only. Record the source and licence of every font and
  every piece of borrowed work in `THIRD-PARTY-NOTICES.md`.
- Never lose text silently. What can't be read or placed becomes U+FFFD or a
  warning; never guess a letter.
- Files are untrusted: check every length and offset, and never panic.
- Never change the original document, and never replace a result unasked.

## Things that are easy to get wrong

- Positions come from the file. InPage stored every composed line, so the PDF
  uses those and never wraps text itself. InPage 3 lays older files out again,
  so its own PDF of an old file has different line and page breaks.
- Lengths are in 1/2000 pt. Column 0 is the rightmost in right-to-left text.
- In files before version 3 each letter is a language byte and a code: 04 Urdu
  and Arabic, 05 Sindhi, 07 Pashto. The Sindhi and Pashto tables are unknown.
- Digits are stored back to front in the older files seen so far.
- InPage cuts lines into segments at spacing changes. Join neighbours before
  shaping, or words lose their joined forms.
- InPage never joins ں to the next letter; Unicode does, so a zero-width
  non-joiner is added on output.
- Stand-in fonts are scaled so their widths match the stored ones.
- Page numbers are U+0002 in the text of master pages.

## Checking a change

Unit tests don't show layout mistakes. Convert real documents, render the PDF
with `pdftoppm`, and look at the pages. Compare with a PDF made by InPage when
there is one.

To test the window without opening it on the real screen, use `xvfb-run` with
`GDK_BACKEND=x11` and `WAYLAND_DISPLAY` unset.

## Not tested yet

- Real InPage 3 files
- Dragging files into the window, and its file and folder dialogs
