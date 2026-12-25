{
  const $ = id => document.getElementById(id);
  const names = { pdf: 'PDF', docx: 'Word', html: 'Web page', txt: 'Text' };
  let docs = [], folder = null, busy = false;

  const el = (tag, cls, text) => {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text) e.textContent = text;
    return e;
  };
  const button = (text, act) => {
    const b = el('button', '', text);
    b.type = 'button';
    b.onclick = act;
    return b;
  };
  const formats = () => [...document.querySelectorAll('[name=format]:checked')].map(i => i.value);
  const say = text => { $('status').textContent = text; };
  const count = n => n === 1 ? '1 document' : `${n} documents`;

  function row(d) {
    const li = el('li'), side = el('div', 'side'), r = d.result;
    li.append(el('span', 'name', d.name), side, el('span', 'folder', d.folder));
    if (d.working) side.append(el('span', '', 'Converting…'));
    else if (!r) {
      const b = button('Remove', () => { docs = docs.filter(x => x !== d); draw(); });
      b.setAttribute('aria-label', `Remove ${d.name}`);
      b.disabled = busy;
      side.append(b);
    } else if (r.state === 'done') {
      for (const f of r.files) side.append(button(`Open ${names[f.split('.').pop()]}`, () => backend.open(f, false).catch(say)));
      side.append(button('Show in folder', () => backend.open(r.files[0], true).catch(say)));
      for (const n of r.notes) li.append(el('span', 'note', n));
    } else if (r.state === 'exists') {
      li.append(el('span', 'note', `Already there: ${r.files.map(f => f.split(/[\\/]/).pop()).join(', ')}`));
      const b = button('Replace', () => run([d], true));
      b.disabled = busy;
      side.append(b);
    } else li.append(el('span', 'note bad', `Couldn't convert: ${r.why}`));
    return li;
  }

  function draw() {
    $('empty').hidden = docs.length > 0;
    $('files').hidden = $('clear').hidden = !docs.length;
    $('files').replaceChildren(...docs.map(row));
    const waiting = docs.filter(d => !d.result).length;
    $('clear').disabled = busy;
    $('convert').disabled = busy || !waiting || !formats().length;
    $('convert').textContent = waiting ? `Convert ${count(waiting)}` : 'Convert';
  }

  function add(found) {
    if (!found.length) return say('No InPage documents there.');
    const have = new Set(docs.map(d => d.path));
    docs.push(...found.filter(d => !have.has(d.path)));
    say('');
    draw();
  }

  async function run(list, replace) {
    if (busy) return;
    busy = true;
    const options = { formats: formats(), folder, nastaliq: document.querySelector('[name=font]:checked').value, replace };
    const made = new Map();
    for (const [i, d] of list.entries()) {
      d.working = true;
      say(`Converting ${i + 1} of ${list.length}`);
      draw();
      // Two documents with one name must not overwrite each other in a chosen folder.
      const key = folder && d.name.toLowerCase();
      if (key && made.has(key)) d.result = { state: 'failed', why: `${made.get(key)} has the same name and went to the same folder` };
      else {
        try { d.result = await backend.convert({ path: d.path, ...options }); }
        catch (e) { d.result = { state: 'failed', why: String(e) }; }
        if (key && d.result.state === 'done') made.set(key, `${d.folder}/${d.name}`);
      }
      d.working = false;
    }
    busy = false;
    const of = s => list.filter(d => d.result.state === s).length;
    const parts = [];
    if (of('done')) parts.push(`${count(of('done'))} converted.`);
    if (of('exists')) parts.push(`${of('exists')} not replaced.`);
    if (of('failed')) parts.push(`${of('failed')} failed.`);
    say(parts.join(' '));
    draw();
  }

  // A changed choice means the finished ones can be converted again.
  const again = () => { if (!busy) { for (const d of docs) d.result = null; say(''); draw(); } };
  const setFolder = f => {
    folder = f;
    $('where').textContent = f ?? 'The same folder as each document';
    $('beside').hidden = !f;
    again();
  };
  $('options').onchange = again;
  $('options').onsubmit = e => { e.preventDefault(); run(docs.filter(d => !d.result), false); };
  $('add-files').onclick = async () => { const f = await backend.pickFiles(); if (f.length) add(f); };
  $('add-folder').onclick = async () => { const f = await backend.pickFolder(); if (f) add(await backend.lookIn([f])); };
  $('clear').onclick = () => { docs = []; say(''); draw(); };
  $('choose').onclick = async () => { const f = await backend.pickFolder(); if (f && !busy) setFolder(f); };
  $('beside').onclick = () => { if (!busy) setFolder(null); };
  backend.onDrop(on => document.body.classList.toggle('over', on), async paths => add(await backend.lookIn(paths)));
  backend.opened().then(f => { if (f.length) add(f); });
  draw();
}
