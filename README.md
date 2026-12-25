# Warq Jadeed · ورق جدید

*A new page for Urdu and Arabic publishing*

Warq Jadeed is a planned open-source desktop publishing program for Urdu and
Arabic: books, newspapers, magazines and posters, with Nastaliq as a
first-class script.

**Status: early.** The InPage converter works. The editor itself isn't started.
See [PLAN.md](PLAN.md).

## Converting InPage documents

With a window (needs WebKitGTK 4.1 on Linux):

    cargo build --release -p warq-app
    ./target/release/warq-app

Drop files or folders in, choose the formats, press Convert. From a terminal:

    cargo build --release
    ./target/release/warq-convert book.inp                      # makes book.pdf
    ./target/release/warq-convert old-files/ -t pdf,docx -o out # a whole folder

| Format | What you get |
|---|---|
| `pdf` | The pages as InPage laid them out: same lines, columns, tables, pictures |
| `docx` | Flowing, editable text with its formatting, tables and pictures |
| `html` | The same as a web page |
| `txt` | Unicode text |

The fonts it needs are built in. `--nastaliq Gulzar` gives letters closer to
InPage's; any installed font works too.

Known limits:

- InPage's fonts are replaced, so letter shapes differ from the original
- Sindhi and Pashto letters in older files can't be read yet; they show as �
- InPage 3 files are supported in the code but haven't been tried on a real one
- Hatched fills, dashed or double borders and metafile pictures aren't drawn as such
- Copying text out of the PDF often breaks words; use `txt` or `docx` for text

Tests on real documents: `WARQ_SAMPLES=folder cargo test`.

## Goals

- Good Nastaliq and Naskh typesetting by default
- Right-to-left page layout and an Urdu-first interface
- Built-in Urdu phonetic keyboard
- A way to bring in text from InPage
- Unicode text and open fonts throughout
- Linux first, then Windows

## Licence

[GNU General Public License, version 3](LICENSE). You may use, change and share
Warq Jadeed; if you distribute your own version, share its source under the same
licence.

The fonts, and the parts based on other projects, keep their own licences: see
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

## Independence

Warq Jadeed is an independent project. It is not affiliated with or endorsed by
InPage or its developer, and uses none of their code or fonts.
