// Everything the page needs from the computer. The web version will have its own copy of this file.
const { invoke } = window.__TAURI__.core;
const backend = {
  opened: () => invoke('opened'),
  lookIn: paths => invoke('look_in', { paths }),
  pickFiles: () => invoke('pick_files'),
  pickFolder: () => invoke('pick_folder'),
  convert: options => invoke('convert', options),
  open: (path, inFolder) => invoke('open', { path, inFolder }),
  onDrop(over, dropped) {
    const { listen } = window.__TAURI__.event;
    listen('tauri://drag-enter', () => over(true));
    listen('tauri://drag-leave', () => over(false));
    listen('tauri://drag-drop', e => { over(false); dropped(e.payload.paths); });
  },
};
