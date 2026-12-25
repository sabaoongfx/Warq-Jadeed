#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::Serialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use warq_convert::{Failure, Fonts, Format, convert_file, find};

/// Results made in this session: the only files the window may open.
#[derive(Default)]
struct Made(Mutex<BTreeSet<PathBuf>>);

#[derive(Serialize)]
struct Source {
    path: PathBuf,
    name: String,
    folder: String,
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
enum Outcome {
    Done {
        files: Vec<PathBuf>,
        notes: Vec<String>,
    },
    Exists {
        files: Vec<PathBuf>,
    },
    Failed {
        why: String,
    },
}

fn sources(paths: &[PathBuf]) -> Vec<Source> {
    let mut found = Vec::new();
    for p in paths {
        let _ = find(p, &mut found);
    }
    let text = |p: Option<&Path>| p.map(|p| p.display().to_string()).unwrap_or_default();
    found
        .into_iter()
        .map(|p| Source {
            name: text(p.file_name().map(Path::new)),
            folder: text(p.parent()),
            path: p,
        })
        .collect()
}

/// Documents given on the command line, or by opening them with this program.
#[tauri::command]
fn opened() -> Vec<Source> {
    sources(
        &std::env::args_os()
            .skip(1)
            .map(PathBuf::from)
            .collect::<Vec<_>>(),
    )
}

#[tauri::command]
async fn look_in(paths: Vec<PathBuf>) -> Vec<Source> {
    sources(&paths)
}

#[tauri::command]
async fn pick_files(app: AppHandle) -> Vec<Source> {
    let picked = app
        .dialog()
        .file()
        .add_filter("InPage documents", &["inp", "INP", "Inp"])
        .blocking_pick_files();
    sources(
        &picked
            .unwrap_or_default()
            .into_iter()
            .filter_map(|p| p.into_path().ok())
            .collect::<Vec<_>>(),
    )
}

#[tauri::command]
async fn pick_folder(app: AppHandle) -> Option<PathBuf> {
    app.dialog().file().blocking_pick_folder()?.into_path().ok()
}

#[tauri::command]
async fn convert(
    made: State<'_, Made>,
    path: PathBuf,
    formats: Vec<String>,
    folder: Option<PathBuf>,
    nastaliq: String,
    replace: bool,
) -> Result<Outcome, ()> {
    let all = [Format::Pdf, Format::Docx, Format::Html, Format::Txt];
    let formats: Vec<_> = all
        .into_iter()
        .filter(|f| formats.iter().any(|n| n == f.extension()))
        .collect();
    let fonts = Fonts {
        nastaliq: Some(nastaliq),
        naskh: None,
    };
    let work = move || convert_file(&path, &formats, folder.as_deref(), &fonts, replace);
    Ok(match tauri::async_runtime::spawn_blocking(work).await {
        Ok(Ok((files, notes))) => {
            made.0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .extend(files.iter().cloned());
            Outcome::Done { files, notes }
        }
        Ok(Err(Failure::Exists(files))) => Outcome::Exists { files },
        Ok(Err(Failure::Other(why))) => Outcome::Failed { why },
        Err(_) => Outcome::Failed {
            why: "the converter stopped unexpectedly on this document".into(),
        },
    })
}

#[tauri::command]
async fn open(
    app: AppHandle,
    made: State<'_, Made>,
    path: PathBuf,
    in_folder: bool,
) -> Result<(), String> {
    if !made
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains(&path)
    {
        return Err("that file wasn't made here".into());
    }
    let opener = app.opener();
    if in_folder {
        opener.reveal_item_in_dir(path)
    } else {
        opener.open_path(path.display().to_string(), None::<&str>)
    }
    .map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(Made::default())
        .invoke_handler(tauri::generate_handler![
            opened,
            look_in,
            pick_files,
            pick_folder,
            convert,
            open
        ])
        .run(tauri::generate_context!())
        .expect("the window couldn't be opened");
}
