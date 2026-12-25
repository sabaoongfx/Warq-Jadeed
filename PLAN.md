# Plan

## Decided

Written in Rust. Parley sets the text, krilla writes the PDF, and a Tauri window
shows the interface from `mockup/`.

Licensed under the GPL, version 3.

## Step 1: InPage converter (working)

- [x] Read `.inp` files: text, formatting, pages, columns, tables, pictures
- [x] Write PDF, Word, HTML and plain text
- [x] Desktop window (`crates/warq-app`, interface in `ui/`)
- [ ] Web version: the same `ui/` and converter as WebAssembly, no server
- [x] Compare a real document with InPage 3.0's own PDF
- [ ] Try real InPage 3 files
- [ ] Sindhi and Pashto letter tables
- [ ] Hatched fills, border styles, metafile pictures

## Step 2: first editor

- [ ] One page with a text frame where you can type Urdu
- [ ] Export it to PDF

Done when: a typed Urdu paragraph looks the same on screen and in the PDF.

## Step 3: usable for real work

- [ ] Several pages, linked frames, columns, pictures
- [ ] Open `.inp` files directly
- [ ] Urdu interface, phonetic keyboard, page templates

Done when: someone who knows InPage can make a four-page Urdu booklet and
export a print-ready PDF without help.

## Later

- Kashida and advanced Nastaliq justification
- Urdu spell checking
- Footnotes, tables of contents and indexes
- Windows builds; Flatpak and AUR packages

## Open questions

- Urdu first, or Urdu and Arabic equally from the start?
- Who will test? Ideally working Urdu typesetters
- Trademark check on the name, starting with IPO Pakistan

## Ground rules

- Do not copy InPage code, fonts, icons or artwork
- Record the source and licence of every font and library
