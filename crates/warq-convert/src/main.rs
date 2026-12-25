use clap::Parser;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::ExitCode;
use warq_convert::{Failure, Fonts, Format, convert_file, find, targets};

/// Convert InPage documents (.inp) to PDF, Word, HTML and plain text.
#[derive(Parser)]
#[command(version)]
struct Args {
    /// InPage files, or folders to search for them
    #[arg(required = true)]
    input: Vec<PathBuf>,
    /// Formats to write, separated by commas
    #[arg(short, long, value_enum, value_delimiter = ',', default_value = "pdf")]
    to: Vec<Format>,
    /// Folder for the results (default: next to each document)
    #[arg(short, long)]
    out: Option<PathBuf>,
    /// Font for Nastaliq text: Gulzar or any installed font (default: Noto Nastaliq Urdu)
    #[arg(long)]
    nastaliq: Option<String>,
    /// Font for Naskh and headline text (default: Noto Naskh Arabic)
    #[arg(long)]
    naskh: Option<String>,
    /// Replace results that already exist
    #[arg(long)]
    force: bool,
}

fn main() -> ExitCode {
    let args = Args::parse();
    let mut files = Vec::new();
    let mut failed = false;
    for p in &args.input {
        if let Err(e) = find(p, &mut files) {
            eprintln!("{}: {e}", p.display());
            failed = true;
        }
    }
    if let Some(Err(e)) = args.out.as_ref().map(std::fs::create_dir_all) {
        eprintln!("can't make the output folder: {e}");
        return ExitCode::FAILURE;
    }
    let fonts = Fonts {
        nastaliq: args.nastaliq,
        naskh: args.naskh,
    };
    let mut written = BTreeSet::new();
    for f in &files {
        if let Some(t) = targets(f, &args.to, args.out.as_deref())
            .iter()
            .find(|t| written.contains(*t))
        {
            eprintln!(
                "{}: {} was just written for another document with the same name",
                f.display(),
                t.display()
            );
            failed = true;
            continue;
        }
        match convert_file(f, &args.to, args.out.as_deref(), &fonts, args.force) {
            Ok((made, notes)) => {
                made.iter().for_each(|m| println!("{}", m.display()));
                notes
                    .iter()
                    .for_each(|n| eprintln!("{}: note: {n}", f.display()));
                written.extend(made);
            }
            Err(Failure::Exists(there)) => {
                there.iter().for_each(|t| {
                    eprintln!("{} already exists (use --force to replace it)", t.display())
                });
                failed = true;
            }
            Err(Failure::Other(e)) => {
                eprintln!("{}: {e}", f.display());
                failed = true;
            }
        }
    }
    if files.is_empty() {
        eprintln!("no InPage documents found");
        failed = true;
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
