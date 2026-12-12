// Aether FM Bench's page: the settings, the runs, the files and the updates, through the
// app's own commands. A plain script, no build step, like Aether HF's panel.
"use strict";

const invoke = window.__TAURI__.core.invoke;
const $ = (id) => document.getElementById(id);

let settings = null;
let wasRunning = false;
let lastUploadState = "";

function fillSelect(select, names, chosen, emptyLabel) {
  select.textContent = "";
  const none = document.createElement("option");
  none.value = "";
  none.textContent = emptyLabel;
  select.append(none);
  const list = names.slice();
  if (chosen && !list.some((n) => n.name === chosen)) {
    list.push({ name: chosen, missing: true });
  }
  for (const n of list) {
    const o = document.createElement("option");
    o.value = n.name;
    o.textContent = n.label || n.name;
    if (n.missing) o.textContent += " (not found)";
    if (n.rate_ok === false) o.textContent += " (not at 48 kHz)";
    o.title = o.textContent;
    select.append(o);
  }
  select.value = chosen || "";
}

async function loadDevices() {
  const d = await invoke("devices");
  fillSelect($("output"), d.outputs, settings.output, "System default");
  fillSelect($("input"), d.inputs, settings.input, "System default");
  const ports = d.ports.map((p) => ({
    name: p.name,
    label: p.description ? `${p.name}: ${p.description}` : p.name,
  }));
  fillSelect($("com-port"), ports, settings.com_port, "Choose a port");
  const note = $("device-note");
  note.hidden = !d.error;
  note.textContent = d.error ? `The sound cards could not be listed: ${d.error}` : "";
  note.classList.toggle("bad", Boolean(d.error));
  showKeying();
}

function showKeying() {
  $("com-port").hidden = $("keying").value === "vox";
}

function collect() {
  const num = (id, fallback) => {
    const v = parseFloat($(id).value);
    return Number.isFinite(v) ? v : fallback;
  };
  return {
    ...settings,
    callsign: $("callsign").value.trim().toUpperCase(),
    station: $("station").value,
    radio: $("radio").value,
    port_note: $("port-note").value,
    notes: $("notes").value,
    output: $("output").value || null,
    input: $("input").value || null,
    keying: $("keying").value,
    com_port: $("com-port").value,
    profile: $("profile").value,
    level_db: num("level-db", 0),
    id_wpm: num("id-wpm", 20),
    id_tone_hz: num("id-tone", 1200),
    id_dbfs: num("id-dbfs", -20),
    listen_minutes: num("listen-minutes", 5),
    level_start_dbfs: num("level-start", -25),
    level_error_db: num("level-error", 0),
    level_step_ms: parseInt($("level-step").value, 10) || 250,
    level_ladders: Math.round(num("level-ladders", 2)),
    level_probes: Math.round(num("level-probes", 10)),
    reply_dbfs: num("reply-dbfs", -20),
  };
}

let saveTimer = null;
function scheduleSave() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(save, 300);
}

async function save() {
  clearTimeout(saveTimer);
  settings = collect();
  try {
    await invoke("save_settings", { settings });
  } catch (e) {
    say(String(e), true);
  }
}

function say(text, bad) {
  const m = $("run-message");
  m.textContent = text;
  m.classList.toggle("bad", Boolean(bad));
}

async function start(kind) {
  await save();
  try {
    await invoke("start", { kind });
    say("");
  } catch (e) {
    say(String(e), true);
  }
}

function fmtBytes(n) {
  if (n >= 1048576) return `${(n / 1048576).toFixed(1)} MB`;
  if (n >= 1024) return `${(n / 1024).toFixed(0)} kB`;
  return `${n} B`;
}

async function loadFiles() {
  const list = await invoke("list_files");
  const body = $("files");
  body.textContent = "";
  for (const f of list) {
    const tr = document.createElement("tr");
    const name = document.createElement("td");
    name.textContent = f.name;
    name.title = f.name;
    const size = document.createElement("td");
    size.textContent = fmtBytes(f.bytes);
    size.title = `${f.bytes} bytes`;
    const sent = document.createElement("td");
    sent.textContent = f.sent ? "Sent" : "";
    sent.className = f.sent ? "sent" : "";
    sent.title = f.sent ? "Sent to the project" : "Not sent yet";
    tr.append(name, size, sent);
    body.append(tr);
  }
}

function showRun(run) {
  $("lamp-tx").classList.toggle("on-tx", run.keyed);
  $("lamp-run").classList.toggle("on-run", run.running);
  for (const id of ["btn-send", "btn-listen", "btn-key", "btn-tone", "btn-upload", "btn-level", "btn-answer"]) {
    $(id).disabled = run.running;
  }
  $("btn-stop").disabled = !run.running;
  if (run.running) {
    $("run-kind").textContent = run.kind[0].toUpperCase() + run.kind.slice(1);
    $("run-phase").textContent = run.phase;
    $("run-phase").title = run.phase;
    const pct = run.total_s > 0 ? Math.min(100, (100 * run.elapsed_s) / run.total_s) : 0;
    $("run-bar").style.width = `${pct}%`;
    $("run-time").textContent =
      run.total_s > 0
        ? `${run.elapsed_s.toFixed(0)} of ${run.total_s.toFixed(0)} s`
        : `${run.elapsed_s.toFixed(0)} s`;
    $("run-detail").textContent = run.detail;
    $("run-detail").title = run.detail;
    $("in-rms").textContent = run.input_rms_dbfs.toFixed(1);
    $("in-peak").textContent = run.input_peak_dbfs.toFixed(1);
  } else {
    $("run-kind").textContent = "";
    $("run-phase").textContent = "";
    $("run-time").textContent = "";
    $("run-detail").textContent = "";
    $("run-bar").style.width = "0";
    if (wasRunning) {
      say(run.message, run.failed);
      loadFiles();
    }
  }
  wasRunning = run.running;
}

function showUpload(u) {
  const line = $("upload-line");
  let text = "";
  if (u.state === "starting" || u.state === "sending" || u.state === "finishing") {
    const pct = u.total > 0 ? ((100 * u.sent) / u.total).toFixed(0) : "0";
    text = `Sending ${u.name}: ${pct} % of ${fmtBytes(u.total)}`;
  } else if (u.state === "done") {
    text = `${u.name} reached the project.`;
  } else if (u.state === "failed") {
    text = `The upload failed: ${u.error || "no reason given"}.`;
  }
  line.textContent = text;
  line.classList.toggle("bad", u.state === "failed");
  if (u.state !== lastUploadState && (u.state === "done" || u.state === "failed")) {
    loadFiles();
  }
  lastUploadState = u.state;
}

function showUpdate(v) {
  const banner = $("update-banner");
  const text = $("update-text");
  const button = $("btn-update");
  banner.hidden = !["available", "downloading", "installing", "failed"].includes(v.state);
  button.hidden = v.state !== "available";
  if (v.state === "available") {
    text.textContent = `Version ${v.version} is available (this is ${v.current}).`;
    text.title = v.notes || "";
  } else if (v.state === "downloading") {
    const total = v.total ? ` of ${fmtBytes(v.total)}` : "";
    text.textContent = `Downloading ${v.version}: ${fmtBytes(v.downloaded)}${total}`;
  } else if (v.state === "installing") {
    text.textContent = `Installing ${v.version}; the bench starts again by itself.`;
  } else if (v.state === "failed") {
    text.textContent = v.error || "The update failed.";
  }
}

async function poll() {
  try {
    const s = await invoke("status");
    showRun(s.run);
    showUpload(s.upload);
    showUpdate(s.update);
    const log = $("log");
    const atEnd = log.scrollTop + log.clientHeight >= log.scrollHeight - 4;
    log.textContent = s.log.join("\n");
    if (atEnd) log.scrollTop = log.scrollHeight;
  } catch (e) {
    say(String(e), true);
  }
}

async function init() {
  const s = await invoke("startup");
  settings = s.settings;
  $("version").textContent = s.version;
  $("folder-line").textContent = `Files are in ${s.folder}`;
  $("callsign").value = settings.callsign;
  $("station").value = settings.station;
  $("radio").value = settings.radio;
  $("port-note").value = settings.port_note;
  $("notes").value = settings.notes;
  $("keying").value = settings.keying;
  $("profile").value = settings.profile;
  $("level-db").value = settings.level_db;
  $("id-wpm").value = settings.id_wpm;
  $("id-tone").value = settings.id_tone_hz;
  $("id-dbfs").value = settings.id_dbfs;
  $("listen-minutes").value = settings.listen_minutes;
  $("level-start").value = settings.level_start_dbfs;
  $("level-error").value = settings.level_error_db;
  $("level-step").value = String(settings.level_step_ms);
  $("level-ladders").value = settings.level_ladders;
  $("level-probes").value = settings.level_probes;
  $("reply-dbfs").value = settings.reply_dbfs;
  for (const o of $("profile").options) {
    o.disabled = !s.sequences.includes(o.value);
    if (o.disabled) o.textContent += " (not in this installation)";
  }
  for (const el of document.querySelectorAll("input, select")) {
    if (el.id === "upload-note") continue;
    el.addEventListener("change", scheduleSave);
    el.addEventListener("input", scheduleSave);
  }
  $("keying").addEventListener("change", showKeying);
  $("btn-refresh").addEventListener("click", loadDevices);
  $("btn-key").addEventListener("click", () => start("key"));
  $("btn-tone").addEventListener("click", () => start("tone"));
  $("btn-send").addEventListener("click", () => start("send"));
  $("btn-listen").addEventListener("click", () => start("listen"));
  $("btn-level").addEventListener("click", () => start("level"));
  $("btn-answer").addEventListener("click", () => start("answer"));
  $("btn-stop").addEventListener("click", () => invoke("stop"));
  $("btn-folder").addEventListener("click", () =>
    invoke("open_folder").catch((e) => say(String(e), true)),
  );
  $("btn-upload").addEventListener("click", async () => {
    try {
      await invoke("send_to_project", { note: $("upload-note").value });
      $("upload-note").value = "";
    } catch (e) {
      $("upload-line").textContent = String(e);
      $("upload-line").classList.add("bad");
    }
  });
  $("btn-update").addEventListener("click", () =>
    invoke("install_update").catch((e) => say(String(e), true)),
  );
  await loadDevices();
  await loadFiles();
  setInterval(poll, 250);
  poll();
}

init().catch((e) => say(String(e), true));
