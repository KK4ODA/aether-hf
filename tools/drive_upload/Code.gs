/**
 * Aether HF — the upload script: where stations' files land when they press *Send to the
 * Aether project*.
 *
 * It runs in your own Google account as a web app (README.md beside this file says how to set
 * it up). A station asks it for a place to put one zip (`begin`); it answers with a Google Drive
 * resumable upload session for one file in your folder, made with your account's authority; the
 * station sends the zip there in pieces; and tells it it is done (`finish`), which emails you a
 * link to the file.
 *
 * The script's address is built into the Aether program, so it is public. What keeps it in
 * bounds is here: a size limit per file and a limit per day on uploads and bytes, counted
 * whoever sends; an email to you for every file; and a new deployment (a new address) whenever
 * you want one. Codes — one per station, from makeCodes — are no longer needed; one that a
 * station still has from an earlier request link is accepted and counted as before.
 *
 * Protocol: the station POSTs JSON as text; the answer is JSON, {ok: true, …} or
 * {ok: false, error: "a sentence the panel shows"}.
 *
 * Reading back (`list`, `read`): the files stay private in your Drive, and a session analysing
 * them fetches them through this script with a read key — one long random secret, made by
 * makeReadKey and kept in the script's properties, never in the program. Without the key the
 * two requests refuse; with it they reach only the files in the uploads folder. The key goes
 * into the Claude environment as AETHER_UPLOAD_READ_KEY (tools/fetch_uploads.py reads it);
 * revokeReadKey turns reading back off.
 *
 * Emptying the trash (`purge`): the archive script on the owner's PC (Archive-AetherUploads.ps1)
 * moves reviewed uploads to Dropbox and deletes them from Drive, which only trashes them. Asked
 * with the purge key (makePurgeKey), `purge` lists the uploads in the trash (`dry`), or deletes
 * for good the ones it is given by id, once the owner has confirmed them on the PC. It touches
 * nothing outside the uploads folder and nothing that is not in the trash.
 */

/** Your callsign: the panel tells the sender the files went to you. */
const OWNER_CALL = 'KK4ODA';

/** The stations `makeCodes` makes a code for, and how many uploads each code allows. */
const STATIONS = ['WC4Y', 'W4TGA'];
const UPLOADS_PER_CODE = 3;

/** The largest file accepted, bytes: a day of recordings with their audio is well under it. */
const MAX_BYTES = 400 * 1024 * 1024;

/**
 * Uploads and bytes accepted a day (UTC), all stations together: the bound on a public address.
 * Debug mode sends every session a host program runs, about 6 MB a minute of audio, so a few
 * testers through a gateway send dozens a day. Keep DAILY_BYTES under the Drive's free space.
 */
const DAILY_UPLOADS = 80;
const DAILY_BYTES = 8 * 1024 * 1024 * 1024;

const PROPS = PropertiesService.getScriptProperties();

// ── run these from the editor ─────────────────────────────────────────

/** Once: makes the folder the files land in, and says what to do next. */
function setup() {
  let id = PROPS.getProperty('FOLDER_ID');
  if (!id) {
    id = DriveApp.createFolder('Aether HF uploads').getId();
    PROPS.setProperty('FOLDER_ID', id);
  }
  Logger.log('Files will land in https://drive.google.com/drive/folders/' + id);
  Logger.log('Emails go to ' + Session.getEffectiveUser().getEmail());
  Logger.log('Next: Deploy > New deployment > Web app, Execute as: Me, Who has access: Anyone.');
}

/** A new read key for tools/fetch_uploads.py (the old one stops working). Copy it from the log. */
function makeReadKey() {
  const key = Utilities.getUuid().replace(/-/g, '') + Utilities.getUuid().replace(/-/g, '');
  PROPS.setProperty('READ_KEY', key);
  Logger.log('Read key (put it in the environment as AETHER_UPLOAD_READ_KEY): ' + key);
}

/** Stop all reading back until makeReadKey is run again. */
function revokeReadKey() {
  PROPS.deleteProperty('READ_KEY');
  Logger.log('Reading back is off.');
}

/** A new purge key for Archive-AetherUploads.ps1 (the old one stops working). Copy it from the log. */
function makePurgeKey() {
  const key = Utilities.getUuid().replace(/-/g, '') + Utilities.getUuid().replace(/-/g, '');
  PROPS.setProperty('PURGE_KEY', key);
  Logger.log('Purge key (put it in purge-key.txt beside Archive-AetherUploads.ps1): ' + key);
}

/** A code for each station in STATIONS, each good for UPLOADS_PER_CODE uploads. */
function makeCodes() {
  STATIONS.forEach((station) => Logger.log(station + ': ' + newCode(station, UPLOADS_PER_CODE)));
}

/** Today's uploads and bytes against the daily limits. */
function today() {
  const used = dayUse();
  Logger.log(dayKey() + ': ' + used.uploads + ' of ' + DAILY_UPLOADS + ' uploads, ' +
      Math.round(used.bytes / 1048576) + ' of ' + Math.round(DAILY_BYTES / 1048576) + ' MB');
}

/** Every code, who it is for and how many uploads it has left. */
function listCodes() {
  const all = PROPS.getProperties();
  Object.keys(all).filter((k) => k.startsWith('code:')).forEach((k) => {
    const c = JSON.parse(all[k]);
    Logger.log(k.slice(5) + '  ' + c.station + '  ' + c.left + ' left  (made ' + c.created + ')');
  });
}

/** Revoke a code: put it between the quotes and run this. */
function revokeCode() {
  const code = '';
  PROPS.deleteProperty('code:' + code);
  Logger.log('Revoked ' + code);
}

function newCode(station, uploads) {
  const call = String(station || '').toUpperCase().replace(/[^A-Z0-9]/g, '');
  const code = call + '-' + Utilities.getUuid().replace(/-/g, '').slice(0, 10);
  PROPS.setProperty('code:' + code, JSON.stringify({
    station: call,
    left: uploads || 1,
    created: new Date().toISOString(),
  }));
  return code;
}

// ── the web app ───────────────────────────────────────────────────────

/** A browser opening the address sees that the script is there. */
function doGet() {
  return json({ok: true, service: 'aether-hf upload', owner: OWNER_CALL});
}

function doPost(e) {
  let asked;
  try {
    asked = JSON.parse(e.postData.contents);
  } catch (_) {
    return json({ok: false, error: 'That is not a request this upload script reads.'});
  }
  try {
    if (asked.action === 'begin') return json(begin(asked));
    if (asked.action === 'finish') return json(finish(asked));
    if (asked.action === 'list') return json(readable(asked) || list(asked));
    if (asked.action === 'read') return json(readable(asked) || read(asked));
    if (asked.action === 'purge') return json(keyed(asked, 'PURGE_KEY', 'Emptying the trash needs the purge key.') || purge(asked));
    return json({ok: false, error: 'The upload script does not know that request.'});
  } catch (err) {
    return json({ok: false, error: 'The upload script failed: ' + err.message});
  }
}

/** A place for one file: a Drive resumable upload session in the folder. */
function begin(asked) {
  const code = String(asked.code || '');
  // a code is no longer needed; one still held from an earlier request link must be good
  const known = code ? codeOf(code) : null;
  if (code && !known) return {ok: false, error: 'This upload code is not known: send without it (update Aether HF), or ask ' + OWNER_CALL + ' for a new request link.'};
  if (known && known.left <= 0) return {ok: false, error: 'This upload code has been used up: send without it (update Aether HF).'};
  const size = Number(asked.size);
  if (!(size > 0 && size <= MAX_BYTES)) {
    return {ok: false, error: 'The file is ' + size + ' bytes; ' + OWNER_CALL + ' takes up to ' +
        Math.round(MAX_BYTES / 1048576) + ' MB.'};
  }
  const folderId = PROPS.getProperty('FOLDER_ID');
  if (!folderId) return {ok: false, error: 'The upload script is not set up yet (run setup).'};
  DriveApp.getFolderById(folderId); // fails plainly if the folder is gone
  // the day's limits, counted when an upload begins, whoever sends it
  const lock = LockService.getScriptLock();
  lock.waitLock(20000);
  try {
    const used = dayUse();
    if (used.uploads >= DAILY_UPLOADS || used.bytes + size > DAILY_BYTES) {
      return {ok: false, error: OWNER_CALL + '\'s upload folder has taken all it takes today: ' +
          'try again tomorrow, or use Email instead.'};
    }
    used.uploads += 1;
    used.bytes += size;
    PROPS.setProperty('day:' + dayKey(), JSON.stringify(used));
  } finally {
    lock.releaseLock();
  }
  const sender = known ? known.station : safe(asked.callsign);
  const name = stamp() + ' ' + sender + ' ' + safe(asked.name);
  const response = UrlFetchApp.fetch(
      'https://www.googleapis.com/upload/drive/v3/files?uploadType=resumable&fields=id', {
        method: 'post',
        contentType: 'application/json; charset=UTF-8',
        headers: {
          'Authorization': 'Bearer ' + ScriptApp.getOAuthToken(),
          'X-Upload-Content-Type': 'application/zip',
          'X-Upload-Content-Length': String(size),
        },
        payload: JSON.stringify({
          name: name,
          parents: [folderId],
          description: 'From ' + safe(asked.callsign) + (code ? ' (code ' + code + ')' : '') +
              ', Aether HF ' + safe(asked.version),
        }),
        muteHttpExceptions: true,
      });
  const headers = response.getHeaders();
  const session = headers.Location || headers.location;
  if (response.getResponseCode() !== 200 || !session) {
    return {ok: false, error: 'Google Drive would not open an upload (' + response.getResponseCode() + ').'};
  }
  return {ok: true, upload_url: session, to: OWNER_CALL};
}

/** The file is there: count the upload against its code if it had one, and email the owner. */
function finish(asked) {
  const code = String(asked.code || '');
  const lock = LockService.getScriptLock();
  lock.waitLock(20000);
  try {
    const known = code ? codeOf(code) : null;
    if (code && !known) return {ok: false, error: 'This upload code is not known.'};
    const file = DriveApp.getFileById(String(asked.file_id || ''));
    const folderId = PROPS.getProperty('FOLDER_ID');
    let inFolder = false;
    const parents = file.getParents();
    while (parents.hasNext()) inFolder = inFolder || parents.next().getId() === folderId;
    if (!inFolder) return {ok: false, error: 'That file is not one of this script\'s uploads.'};
    if (known) {
      known.left -= 1;
      PROPS.setProperty('code:' + code, JSON.stringify(known));
    }
    const size = file.getSize();
    const note = String(asked.note || '').slice(0, 2000);
    // the file is in the folder whatever the mail does: Apps Script sends 100 emails a day
    // from a personal account, and a refusal here must not make the station send it again
    try {
      MailApp.sendEmail(
        Session.getEffectiveUser().getEmail(),
        'Aether HF files from ' + safe(asked.callsign) + ' (' + Math.round(size / 1024) + ' kB)',
        safe(asked.callsign) + ' sent ' + file.getName() + ', ' + size + ' bytes' +
            (size === Number(asked.size) ? '' : ' (they said ' + asked.size + ')') + '.\n\n' +
            (note ? 'Their note:\n' + note + '\n\n' : '') +
            file.getUrl() + '\n\n' +
            (known ? 'Code ' + code + ' (' + known.station + ') has ' + known.left + ' upload(s) left.\n' : '') +
            'Today: ' + dayUse().uploads + ' of ' + DAILY_UPLOADS + ' uploads.');
    } catch (mailError) {
      console.warn('no email for ' + file.getName() + ': ' + mailError);
    }
    return {ok: true, link: file.getUrl()};
  } finally {
    lock.releaseLock();
  }
}

// ── reading back, with the read key ───────────────────────────────────

/** The largest piece one `read` returns: base64 of 8 MB is well inside a web app's answer. */
const READ_PIECE = 8 * 1024 * 1024;

/** null when the request carries the read key; the refusal otherwise. */
function readable(asked) {
  return keyed(asked, 'READ_KEY', 'Reading back needs the read key.');
}

/** null when the request carries the key kept under `prop`; the refusal otherwise. */
function keyed(asked, prop, why) {
  const key = PROPS.getProperty(prop);
  const given = String(asked.key || '');
  const refused = {ok: false, error: why};
  if (!key || given.length !== key.length) return refused;
  let differ = 0;
  for (let i = 0; i < key.length; i++) differ |= key.charCodeAt(i) ^ given.charCodeAt(i);
  return differ === 0 ? null : refused;
}

/** The uploads of the last `days` (7), newest first: id, name, size, created, description. */
function list(asked) {
  const days = Math.min(Math.max(Number(asked.days) || 7, 1), 365);
  const since = new Date(Date.now() - days * 86400000);
  const files = DriveApp.getFolderById(PROPS.getProperty('FOLDER_ID')).getFiles();
  const out = [];
  while (files.hasNext()) {
    const f = files.next();
    if (f.getDateCreated() < since) continue;
    out.push({id: f.getId(), name: f.getName(), size: f.getSize(),
      created: f.getDateCreated().toISOString(), description: f.getDescription() || ''});
  }
  out.sort((a, b) => (a.created < b.created ? 1 : -1));
  return {ok: true, files: out};
}

/** Bytes [offset, offset + length) of one upload, base64; only files in the uploads folder. */
function read(asked) {
  const file = DriveApp.getFileById(String(asked.id || ''));
  const folderId = PROPS.getProperty('FOLDER_ID');
  let inFolder = false;
  const parents = file.getParents();
  while (parents.hasNext()) inFolder = inFolder || parents.next().getId() === folderId;
  if (!inFolder) return {ok: false, error: 'That file is not one of this script\'s uploads.'};
  const size = file.getSize();
  const offset = Math.max(Number(asked.offset) || 0, 0);
  const length = Math.min(Math.max(Number(asked.length) || READ_PIECE, 1), READ_PIECE);
  if (offset >= size) return {ok: true, size: size, offset: offset, data: ''};
  const last = Math.min(offset + length, size) - 1;
  const response = UrlFetchApp.fetch(
      'https://www.googleapis.com/drive/v3/files/' + file.getId() + '?alt=media', {
        headers: {
          'Authorization': 'Bearer ' + ScriptApp.getOAuthToken(),
          'Range': 'bytes=' + offset + '-' + last,
        },
        muteHttpExceptions: true,
      });
  const code = response.getResponseCode();
  if (code !== 206 && code !== 200) return {ok: false, error: 'Drive would not read it (' + code + ').'};
  let bytes = response.getContent();
  if (code === 200) bytes = bytes.slice(offset, last + 1); // a server that ignored the range
  return {ok: true, size: size, offset: offset, data: Utilities.base64Encode(bytes)};
}

/**
 * The uploads in the trash. With `dry` it lists them (id, name, size); otherwise it deletes for
 * good those of `ids` that are still uploads in the trash, and lists what it deleted.
 */
function purge(asked) {
  const folderId = PROPS.getProperty('FOLDER_ID');
  // Drive's own API: DriveApp.searchFiles found none of the trashed uploads (2026-12-16).
  const auth = {'Authorization': 'Bearer ' + ScriptApp.getOAuthToken()};
  const inTrash = {};
  let page = '';
  do {
    const url = 'https://www.googleapis.com/drive/v3/files?pageSize=1000' +
        '&fields=nextPageToken,files(id,name,size,trashed)' +
        '&q=' + encodeURIComponent("'" + folderId + "' in parents and trashed = true") +
        (page ? '&pageToken=' + encodeURIComponent(page) : '');
    const response = UrlFetchApp.fetch(url, {headers: auth, muteHttpExceptions: true});
    if (response.getResponseCode() !== 200) {
      return {ok: false, error: 'Drive would not list the trash: ' + response.getContentText().slice(0, 200)};
    }
    const listed = JSON.parse(response.getContentText());
    (listed.files || []).forEach((f) => {
      if (f.trashed) inTrash[f.id] = {id: f.id, name: f.name, size: Number(f.size || 0)};
    });
    page = listed.nextPageToken || '';
  } while (page);
  if (asked.dry) return {ok: true, files: Object.keys(inTrash).map((id) => inTrash[id])};
  const done = [];
  const failed = [];
  (Array.isArray(asked.ids) ? asked.ids : []).forEach((id) => {
    const f = inTrash[String(id)];
    if (!f) return;
    const response = UrlFetchApp.fetch('https://www.googleapis.com/drive/v3/files/' + f.id, {
      method: 'delete',
      headers: auth,
      muteHttpExceptions: true,
    });
    (response.getResponseCode() === 204 ? done : failed).push(f);
  });
  return {ok: true, files: done, failed: failed};
}

// ── helpers ───────────────────────────────────────────────────────────

function codeOf(code) {
  if (!/^[A-Za-z0-9_-]{4,64}$/.test(code)) return null;
  const raw = PROPS.getProperty('code:' + code);
  return raw ? JSON.parse(raw) : null;
}

function dayKey() {
  return Utilities.formatDate(new Date(), 'UTC', 'yyyyMMdd');
}

function dayUse() {
  const raw = PROPS.getProperty('day:' + dayKey());
  return raw ? JSON.parse(raw) : {uploads: 0, bytes: 0};
}

function safe(text) {
  return String(text || '?').replace(/[^A-Za-z0-9._\/-]/g, '_').slice(0, 120);
}

function stamp() {
  return Utilities.formatDate(new Date(), 'UTC', "yyyyMMdd-HHmmss'Z'");
}

function json(value) {
  return ContentService.createTextOutput(JSON.stringify(value))
      .setMimeType(ContentService.MimeType.JSON);
}
