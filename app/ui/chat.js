// Aether Chat undocked (chat.html; ADR-0157, the proposal's step 2). The conversations live in
// the modem's journal: this window shows them and asks the modem over the control API, as the
// panel does, so closing or docking it never touches a session. The panel knows the window is
// open: the desktop shell tells it, and a browser's panel hears it on a BroadcastChannel.

const $ = (id) => document.getElementById(id);

const endpoint = () => {
  if (location.protocol === "http:" || location.protocol === "https:") {
    const scheme = location.protocol === "https:" ? "wss:" : "ws:";
    return `${scheme}//${location.host}/v1`;
  }
  return "ws://127.0.0.1:8515/v1";
};

const pending = new Map();
let socket = null;
let nextId = 1;
let reconnectDelay = 500;

function call(method, params = {}) {
  return new Promise((resolve, reject) => {
    if (!socket || socket.readyState !== WebSocket.OPEN) {
      reject(new Error("not connected to the modem"));
      return;
    }
    const id = String(nextId++);
    pending.set(id, { resolve, reject });
    socket.send(JSON.stringify({ id, method, params }));
    setTimeout(() => {
      if (pending.delete(id)) reject(new Error(`${method} timed out`));
    }, 10000);
  });
}

const connected = () => socket !== null && socket.readyState === WebSocket.OPEN;

// ── what the window holds ───────────────────────────────────────────
let conversations = [];
let heard = [];
let current = null; // the callsign of the conversation shown
let messages = []; // its messages, oldest first
let status = null;
let chatStatus = null;

const CALLSIGN = /^[A-Z0-9]{1,3}[0-9][A-Z0-9]{0,4}(\/[A-Z0-9]{1,4})?(-[0-9]{1,2}|-[TR])?$/;
// The conversation broadcasts are kept in, sent and received (ADR-0158).
const ALL = "ALL";
const isAll = (call) => call === ALL;

function normalise(text) {
  return String(text ?? "").trim().toUpperCase();
}

function timeOf(ms) {
  if (!ms) return "";
  const d = new Date(ms);
  const today = new Date();
  const hm = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  return d.toDateString() === today.toDateString()
    ? hm
    : `${d.toLocaleDateString([], { month: "short", day: "numeric" })} ${hm}`;
}

function formatMHz(hz) {
  return (hz / 1e6).toFixed(3);
}

// The words for what became of a message: the delivery state, never a symbol alone.
function stateWords(message) {
  const who = message.callsign;
  const how = message.via === "text" ? ", as a line of text" : message.via === "datagram" ? ", on the air outside a session" : "";
  switch (message.state) {
    case "queued":
      return [`Waiting for a session with ${who}`, "wait"];
    case "sending":
      return ["Going out", "wait"];
    case "delivered":
      return [`Delivered${how}: ${who}'s modem has it`, "wait"];
    case "received":
      return [`Received by ${who}'s chat`, "ok"];
    case "acknowledged":
      return [`Acknowledged by the operator at ${who}${message.reason ? `: ${message.reason}` : ""}`, "ok"];
    case "failed":
      return [`Not sent${message.reason ? `: ${message.reason}` : ""}`, "bad"];
    case "sent":
      return [
        message.kind === "checkin"
          ? "Checked in, in its slot"
          : message.kind === "rollcall"
            ? "Roll call on the air"
            : "On the air: a broadcast brings no receipt",
        "ok",
      ];
    case "unanswered":
      return [`No receipt from ${who} in time: it goes in the next session with ${who}`, "wait"];
    default:
      return [message.state ?? "", ""];
  }
}

const PRECEDENCE = ["R", "W", "P", "E"];

// An acknowledgement's codes, as chat.ack takes them and as they are shown.
const ACK_CODES = [
  ["received", "Received", "Say the message arrived"],
  ["understood", "Understood", "Say the message was read and understood"],
  ["will_do", "Will do", "Say the request will be carried out"],
  ["unable", "Unable", "Say the request cannot be carried out"],
];
const ACK_WORDS = { 1: "Received", 2: "Understood", 3: "Will do", 4: "Unable" };

// The status and task codes (chat-protocol.md §4.3), by number and by the API's names.
const STATUS_WORDS = {
  1: "Available",
  2: "Busy",
  3: "On assignment",
  4: "Away",
  5: "Needs assistance",
  6: "Closing",
};
const TASK_WORDS = { 1: "Assigned", 2: "Accepted", 3: "Done", 4: "Cancelled", 5: "Unable" };

// The message of this conversation an acknowledgement refers to: an incoming one refers to
// this station's message by its counter (an outgoing message's counter is its number); an
// outgoing one to the other station's counter.
function referredId(m) {
  if (m.refers == null) return null;
  if (m.dir === "in") return m.refers;
  const of = messages.find((x) => x.dir === "in" && x.counter === m.refers);
  return of ? of.id : null;
}

// ── the conversations and the stations heard ────────────────────────
function sessionWith() {
  if (!status || status.state === "idle") return null;
  // a program's session is not chat's (ADR-0157 §2.4)
  if (status.owner) return null;
  return status.remote ? normalise(status.remote) : null;
}

function matchesFind(...texts) {
  const find = normalise($("chat-find").value);
  if (!find) return true;
  return texts.some((t) => normalise(t).includes(find));
}

function renderConversations() {
  const list = $("conversations");
  list.replaceChildren();
  const up = sessionWith();
  const shown = conversations.filter((c) => matchesFind(c.callsign, c.last_text));
  // a conversation opened here and not yet written in is listed too
  if (current && !conversations.some((c) => c.callsign === current) && matchesFind(current)) {
    shown.unshift({ callsign: current, unread: 0, queued: 0, last_ms: null, last_text: null });
  }
  for (const c of shown) {
    const item = document.createElement("li");
    item.className = "chat-conv";
    item.role = "option";
    item.tabIndex = -1;
    item.dataset.call = c.callsign;
    item.setAttribute("aria-selected", String(c.callsign === current));
    const call = document.createElement("span");
    call.className = "call";
    call.textContent = isAll(c.callsign) ? "All stations" : c.callsign;
    if (isAll(c.callsign)) call.title = "Broadcasts and roll calls: sent on the air to every station, outside any session";
    if (c.tactical) {
      const tactical = document.createElement("span");
      tactical.className = "chat-tactical";
      tactical.textContent = c.tactical;
      tactical.title = `${c.callsign}'s tactical call, from its greeting`;
      call.append(" ", tactical);
    }
    const badges = document.createElement("span");
    badges.className = "chat-badges";
    if (c.unread > 0) {
      const b = document.createElement("span");
      b.className = "chat-badge";
      b.textContent = `${c.unread} new`;
      b.title = `${c.unread} message${c.unread === 1 ? "" : "s"} not yet read`;
      badges.append(b);
    }
    if (c.queued > 0) {
      const b = document.createElement("span");
      b.className = "chat-badge queued";
      b.textContent = `${c.queued} queued`;
      b.title = isAll(c.callsign)
        ? `${c.queued} broadcast${c.queued === 1 ? "" : "s"} waiting for a clear channel`
        : `${c.queued} message${c.queued === 1 ? "" : "s"} waiting for a session with ${c.callsign}`;
      badges.append(b);
    }
    const meta = document.createElement("span");
    meta.className = "chat-meta";
    meta.textContent =
      up === c.callsign
        ? "Connected"
        : c.last_ms
          ? `${timeOf(c.last_ms)} · ${c.last_text ?? ""}`
          : "Nothing written yet";
    meta.title = meta.textContent;
    item.append(call, badges, meta);
    item.addEventListener("click", () => open(c.callsign));
    list.append(item);
  }
  if (shown.length === 0) {
    const none = document.createElement("li");
    none.className = "sub chat-none";
    none.textContent = conversations.length ? "None matches." : "No conversations yet.";
    list.append(none);
  }
}

function renderHeard() {
  const list = $("chat-heard");
  list.replaceChildren();
  const shown = heard.filter((h) => matchesFind(h.callsign)).slice(0, 30);
  for (const h of shown) {
    const item = document.createElement("li");
    item.className = "chat-heard-row";
    const call = document.createElement("button");
    call.className = "link call";
    call.textContent = h.callsign;
    call.title = `Open a conversation with ${h.callsign}`;
    call.addEventListener("click", () => open(h.callsign));
    const about = document.createElement("span");
    about.className = "sub";
    const parts = [`${Math.round(h.snr_db)} dB`];
    if (h.bandwidth_hz) parts.push(`${h.bandwidth_hz}`);
    if (h.chat === true) parts.push("chat");
    about.textContent = parts.join(" · ");
    about.title = `Heard ${timeOf(h.last_heard_ms)} at ${h.snr_db.toFixed(1)} dB${
      h.bandwidth_hz ? `, running ${h.bandwidth_hz} Hz` : ""
    }${h.chat === true ? "; its beacon says it speaks Aether Chat" : h.chat === false ? "; its beacon says it does not speak Aether Chat" : ""}`;
    item.append(call, about);
    list.append(item);
  }
  if (shown.length === 0) {
    const none = document.createElement("li");
    none.className = "sub chat-none";
    none.textContent = "Nobody heard yet.";
    list.append(none);
  }
}

// ── one conversation ────────────────────────────────────────────────
async function open(callsign) {
  const call = normalise(callsign);
  if (!CALLSIGN.test(call) && !isAll(call)) {
    say(`${call || "That"} is not a callsign`);
    return;
  }
  current = call;
  messages = [];
  try {
    localStorage.setItem("aether.chat.current", call);
  } catch {
    // the window opens on no conversation next time
  }
  renderHead();
  renderMessages();
  renderConversations();
  $("chat-text").disabled = false;
  $("btn-chat-send").disabled = false;
  $("btn-chat-form").disabled = false;
  $("btn-chat-file").disabled = false;
  $("btn-chat-file").title = isAll(call)
    ? "Send a file to every station that hears you, about 10 kB at most: coded pieces in datagrams, repaired when a station asks for more"
    : "Offer this station a file: it goes in a session once the other station accepts it, and goes on after a dropped session from where it stopped";
  const to = isAll(call) ? "every station" : call;
  $("chat-text").placeholder = `Message to ${to}`;
  $("chat-text").setAttribute("aria-label", `Message to ${to}`);
  renderSendVia();
  await loadHistory();
  $("chat-text").focus();
}

async function loadHistory() {
  if (!current || !connected()) return;
  const asked = current;
  try {
    const answer = await call("chat.history", { callsign: asked });
    if (asked !== current) return;
    messages = answer.messages ?? [];
    renderMessages();
    markRead();
  } catch (error) {
    say(error.message);
  }
}

function markRead() {
  if (!current || document.visibilityState !== "visible") return;
  const entry = conversations.find((c) => c.callsign === current);
  if (!entry || entry.unread === 0) return;
  entry.unread = 0;
  renderConversations();
  call("chat.read", { callsign: current }).catch(() => {});
}

function renderHead() {
  $("chat-with").textContent = current === null ? "—" : isAll(current) ? "All stations" : current;
  const up = current !== null && sessionWith() === current;
  const busyElsewhere = status && status.state !== "idle" && !up;
  const link = $("chat-link");
  link.classList.toggle("on", up);
  link.textContent = up
    ? status.state === "connected"
      ? "Connected"
      : status.state === "connecting"
        ? "Calling"
        : "Closing"
    : "Not connected";
  const seen = heard.find((h) => h.callsign === current);
  const peer = conversations.find((c) => c.callsign === current);
  const about = [];
  if (peer?.tactical) about.push(peer.tactical);
  if (peer?.incident) about.push(peer.exercise ? `exercise ${peer.exercise}` : `incident ${peer.incident}`);
  if (seen) {
    about.push(`heard ${timeOf(seen.last_heard_ms)} at ${Math.round(seen.snr_db)} dB${seen.chat === true ? " · speaks chat" : ""}`);
  }
  if (isAll(current)) about.push("broadcasts and roll calls, outside any session");
  $("chat-heard-there").textContent = about.join(" · ");
  $("chat-link").hidden = isAll(current);
  $("btn-chat-rollcall").hidden = !isAll(current);
  $("btn-chat-rollcall").disabled = !connected();
  $("btn-chat-call").hidden = up || isAll(current);
  $("btn-chat-call").disabled = !current || !connected() || busyElsewhere;
  $("btn-chat-call").title = busyElsewhere
    ? "The station is busy with another call or session"
    : "Call this station; written messages go once the session is up";
  $("btn-chat-hangup").hidden = !up;
}

function renderMessages() {
  const pane = $("chat-msgs");
  const atBottom = pane.scrollTop + pane.clientHeight >= pane.scrollHeight - 8;
  pane.replaceChildren();
  if (!current) {
    const empty = document.createElement("p");
    empty.className = "sub chat-empty";
    empty.textContent = "Open a conversation on the left, or type a callsign above.";
    pane.append(empty);
    return;
  }
  if (messages.length === 0) {
    const empty = document.createElement("p");
    empty.className = "sub chat-empty";
    empty.textContent = `Nothing written with ${current} yet.`;
    pane.append(empty);
  }
  let day = "";
  for (const m of messages) {
    const thisDay = new Date(m.at_ms).toDateString();
    if (thisDay !== day) {
      day = thisDay;
      const mark = document.createElement("div");
      mark.className = "chat-day";
      mark.textContent =
        thisDay === new Date().toDateString()
          ? "Today"
          : new Date(m.at_ms).toLocaleDateString([], { weekday: "short", month: "short", day: "numeric" });
      pane.append(mark);
    }
    pane.append(messageElement(m));
  }
  if (atBottom || messages.length < 3) pane.scrollTop = pane.scrollHeight;
}

function messageElement(m) {
  const box = document.createElement("div");
  box.className = `chat-msg ${m.dir === "out" ? "out" : "in"}`;
  const precedence = PRECEDENCE[m.precedence ?? 0];
  if (precedence !== "R") box.dataset.precedence = precedence;
  box.dataset.id = String(m.id);
  const head = document.createElement("div");
  head.className = "chat-msg-head";
  const who = document.createElement("span");
  who.className = "call";
  who.textContent = m.dir === "out" ? "You" : (m.from ?? m.callsign);
  const when = document.createElement("span");
  when.textContent = timeOf(m.at_ms);
  when.title = new Date(m.at_ms).toLocaleString();
  const number = document.createElement("span");
  number.textContent = `#${m.id}`;
  number.title = `Message ${m.id} ${m.dir === "out" ? "to" : "from"} ${m.callsign} in this conversation`;
  head.append(who, when, number);
  if (precedence !== "R") {
    const p = document.createElement("span");
    p.className = `chat-prec ${precedence}`;
    p.textContent = precedence;
    p.title = { W: "Welfare", P: "Priority", E: "Emergency" }[precedence];
    head.append(p);
  }
  const text = document.createElement("div");
  text.className = "chat-msg-text";
  if (m.kind === "ack") {
    box.classList.add("ack");
    const id = referredId(m);
    const word = ACK_WORDS[m.code] ?? "Acknowledged";
    text.textContent = m.text ? `${word}: ${m.text}` : word;
    const of = document.createElement("span");
    of.textContent = id ? `acknowledges #${id}` : "an acknowledgement";
    of.title = id
      ? `A person's acknowledgement of message ${id} ${m.dir === "out" ? "from" : "to"} ${m.callsign}`
      : "A person's acknowledgement";
    head.append(of);
  } else if (m.kind === "form") {
    box.classList.add("form");
    text.textContent = m.text;
    const tag = document.createElement("span");
    tag.textContent = "form";
    tag.title = "A form: its template is RadioPost's, so only its values went on the air";
    head.append(tag);
  } else if (m.kind === "rollcall") {
    box.classList.add("rollcall");
    const tag = document.createElement("span");
    tag.textContent = "roll call";
    tag.title = "A roll call: each station named answers in its own slot, in the order named";
    head.append(tag);
    text.textContent = m.text || "";
  } else if (m.kind === "checkin") {
    box.classList.add("checkin");
    const tag = document.createElement("span");
    tag.textContent = "check-in";
    tag.title = "A check-in: the answer to a roll call, in its slot";
    head.append(tag);
    text.textContent = m.text ? `Checks in: ${m.text}` : "Checks in";
  } else if (m.kind === "status") {
    box.classList.add("status");
    const tag = document.createElement("span");
    tag.textContent = "status";
    tag.title = "A station's status, as its operator set it";
    head.append(tag);
    const word = STATUS_WORDS[m.code] ?? "Status";
    text.textContent = m.text ? `${word}: ${m.text}` : word;
  } else if (m.kind === "task") {
    box.classList.add("task");
    const tag = document.createElement("span");
    tag.textContent = m.refers ? `task #${referredId(m) ?? m.refers}` : "task";
    tag.title = m.refers
      ? "A change to a task: accepted, done, cancelled or unable"
      : "A task assigned to one station";
    head.append(tag);
    const word = TASK_WORDS[m.code] ?? "Task";
    text.textContent = m.text ? `${word}: ${m.text}` : word;
    if (!m.refers && m.dir === "in") box.append(head, text, taskRow(m));
  } else if (m.kind === "file" && m.file) {
    box.classList.add("file");
    const tag = document.createElement("span");
    tag.textContent = "file";
    tag.title = "A file: its name, size and type went first; its bytes go once the other station accepts it";
    head.append(tag);
    text.textContent = `${m.file.name} · ${sizeWords(m.file.size)}`;
    text.title = `${m.file.media}, SHA-256 ${m.file.sha256}`;
  } else {
    text.textContent = m.text;
  }
  if (m.via === "datagram" && m.kind !== "rollcall" && m.kind !== "checkin") {
    const tag = document.createElement("span");
    tag.textContent = "on the air";
    tag.title = "Sent as a datagram, outside any session: heard by every station on the channel";
    head.append(tag);
  }
  if (!box.contains(text)) box.append(head, text);
  if (m.roll) box.append(rollTable(m));
  if (m.kind === "form") {
    const print = document.createElement("button");
    print.className = "small ghost";
    print.textContent = "Print";
    print.title = "Print this form as its paper form, or as text when it has no paper layout";
    print.addEventListener("click", () => printForm(m));
    box.append(print);
  }
  if (m.kind === "file" && m.file) {
    box.append(...fileRow(m));
    return box;
  }
  if (m.dir === "out") {
    const [words, kind] = stateWords(m);
    const line = document.createElement("div");
    line.className = `chat-msg-state ${kind}`;
    line.textContent = words;
    if (m.state_ms) line.title = `Since ${new Date(m.state_ms).toLocaleString()}`;
    box.append(line);
    if (m.state === "queued") {
      const cancel = document.createElement("button");
      cancel.className = "small ghost";
      cancel.textContent = "Cancel";
      cancel.title = "Take this message back: it will not go";
      cancel.addEventListener("click", () => cancelMessage(m));
      box.append(cancel);
    }
  } else if (!["ack", "task", "status"].includes(m.kind) && m.via === "records") {
    if (m.answered) {
      const line = document.createElement("div");
      line.className = "chat-msg-state ok";
      line.textContent = `You answered: ${ACK_WORDS[m.answered] ?? "acknowledged"}`;
      box.append(line);
    } else if (m.ack) {
      const line = document.createElement("div");
      line.className = "chat-msg-state wait";
      line.textContent = "The sender asks for an acknowledgement";
      box.append(line);
    }
    box.append(ackRow(m));
  } else if (isAll(m.callsign) && m.from && ["text", "form", "file"].includes(m.kind)) {
    // a bulletin: its acknowledgement goes to its sender at once, in a datagram (ADR-0161)
    if (m.answered) {
      const line = document.createElement("div");
      line.className = "chat-msg-state ok";
      line.textContent = `You answered ${m.from}: ${ACK_WORDS[m.answered] ?? "acknowledged"}`;
      box.append(line);
    } else {
      box.append(ackRow(m));
    }
  }
  return box;
}

// The answers to a task this station was given: each goes to the station that assigned it.
function taskRow(m) {
  const row = document.createElement("div");
  row.className = "chat-ack-row";
  for (const [state, word] of [["accepted", "Accept"], ["done", "Done"], ["unable", "Unable"]]) {
    const button = document.createElement("button");
    button.className = "small";
    button.textContent = word;
    button.title = `Tell ${m.callsign} this task is ${state.replace("_", " ")}`;
    button.addEventListener("click", () => changeTask(m.callsign, m.id, "in", state));
    row.append(button);
  }
  return row;
}

async function changeTask(callsign, id, dir, state) {
  try {
    const answer = await call("chat.task", { to: callsign, id, dir, state, words: "" });
    if (answer.message) onChat(answer.message);
    await loadHistory();
    if (!$("net-view").hidden) await loadNet();
    say("");
  } catch (error) {
    say(error.message);
  }
}

// ── files (ADR-0159) ────────────────────────────────────────────────
function sizeWords(bytes) {
  if (bytes < 1024) return `${bytes} bytes`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(bytes < 10240 ? 1 : 0)} kB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

// Pictures the window shows: never SVG, which can carry script.
const SHOWN = ["image/png", "image/jpeg", "image/webp", "image/gif"];

function button(label, title, onClick, cls = "small ghost") {
  const b = document.createElement("button");
  b.className = cls;
  b.textContent = label;
  b.title = title;
  b.addEventListener("click", onClick);
  return b;
}

function fileLine(words, kind) {
  const line = document.createElement("div");
  line.className = `chat-msg-state ${kind}`;
  line.textContent = words;
  return line;
}

// What a file's message shows: its state, how much has crossed, and what the operator may do.
function fileRow(m) {
  const f = m.file;
  const part = `${sizeWords(f.done ?? 0)} of ${sizeWords(f.size)}`;
  const out = [];
  if (m.dir === "out" && isAll(m.callsign)) {
    const cast = (chatStatus?.casting ?? []).find((c) => c.id === m.id);
    if (cast) {
      const words = `Sending to every station: round ${cast.round}, ${cast.sent} pieces` + (cast.window ? ", listening for repairs" : "");
      out.push(fileLine(words, "wait"));
    } else if (m.state === "sent") {
      out.push(fileLine("On the air to every station; not confirmed", "ok"));
    } else {
      out.push(fileLine("Waiting to go to every station", "wait"));
    }
    return out;
  }
  if (m.dir === "out") {
    const words = {
      offered: m.state === "queued" ? "Offered when a session is up" : `Offered, waiting for ${m.callsign} to accept`,
      accepted: `Sending: ${part}`,
      complete: "Came whole",
      refused: "Refused",
      cancelled: "Cancelled",
      corrupt: "Did not come whole",
    }[f.state] ?? f.state;
    const kind = { complete: "ok", refused: "bad", cancelled: "bad", corrupt: "bad" }[f.state] ?? "wait";
    out.push(fileLine(words, kind));
    if (f.state === "offered" || f.state === "accepted") {
      out.push(button("Cancel", "Take the file back: what has not gone stays here", () => fileAct("chat.file.cancel", m)));
    }
    return out;
  }
  if (isAll(m.callsign) && f.state !== "complete" && f.state !== "corrupt") {
    const catching = (chatStatus?.catching ?? []).find((c) => c.id === m.id);
    const words = catching?.needed
      ? `Catching: ${catching.held} of ${catching.needed} pieces` + (catching.repairs ? `, asked ${catching.repairs} times` : "")
      : "Catching the pieces";
    out.push(fileLine(words, "wait"));
    return out;
  }
  const words = {
    offered: `${m.callsign} offers a file`,
    accepted: f.done ? `Receiving: ${part}` : "Accepted: it comes in the next session",
    complete: "Came whole: its SHA-256 matches",
    refused: "Refused",
    cancelled: `${m.callsign} cancelled it`,
    corrupt: "Its bytes did not match twice: given up",
  }[f.state] ?? f.state;
  const kind = { complete: "ok", refused: "bad", cancelled: "bad", corrupt: "bad" }[f.state] ?? "wait";
  out.push(fileLine(words, kind));
  if (f.state === "offered") {
    out.push(button("Accept", "Take the file: it comes in a session with this station, and goes on after a dropped session from where it stopped", () => fileAct("chat.file.accept", m)));
  }
  if (f.state === "offered" || f.state === "accepted") {
    out.push(button("Refuse", "Say no to the file; the other station is told", () => fileAct("chat.file.refuse", m)));
  }
  if (f.state === "complete") {
    out.push(button("Save", "Save a copy where you choose. The file is never opened or run here", () => saveFile(m)));
    if (SHOWN.includes(f.media)) {
      out.push(button("Show", "Show the picture in this window", (event) => showFile(m, event.currentTarget)));
    }
  }
  return out;
}

async function fileAct(method, m) {
  try {
    const answer = await call(method, { callsign: m.callsign, id: m.id });
    if (answer.message) onChat(answer.message);
  } catch (error) {
    say(error.message);
  }
}

function blobOf(answer) {
  const raw = atob(answer.data);
  const bytes = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i += 1) bytes[i] = raw.charCodeAt(i);
  return new Blob([bytes], { type: "application/octet-stream" });
}

async function saveFile(m) {
  try {
    const answer = await call("chat.file.get", { callsign: m.callsign, id: m.id, dir: m.dir });
    const url = URL.createObjectURL(blobOf(answer));
    const a = document.createElement("a");
    a.href = url;
    a.download = answer.name;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 10000);
    if (answer.path) say(`Also kept in ${answer.path}`);
  } catch (error) {
    say(error.message);
  }
}

async function showFile(m, at) {
  try {
    const answer = await call("chat.file.get", { callsign: m.callsign, id: m.id, dir: m.dir });
    if (!SHOWN.includes(answer.media)) return;
    const raw = blobOf(answer);
    const img = document.createElement("img");
    img.className = "chat-picture";
    img.alt = answer.name;
    img.src = URL.createObjectURL(new Blob([raw], { type: answer.media }));
    at.replaceWith(img);
  } catch (error) {
    say(error.message);
  }
}

let picked = null;

async function scaled(file, side) {
  if (!side || !SHOWN.includes(file.type) || file.type === "image/gif") return file;
  const bitmap = await createImageBitmap(file);
  const scale = Math.min(1, side / Math.max(bitmap.width, bitmap.height));
  if (scale >= 1) return file;
  const canvas = document.createElement("canvas");
  canvas.width = Math.round(bitmap.width * scale);
  canvas.height = Math.round(bitmap.height * scale);
  canvas.getContext("2d").drawImage(bitmap, 0, 0, canvas.width, canvas.height);
  const blob = await new Promise((resolve) => canvas.toBlob(resolve, "image/jpeg", 0.8));
  const name = file.name.replace(/\.[^.]*$/, "") + ".jpg";
  return new File([blob], name, { type: "image/jpeg" });
}

function airWords(bytes) {
  const bps = status?.state === "connected" ? status?.metrics?.throughput_bps : 0;
  const minutes = (rate) => Math.max(1, Math.round((bytes * 8) / rate / 60));
  if (bps > 0) return `about ${minutes(bps)} min at this session's ${Math.round(bps)} bit/s`;
  return `about ${minutes(1000)} min at 1000 bit/s (a good 2300 Hz path), ${minutes(100)} min at 100 bit/s (a weak 500 Hz path)`;
}

// A file to every station goes as coded pieces, one datagram each (ADR-0160): its first round
// is the pieces, a tenth more, the offer and the seal; repairs come after.
function castAirWords(bytes) {
  const piece = chatStatus?.cast_piece ?? 0;
  const air = chatStatus?.cast_piece_air_s ?? 0;
  if (!piece || !air) return "the station cannot send datagrams now";
  const k = Math.ceil(bytes / piece);
  const datagrams = k + Math.ceil(k / 10) + 2;
  return `${k} pieces, first round about ${Math.max(1, Math.round((datagrams * air) / 60))} min, then repairs`;
}

async function renderPicked() {
  const original = $("file-pick").files?.[0] ?? null;
  $("file-size-row").hidden = !original || !SHOWN.includes(original.type) || original.type === "image/gif";
  if (!original) {
    picked = null;
    $("file-info").textContent = "";
    $("btn-file-send").disabled = true;
    return;
  }
  try {
    picked = await scaled(original, Number($("file-scale").value));
  } catch {
    picked = original;
  }
  const toAll = isAll(current);
  const max = toAll ? (chatStatus?.cast_max ?? 0) : (chatStatus?.file_max ?? 1048576);
  const over = picked.size > max;
  $("file-info").textContent = over
    ? `${sizeWords(picked.size)}: over the ${sizeWords(max)} a file ${toAll ? "to every station" : ""} may be`.replace("  ", " ")
    : `${picked.name} · ${sizeWords(picked.size)}: ${toAll ? castAirWords(picked.size) : airWords(picked.size)}`;
  $("btn-file-send").disabled = over || picked.size === 0;
}
$("file-pick").addEventListener("change", renderPicked);
$("file-scale").addEventListener("change", renderPicked);

function openFile() {
  if (!current) return;
  $("file-dialog-title").textContent = isAll(current) ? "File to every station" : `File to ${current}`;
  $("btn-file-send").textContent = isAll(current) ? "Send to all" : "Offer file";
  $("file-said").textContent = "";
  $("file-pick").value = "";
  renderPicked();
  $("file-dialog").returnValue = "";
  $("file-dialog").showModal();
}
$("btn-chat-file").addEventListener("click", openFile);

function base64Of(buffer) {
  const bytes = new Uint8Array(buffer);
  let text = "";
  for (let i = 0; i < bytes.length; i += 0x8000) {
    text += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  }
  return btoa(text);
}

$("file-form").addEventListener("submit", async (event) => {
  if (event.submitter?.value !== "send") return;
  event.preventDefault();
  if (!picked || !current) return;
  $("btn-file-send").disabled = true;
  try {
    const answer = await call("chat.file.send", {
      to: current,
      name: picked.name,
      media: picked.type,
      data: base64Of(await picked.arrayBuffer()),
      precedence: $("chat-prec").value,
    });
    if (answer.message) onChat(answer.message);
    $("file-dialog").close("sent");
  } catch (error) {
    $("file-said").textContent = error.message;
    $("btn-file-send").disabled = false;
  }
});

// A roll call's stations: who answered, at what SNR and with what words, and who is missing
// once every slot has passed.
function rollTable(m) {
  const roll = m.roll;
  const table = document.createElement("table");
  table.className = "chat-roll";
  const answered = roll.stations.filter((s) => s.answered_ms != null).length;
  const caption = document.createElement("caption");
  caption.textContent = roll.over
    ? `${answered} of ${roll.stations.length} answered`
    : `${answered} of ${roll.stations.length} so far · the slots run about ${Math.ceil(
        (roll.gap_ds + roll.slot_ds * roll.stations.length) / 10,
      )} s`;
  caption.title = `Each station answers in a slot of ${(roll.slot_ds / 10).toFixed(1)} s, after ${(roll.gap_ds / 10).toFixed(1)} s of silence`;
  table.append(caption);
  const headRow = document.createElement("tr");
  for (const [word, why] of [
    ["Station", "The station named, in the order the slots go"],
    ["Answer", "When its check-in was heard, or whether it is still to come or missing"],
    ["SNR", "The SNR its check-in was heard at"],
    ["Remark", "The words its check-in carried"],
  ]) {
    const th = document.createElement("th");
    th.textContent = word;
    th.title = why;
    headRow.append(th);
  }
  table.append(headRow);
  for (const s of roll.stations) {
    const row = document.createElement("tr");
    const missing = s.answered_ms == null && roll.over;
    row.className = s.answered_ms != null ? "ok" : missing ? "missing" : "";
    const cells = [
      s.callsign,
      s.answered_ms != null ? timeOf(s.answered_ms) : missing ? "Missing" : "…",
      s.snr_db != null ? `${s.snr_db} dB` : "",
      s.remark ?? "",
    ];
    cells.forEach((value, i) => {
      const td = document.createElement("td");
      td.textContent = value;
      if (i === 0) td.className = "call";
      row.append(td);
    });
    table.append(row);
  }
  return table;
}

// How the next message goes: in a session (the default), or on the air at once as a datagram.
// A broadcast always goes as a datagram.
function renderSendVia() {
  const select = $("chat-via");
  const all = isAll(current);
  select.value = all ? "datagram" : select.value;
  select.disabled = all || !current;
  select.title = all
    ? "A broadcast goes on the air at once, outside any session, and brings no receipt"
    : "In a session: the message waits for a session and is confirmed. On the air now: it goes at once outside any session, 200 bytes at most, and comes back to the next session if no receipt arrives in a minute";
}

// The buttons that acknowledge a received message, with an optional comment. Shown open on a
// message that asked for it and not yet answered; behind "Acknowledge" otherwise.
function ackRow(m) {
  const row = document.createElement("div");
  row.className = "chat-ack-row";
  const open = m.ack && !m.answered;
  const toggle = document.createElement("button");
  toggle.className = "small ghost";
  toggle.textContent = "Acknowledge…";
  toggle.title = `Answer message ${m.id} with a person's acknowledgement`;
  const parts = document.createElement("span");
  parts.className = "chat-ack-parts";
  parts.hidden = !open;
  toggle.hidden = open;
  toggle.addEventListener("click", () => {
    parts.hidden = false;
    toggle.hidden = true;
    comment.focus();
  });
  const comment = document.createElement("input");
  comment.className = "chat-ack-comment";
  comment.placeholder = "Comment";
  comment.setAttribute("aria-label", `Comment with the acknowledgement of message ${m.id}`);
  comment.title = "Words sent with the acknowledgement, if any";
  parts.append(comment);
  for (const [code, word, why] of ACK_CODES) {
    const button = document.createElement("button");
    button.className = "small";
    button.textContent = word;
    button.dataset.code = code;
    button.title = isAll(m.callsign)
      ? `${why}: sent to ${m.from} at once as an acknowledgement of its bulletin`
      : `${why}: sent to ${m.callsign} as an acknowledgement of message ${m.id}`;
    button.addEventListener("click", () => acknowledge(m, code, comment.value));
    parts.append(button);
  }
  row.append(toggle, parts);
  return row;
}

async function acknowledge(m, code, comment) {
  try {
    const answer = await call("chat.ack", { callsign: m.callsign, id: m.id, code, comment: comment.trim() });
    if (answer.message) onChat(answer.message);
    await loadHistory();
    say("");
  } catch (error) {
    say(error.message);
  }
}

async function cancelMessage(m) {
  try {
    await call("chat.cancel", { callsign: m.callsign, id: m.id });
  } catch (error) {
    say(error.message);
  }
}

// A chat event: a message changed or arrived.
function onChat(message) {
  if (!$("net-view").hidden) scheduleNet();
  const call = normalise(message.callsign);
  if (call === current) {
    const at = messages.findIndex((m) => m.dir === message.dir && m.id === message.id);
    if (at >= 0) messages[at] = message;
    else messages.push(message);
    renderMessages();
    if (message.dir === "in") markRead();
  }
  scheduleConversations();
}

let conversationsTimer = null;
let netTimer = null;
function scheduleNet() {
  clearTimeout(netTimer);
  netTimer = setTimeout(loadNet, 300);
}

function scheduleConversations() {
  clearTimeout(conversationsTimer);
  conversationsTimer = setTimeout(loadConversations, 250);
}

async function loadConversations() {
  if (!connected()) return;
  try {
    const answer = await call("chat.conversations");
    conversations = answer.conversations ?? [];
    renderConversations();
    // a window opened with nothing chosen shows the newest conversation
    if (!current && conversations.length) open(conversations[0].callsign);
  } catch {
    // shown again at the next refresh
  }
}

async function loadHeard() {
  if (!connected()) return;
  try {
    const answer = await call("heard.list");
    heard = (answer.stations ?? []).slice().sort((a, b) => b.last_heard_ms - a.last_heard_ms);
    renderHeard();
    renderHead();
  } catch {
    // shown again at the next refresh
  }
}

// ── sending ─────────────────────────────────────────────────────────
let saidTimer = null;
function say(text) {
  clearTimeout(saidTimer);
  $("chat-said").textContent = text;
  $("chat-said").title = text;
  if (text) saidTimer = setTimeout(() => say(""), 8000);
}

async function send(text) {
  const words = String(text ?? "").replace(/[\r\n]+$/, "");
  if (!current || !words.trim()) return false;
  try {
    const answer = await call("chat.send", {
      to: current,
      text: words,
      precedence: $("chat-prec").value,
      ack: $("chat-ack").checked,
      via: isAll(current) ? "datagram" : $("chat-via").value,
    });
    if (answer.message) onChat(answer.message);
    say("");
    return true;
  } catch (error) {
    say(error.message);
    return false;
  }
}

async function sendTyped() {
  const box = $("chat-text");
  const text = box.value;
  if (!text.trim()) return;
  // taken at once: what is typed while the modem answers starts the next message
  box.value = "";
  if (!(await send(text))) box.value = text + box.value;
}

$("btn-chat-send").addEventListener("click", sendTyped);
// priority and emergency ask for an acknowledgement by default (D5); the box can be unticked
$("chat-prec").addEventListener("change", () => {
  const p = $("chat-prec").value;
  $("chat-ack").checked = p === "priority" || p === "emergency";
});
$("chat-text").addEventListener("keydown", (event) => {
  if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
    event.preventDefault();
    sendTyped();
  }
});

// ── forms (step 3b: RadioPost's templates, ADR-0157 D4) ────────────
let formTemplates = null; // chat.forms, asked once

function formTemplate() {
  return formTemplates?.find((t) => t.fingerprint === $("form-template").value) ?? null;
}

async function openForm() {
  if (!current) return;
  $("form-said").textContent = "";
  if (!formTemplates) {
    try {
      formTemplates = (await call("chat.forms")).forms ?? [];
    } catch (error) {
      say(error.message);
      return;
    }
    const select = $("form-template");
    select.replaceChildren(
      ...formTemplates.map((t) => {
        const option = document.createElement("option");
        option.value = t.fingerprint;
        option.textContent = t.name;
        option.title = t.note ?? t.name;
        return option;
      }),
    );
    renderFormFields();
  }
  $("form-dialog-title").textContent = `Form to ${current}`;
  $("form-dialog").returnValue = "";
  $("form-dialog").showModal();
}

const BOUND_NOTE = {
  date: "Filled in by the modem: the date the form is written",
  time: "Filled in by the modem: the time the form is written",
};

function fieldInput(field, id) {
  const kind = field.type;
  let input;
  if (kind === "text") {
    input = document.createElement("textarea");
    input.rows = 4;
  } else if (kind === "choice") {
    input = document.createElement("select");
    input.append(new Option("", ""));
    for (const c of field.choices ?? []) input.append(new Option(c, c));
  } else if (kind === "check") {
    input = document.createElement("input");
    input.type = "checkbox";
  } else if (kind === "multi") {
    input = document.createElement("select");
    input.multiple = true;
    input.size = Math.min(6, (field.choices ?? []).length);
    for (const c of field.choices ?? []) input.append(new Option(c, c));
  } else {
    input = document.createElement("input");
    input.type = { date: "date", time: "time", datetime: "datetime-local" }[kind] ?? "text";
    if (kind === "number") input.inputMode = "decimal";
    if (kind === "position") input.placeholder = "EM73 or 33.85, -84.21";
    if (field.max) input.maxLength = field.max;
  }
  if (id) input.id = id;
  input.dataset.n = String(field.n);
  input.dataset.kind = kind;
  return input;
}

function rowsTable(field) {
  const table = document.createElement("table");
  table.className = "form-rows";
  table.dataset.n = String(field.n);
  const head = document.createElement("tr");
  for (const c of field.columns ?? []) {
    const th = document.createElement("th");
    th.textContent = c.label;
    head.append(th);
  }
  const body = document.createElement("tbody");
  const addRow = () => {
    const tr = document.createElement("tr");
    for (const c of field.columns ?? []) {
      const td = document.createElement("td");
      const input = fieldInput(c);
      input.setAttribute("aria-label", c.label);
      td.append(input);
      tr.append(td);
    }
    body.append(tr);
  };
  addRow();
  const thead = document.createElement("thead");
  thead.append(head);
  table.append(thead, body);
  const add = document.createElement("button");
  add.type = "button";
  add.className = "small ghost";
  add.textContent = "Add row";
  add.title = `Another row of ${field.label}`;
  add.addEventListener("click", addRow);
  const wrap = document.createElement("div");
  wrap.append(table, add);
  return wrap;
}

function renderFormFields() {
  const box = $("form-fields");
  box.replaceChildren();
  const t = formTemplate();
  if (!t) return;
  for (const field of t.fields) {
    if (field.type === "heading") {
      const h = document.createElement("h3");
      h.textContent = field.label;
      box.append(h);
      continue;
    }
    const row = document.createElement("div");
    row.className = "form-field";
    const id = `form-f${field.n}`;
    const label = document.createElement("label");
    label.htmlFor = id;
    label.textContent = field.required ? `${field.label} *` : field.label;
    if (field.unit) label.textContent += ` (${field.unit})`;
    if (field.bound === "date" || field.bound === "time") {
      const note = document.createElement("span");
      note.className = "sub";
      note.textContent = "filled in when sent";
      note.title = BOUND_NOTE[field.bound];
      row.append(label, note);
    } else if (field.type === "rows") {
      row.append(label, rowsTable(field));
    } else {
      const input = fieldInput(field, id);
      if (field.bound === "subject") input.dataset.subject = "1";
      if (field.required) input.required = true;
      row.append(label, input);
    }
    box.append(row);
  }
}

function inputValue(input) {
  const kind = input.dataset.kind;
  if (kind === "check") return input.checked ? true : null;
  if (kind === "multi") {
    const picked = [...input.selectedOptions].map((o) => o.value);
    return picked.length ? picked : null;
  }
  const v = input.value;
  if (!v.trim()) return null;
  if (kind === "datetime") return v.replace("T", " ");
  return v;
}

function formValues() {
  const values = {};
  let subject = "";
  for (const input of $("form-fields").querySelectorAll(".form-field > [data-n]")) {
    const v = inputValue(input);
    if (input.dataset.subject) {
      subject = v ?? "";
      continue;
    }
    if (v !== null) values[input.dataset.n] = v;
  }
  for (const table of $("form-fields").querySelectorAll("table.form-rows")) {
    const rows = [];
    for (const tr of table.tBodies[0].rows) {
      const row = {};
      for (const input of tr.querySelectorAll("[data-n]")) {
        const v = inputValue(input);
        if (v !== null) row[input.dataset.n] = v;
      }
      if (Object.keys(row).length) rows.push(row);
    }
    if (rows.length) values[table.dataset.n] = rows;
  }
  return { values, subject };
}

async function sendForm() {
  const { values, subject } = formValues();
  $("btn-form-send").disabled = true;
  try {
    const answer = await call("chat.send", {
      to: current,
      form: { template: $("form-template").value, values, subject },
      precedence: $("chat-prec").value,
      ack: $("chat-ack").checked,
    });
    if (answer.message) onChat(answer.message);
    $("form-dialog").close("sent");
    renderFormFields();
  } catch (error) {
    $("form-said").textContent = error.message;
    $("form-said").title = error.message;
  } finally {
    $("btn-form-send").disabled = false;
  }
}

$("btn-chat-form").addEventListener("click", openForm);
$("form-template").addEventListener("change", renderFormFields);
$("form-form").addEventListener("submit", (event) => {
  if (event.submitter?.value !== "send") return;
  event.preventDefault();
  if (!$("form-form").reportValidity()) return;
  sendForm();
});

// A form prints as its paper form (RadioPost's layout, each field placed by number), else as its
// text. The page is printed from a frame of its own, so the chat window's styles stay out of it.
async function printForm(m) {
  let page;
  try {
    const shown = await call("chat.form", { callsign: m.callsign, dir: m.dir, id: m.id });
    page = shown.layout ? paper(shown) : null;
    if (!page) page = textPage(shown.title, m.text);
  } catch (error) {
    say(error.message);
    page = textPage("Form", m.text);
  }
  const frame = $("print-frame");
  frame.hidden = false;
  frame.onload = () => {
    frame.onload = null;
    frame.contentWindow.focus();
    frame.contentWindow.print();
    setTimeout(() => {
      frame.hidden = true;
    }, 1000);
  };
  frame.srcdoc = page;
}

function paper(shown) {
  const t = document.createElement("template");
  t.innerHTML = shown.layout;
  const rows = new Map((shown.rows ?? []).map((r) => [String(r.n), r]));
  for (const place of t.content.querySelectorAll("[data-field]")) {
    const r = rows.get(place.dataset.field);
    if (place.tagName !== "TBODY") {
      place.textContent = r?.value ?? "";
      continue;
    }
    // a table's rows, then empty lines to the paper form's own number of them (data-rows)
    const columns = place.closest("table").querySelectorAll("thead th").length;
    const lines = r?.table?.rows ?? [];
    const blank = Math.max(0, Number(place.dataset.rows || 0) - lines.length);
    const tr = (cells) => {
      const row = document.createElement("tr");
      for (const c of cells) {
        const td = document.createElement("td");
        td.textContent = c;
        row.append(td);
      }
      return row;
    };
    place.replaceChildren(
      ...lines.map(tr),
      ...Array.from({ length: blank }, () => tr(Array(columns).fill(""))),
    );
  }
  const holder = document.createElement("div");
  holder.append(t.content);
  return `<!doctype html><meta charset="utf-8"><title>${escapeHtml(shown.title)}</title><body>${holder.innerHTML}</body>`;
}

function escapeHtml(text) {
  return String(text).replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
}

function textPage(title, text) {
  return `<!doctype html><meta charset="utf-8"><title>${escapeHtml(title)}</title><body><pre style="font: 11pt/1.4 monospace; white-space: pre-wrap">${escapeHtml(text)}</pre></body>`;
}

// ── quick messages ──────────────────────────────────────────────────
const QUICK_KEY = "aether.chat.quick";
const QUICK_DEFAULT = ["QSL", "Stand by", "Say again", "QSY?", "73"];

function quickMessages() {
  try {
    const kept = JSON.parse(localStorage.getItem(QUICK_KEY) ?? "null");
    if (Array.isArray(kept)) return kept.filter((t) => typeof t === "string" && t.trim()).slice(0, 9);
  } catch {
    // the defaults
  }
  return QUICK_DEFAULT;
}

function renderQuick() {
  const row = $("chat-quick");
  row.replaceChildren();
  quickMessages().forEach((text, i) => {
    const button = document.createElement("button");
    button.className = "small";
    button.textContent = text;
    button.title = `Send "${text}" (Ctrl+${i + 1})`;
    button.addEventListener("click", () => send(text));
    row.append(button);
  });
  const edit = document.createElement("button");
  edit.className = "small ghost";
  edit.textContent = "Edit…";
  edit.title = "Change the quick messages";
  edit.addEventListener("click", editQuick);
  row.append(edit);
}

function editQuick() {
  const dialog = $("quick-dialog");
  $("quick-edit").value = quickMessages().join("\n");
  dialog.returnValue = "";
  dialog.showModal();
}

$("quick-dialog").addEventListener("close", () => {
  const dialog = $("quick-dialog");
  try {
    if (dialog.returnValue === "save") {
      const lines = $("quick-edit")
        .value.split("\n")
        .map((l) => l.trim())
        .filter(Boolean)
        .slice(0, 9);
      localStorage.setItem(QUICK_KEY, JSON.stringify(lines));
    } else if (dialog.returnValue === "reset") {
      localStorage.removeItem(QUICK_KEY);
    }
  } catch {
    // kept for this window only
  }
  renderQuick();
});
window.addEventListener("storage", (event) => {
  if (event.key === QUICK_KEY) renderQuick();
});

// ── roll calls (ADR-0158) ────────────────────────────────────────────
// The stations named are kept for the next roll call, in the order typed.
const ROLL_KEY = "aether.chat.roll";

$("btn-chat-rollcall").addEventListener("click", () => {
  let kept = "";
  try {
    kept = localStorage.getItem(ROLL_KEY) ?? "";
  } catch {
    // an empty list
  }
  $("roll-stations").value = kept;
  $("roll-said").textContent = "";
  $("roll-dialog").returnValue = "";
  $("roll-dialog").showModal();
});

$("roll-form").addEventListener("submit", async (event) => {
  if (event.submitter?.value !== "call") return;
  event.preventDefault();
  const stations = $("roll-stations")
    .value.split(/[\s,;]+/)
    .map(normalise)
    .filter(Boolean);
  const wrong = stations.find((c) => !CALLSIGN.test(c));
  if (wrong) {
    $("roll-said").textContent = `${wrong} is not a callsign`;
    return;
  }
  if (stations.length === 0) {
    $("roll-said").textContent = "Name the stations to answer, in the order they answer";
    return;
  }
  try {
    const answer = await call("chat.rollcall", { stations, precedence: $("roll-prec").value });
    try {
      localStorage.setItem(ROLL_KEY, stations.join(" "));
    } catch {
      // not kept
    }
    if (answer.message) onChat(answer.message);
    $("roll-dialog").close();
  } catch (error) {
    $("roll-said").textContent = error.message;
  }
});

// ── net control (ADR-0161) ──────────────────────────────────────────
// The table is the modem's `chat.net`: built from the journal and the stations heard each time
// it is asked. Nothing in it goes on the air; the buttons send what they say.
let netTable = null;

function showNet(on) {
  $("net-view").hidden = !on;
  document.querySelector("main.chat-main").hidden = on;
  $("btn-net").setAttribute("aria-pressed", String(on));
  if (on) loadNet();
}
$("btn-net").addEventListener("click", () => showNet($("net-view").hidden));
$("btn-net-close").addEventListener("click", () => showNet(false));

async function loadNet() {
  if (!connected()) return;
  try {
    netTable = (await call("chat.net")).net;
  } catch (error) {
    say(error.message);
    return;
  }
  renderNet();
}

function netCell(text, title = "", kind = "") {
  const cell = document.createElement("td");
  cell.textContent = text;
  if (title) cell.title = title;
  if (kind) cell.className = kind;
  return cell;
}

const STATUS_KIND = { 1: "ok", 2: "warn", 3: "ok", 4: "warn", 5: "bad", 6: "warn" };
const TASK_KIND = { 1: "warn", 2: "ok", 3: "ok", 4: "", 5: "bad" };
const ROLL_WORDS = { answered: ["Answered", "ok"], missing: ["No answer", "bad"], waiting: ["Waiting", "warn"] };

function renderNet() {
  const net = netTable;
  if (!net) return;
  $("net-name").textContent = net.name ? `Net: ${net.name}` : "Net";
  const listed = net.stations.filter((r) => r.listed).length;
  $("net-count").textContent = `${listed} on the list · ${net.stations.length - listed} more reported`;
  $("net-bulletin-head").textContent = net.bulletin ? `Bulletin #${net.bulletin.id}` : "Bulletin";
  const rows = $("net-rows");
  rows.replaceChildren();
  for (const r of net.stations) {
    const tr = document.createElement("tr");
    const station = netCell(r.callsign, `Open the conversation with ${r.callsign}`, "call");
    station.tabIndex = 0;
    station.addEventListener("click", () => {
      showNet(false);
      open(r.callsign);
    });
    tr.append(station);
    tr.append(netCell(r.tactical ?? ""));
    tr.append(
      r.last_heard_ms
        ? netCell(timeOf(r.last_heard_ms), new Date(r.last_heard_ms).toLocaleString())
        : netCell(r.listed ? "not yet" : "", r.listed ? "On the net list, not heard yet" : ""),
    );
    tr.append(netCell(r.snr_db == null ? "" : `${Math.round(r.snr_db)} dB`));
    if (r.status) {
      const word = r.status.kind === "checkin" ? "Checked in" : (STATUS_WORDS[r.status.code] ?? "Status");
      const text = r.status.words ? `${word}: ${r.status.words}` : word;
      tr.append(netCell(text, `Since ${new Date(r.status.at_ms).toLocaleString()}`, r.status.kind === "checkin" ? "ok" : (STATUS_KIND[r.status.code] ?? "")));
    } else {
      tr.append(netCell(r.listed ? "Expected" : ""));
    }
    if (r.task) {
      const cell = netCell(
        `${r.task.words} · ${TASK_WORDS[r.task.state] ?? r.task.state}`,
        `Since ${new Date(r.task.at_ms).toLocaleString()}`,
        TASK_KIND[r.task.state] ?? "",
      );
      if (r.task.state === 1 || r.task.state === 2) {
        const cancel = document.createElement("button");
        cancel.className = "small ghost";
        cancel.textContent = "Cancel";
        cancel.title = `Cancel this task: ${r.callsign} is told`;
        cancel.addEventListener("click", () => changeTask(r.callsign, r.task.id, "out", "cancelled"));
        cell.append(" ", cancel);
      }
      tr.append(cell);
    } else {
      tr.append(netCell(""));
    }
    tr.append(
      r.bulletin
        ? netCell(ACK_WORDS[r.bulletin] ?? "Acknowledged", "Its acknowledgement of your last bulletin", r.bulletin === 4 ? "warn" : "ok")
        : netCell(net.bulletin ? "No answer" : "", "", net.bulletin ? "warn" : ""),
    );
    const roll = r.roll ? ROLL_WORDS[r.roll] : null;
    tr.append(roll ? netCell(roll[0], "", roll[1]) : netCell(""));
    rows.append(tr);
  }
  $("net-empty").hidden = net.stations.length > 0;
}

function netList() {
  return chatStatus?.incident?.net ?? [];
}

$("btn-net-list").addEventListener("click", () => {
  $("netlist-stations").value = netList().join(" ");
  $("netlist-said").textContent = "";
  $("netlist-dialog").showModal();
});
$("netlist-form").addEventListener("submit", async (event) => {
  if (event.submitter?.value !== "save") return;
  event.preventDefault();
  const net = $("netlist-stations").value.split(/[\s,;]+/).map(normalise).filter(Boolean);
  const wrong = net.find((c) => !CALLSIGN.test(c));
  if (wrong) {
    $("netlist-said").textContent = `${wrong} is not a callsign`;
    return;
  }
  try {
    const answer = await call("chat.incident", { net: net.length ? net : null });
    chatStatus = { ...(chatStatus ?? {}), incident: answer.incident };
    $("netlist-dialog").close();
    loadNet();
  } catch (error) {
    $("netlist-said").textContent = error.message;
  }
});

$("btn-net-roll").addEventListener("click", async () => {
  const stations = netList();
  if (stations.length === 0) {
    $("btn-net-list").click();
    return;
  }
  try {
    const answer = await call("chat.rollcall", { stations });
    if (answer.message) onChat(answer.message);
    loadNet();
  } catch (error) {
    say(error.message);
  }
});

$("btn-net-bulletin").addEventListener("click", async () => {
  showNet(false);
  await open(ALL);
});

$("btn-net-export").addEventListener("click", async () => {
  try {
    const incident = chatStatus?.incident?.name;
    const answer = await call("chat.export", incident ? { format: "csv", incident } : { format: "csv" });
    say(`${answer.messages} message${answer.messages === 1 ? "" : "s"} written to ${answer.path}`);
  } catch (error) {
    say(error.message);
  }
});

$("btn-net-task").addEventListener("click", () => {
  $("task-to").value = current && !isAll(current) ? current : "";
  $("task-words").value = "";
  $("task-said").textContent = "";
  $("task-dialog").showModal();
});
$("task-form").addEventListener("submit", async (event) => {
  if (event.submitter?.value !== "send") return;
  event.preventDefault();
  const to = normalise($("task-to").value);
  if (!CALLSIGN.test(to)) {
    $("task-said").textContent = "A task goes to one station: type its callsign";
    return;
  }
  try {
    const answer = await call("chat.task", { to, words: $("task-words").value.trim(), via: $("task-via").value });
    if (answer.message) onChat(answer.message);
    $("task-dialog").close();
    if (!$("net-view").hidden) loadNet();
  } catch (error) {
    $("task-said").textContent = error.message;
  }
});

$("btn-my-status").addEventListener("click", () => {
  $("status-said").textContent = "";
  $("status-dialog").showModal();
});
$("status-form").addEventListener("submit", async (event) => {
  if (event.submitter?.value !== "send") return;
  event.preventDefault();
  const to = normalise($("status-to").value) || ALL;
  if (!isAll(to) && !CALLSIGN.test(to)) {
    $("status-said").textContent = `${to} is not a callsign`;
    return;
  }
  try {
    const answer = await call("chat.send", {
      to,
      status: $("status-code").value,
      text: $("status-words").value.trim(),
      via: "datagram",
    });
    if (answer.message) onChat(answer.message);
    $("status-dialog").close();
  } catch (error) {
    $("status-said").textContent = error.message;
  }
});

// ── calling ─────────────────────────────────────────────────────────
// The panel's own Connect and Disconnect, the same methods: one connection manager, the
// modem's.
$("btn-chat-call").addEventListener("click", async () => {
  if (!current) return;
  try {
    await call("connect", { remote: current });
    say(`Calling ${current}`);
  } catch (error) {
    say(error.message);
  }
  refresh();
});
$("btn-chat-hangup").addEventListener("click", async () => {
  try {
    await call("disconnect");
  } catch (error) {
    say(error.message);
  }
  refresh();
});

// ── the status bar and the suspend switch ───────────────────────────
const STATE_WORDS = {
  idle: "Idle",
  connecting: "Calling",
  connected: "Connected",
  disconnecting: "Closing",
};

function renderStatus() {
  const s = status ?? {};
  const who = s.remote && s.state !== "idle" ? ` ${s.remote}` : "";
  $("st-state").textContent = connected() ? `${STATE_WORDS[s.state] ?? s.state ?? "—"}${who}` : "No modem";
  const dial = [];
  if (s.frequency_hz) dial.push(`${formatMHz(s.frequency_hz)} MHz`);
  const hz = s.bandwidth?.bandwidth_hz;
  if (hz) dial.push(`${hz} Hz`);
  const rung = s.metrics?.sending_rung;
  if (s.state === "connected" && Number.isInteger(rung)) dial.push(`rung ${rung}`);
  $("st-dial").textContent = dial.join(" · ") || "—";
  const bps = s.metrics?.throughput_bps;
  $("st-rate").textContent = s.state === "connected" && bps > 0 ? `${Math.round(bps)} bit/s` : "";
  const queued = conversations.reduce((n, c) => n + (c.queued ?? 0), 0);
  $("st-queue").textContent = queued ? `Queue ${queued}` : "";
  const suspended = chatStatus?.suspended === true;
  const auto = $("st-auto");
  auto.textContent = suspended ? "Automatic transmissions: suspended" : "Automatic transmissions: on";
  auto.classList.toggle("warn-text", suspended);
  const button = $("btn-suspend");
  button.setAttribute("aria-pressed", String(suspended));
  button.textContent = suspended ? "Let chat transmit again" : "Suspend chat transmissions";
  button.disabled = !connected();
  renderIncident();
  $("btn-incident").disabled = !connected();
  if (chatStatus?.fault) $("chat-note").textContent = `The chat journal: ${chatStatus.fault}`;
  $("chat-note").hidden = connected() && !chatStatus?.fault;
  renderHead();
}

async function toggleSuspend() {
  const on = chatStatus?.suspended !== true;
  try {
    const answer = await call("chat.suspend", { on });
    chatStatus = { ...(chatStatus ?? {}), suspended: answer.suspended === true };
    renderStatus();
  } catch (error) {
    say(error.message);
  }
}
$("btn-suspend").addEventListener("click", toggleSuspend);

// ── the incident and the log's export ───────────────────────────────
function renderIncident() {
  const incident = chatStatus?.incident ?? {};
  const name = incident.name ?? "";
  const tactical = incident.tactical ?? "";
  const exercise = incident.exercise === true;
  const bar = $("incident-bar");
  bar.hidden = !name && !tactical && !exercise;
  bar.classList.toggle("exercise", exercise);
  $("incident-tag").hidden = !exercise;
  $("incident-name").textContent = name ? (exercise ? `Exercise: ${name}` : `Incident: ${name}`) : exercise ? "Exercise" : "";
  $("incident-tactical").textContent = tactical ? `This station: ${tactical}` : "";
}

function openIncident() {
  const incident = chatStatus?.incident ?? {};
  $("incident-name-in").value = incident.name ?? "";
  $("incident-tactical-in").value = incident.tactical ?? "";
  $("incident-exercise").checked = incident.exercise === true;
  $("export-scope").value = incident.name ? "incident" : "all";
  $("export-scope").options[0].disabled = !incident.name;
  $("export-said").textContent = "";
  $("files-from-in").value = (chatStatus?.accept_files_from ?? []).join(" ");
  $("incident-dialog").returnValue = "";
  $("incident-dialog").showModal();
}
$("btn-incident").addEventListener("click", openIncident);

async function saveIncident() {
  const name = $("incident-name-in").value.trim();
  const tactical = $("incident-tactical-in").value.trim();
  const answer = await call("chat.incident", {
    name: name || null,
    tactical: tactical || null,
    exercise: $("incident-exercise").checked,
  });
  chatStatus = { ...(chatStatus ?? {}), incident: answer.incident };
  const from = $("files-from-in")
    .value.split(/[\s,;]+/)
    .map(normalise)
    .filter(Boolean);
  const files = await call("chat.files", { accept_from: from });
  chatStatus = { ...(chatStatus ?? {}), accept_files_from: files.accept_from ?? [] };
  renderStatus();
}

async function exportLog(format) {
  const incident = chatStatus?.incident ?? {};
  const params = { format };
  if ($("export-scope").value === "incident" && incident.name) params.incident = incident.name;
  const answer = await call("chat.export", params);
  const said = `${answer.messages} message${answer.messages === 1 ? "" : "s"} written to ${answer.path}`;
  $("export-said").textContent = said;
  $("export-said").title = said;
}

$("incident-form").addEventListener("submit", async (event) => {
  const what = event.submitter?.value;
  if (what === "cancel") return;
  event.preventDefault();
  try {
    if (what === "save") {
      await saveIncident();
      $("incident-dialog").close("saved");
    } else if (what === "csv" || what === "text") {
      await exportLog(what);
    }
  } catch (error) {
    $("export-said").textContent = error.message;
  }
});

async function refresh() {
  if (!connected()) return;
  try {
    [status, chatStatus] = await Promise.all([call("status"), call("chat.status")]);
  } catch {
    return;
  }
  renderStatus();
}

// ── the lamps ───────────────────────────────────────────────────────
function setLamp(id, on, label) {
  const lamp = $(id);
  lamp.classList.toggle("on", on);
  if (lamp.getAttribute("aria-label") !== label) lamp.setAttribute("aria-label", label);
}

function applyMetrics(m) {
  setLamp("lamp-ptt", m.transmitting === true, m.transmitting ? "Transmitting" : "Not transmitting");
  setLamp("lamp-rx", m.receiving === true, m.receiving ? "A burst is arriving" : "Nothing arriving");
  setLamp("lamp-busy", m.channel_busy === true, m.channel_busy ? "Channel busy" : "Channel clear");
}

function setLink(up) {
  setLamp("lamp-link", up, up ? "Connected to the modem" : "Not connected to the modem");
  const note = $("chat-note");
  if (!up) note.textContent = `No modem at ${endpoint()}. Retrying.`;
  note.hidden = up;
  renderStatus();
}

// ── keyboard ────────────────────────────────────────────────────────
function moveConversation(step) {
  const calls = [...$("conversations").querySelectorAll(".chat-conv")].map((e) => e.dataset.call);
  if (calls.length === 0) return;
  const at = calls.indexOf(current);
  const next = calls[Math.max(0, Math.min(calls.length - 1, at < 0 ? 0 : at + step))];
  if (next && next !== current) open(next);
}

document.addEventListener("keydown", (event) => {
  if ($("quick-dialog").open || $("form-dialog").open || $("incident-dialog").open) return;
  if (event.ctrlKey && !event.altKey && !event.shiftKey && /^[1-9]$/.test(event.key)) {
    const text = quickMessages()[Number(event.key) - 1];
    if (text) {
      event.preventDefault();
      send(text);
    }
  } else if (event.altKey && (event.key === "ArrowUp" || event.key === "ArrowDown")) {
    event.preventDefault();
    moveConversation(event.key === "ArrowUp" ? -1 : 1);
  } else if (event.ctrlKey && event.shiftKey && (event.key === "S" || event.key === "s")) {
    event.preventDefault();
    toggleSuspend();
  }
});
$("conversations").addEventListener("keydown", (event) => {
  if (event.key === "ArrowUp" || event.key === "ArrowDown") {
    event.preventDefault();
    moveConversation(event.key === "ArrowUp" ? -1 : 1);
  }
});

function openTyped() {
  const call = normalise($("chat-new-call").value);
  if (!call) return;
  $("chat-new-call").value = "";
  open(call);
}
$("btn-chat-new").addEventListener("click", openTyped);
$("chat-new-call").addEventListener("keydown", (event) => {
  if (event.key === "Enter") {
    event.preventDefault();
    openTyped();
  }
});
$("chat-find").addEventListener("input", () => {
  renderConversations();
  renderHeard();
});
document.addEventListener("visibilitychange", markRead);

// ── the connection ──────────────────────────────────────────────────
function connect() {
  socket = new WebSocket(endpoint());
  socket.addEventListener("open", async () => {
    reconnectDelay = 500;
    setLink(true);
    await Promise.all([loadConversations(), loadHeard(), refresh()]);
    if (current) loadHistory();
  });
  socket.addEventListener("message", (message) => {
    let frame;
    try {
      frame = JSON.parse(message.data);
    } catch {
      return;
    }
    if (frame.event !== undefined) {
      const data = frame.data ?? {};
      if (frame.event === "metrics") applyMetrics(data);
      else if (frame.event === "chat") onChat(data);
      else if (frame.event === "state") refresh();
      else if (frame.event === "heard") loadHeard();
      return;
    }
    const waiting = pending.get(frame.id);
    if (!waiting) return;
    pending.delete(frame.id);
    if (frame.ok) waiting.resolve(frame.result ?? {});
    else waiting.reject(new Error(frame.error?.message ?? "the modem refused"));
  });
  socket.addEventListener("close", () => {
    setLink(false);
    applyMetrics({});
    for (const [id, waiting] of pending) {
      waiting.reject(new Error("the connection closed"));
      pending.delete(id);
    }
    setTimeout(connect, reconnectDelay);
    reconnectDelay = Math.min(reconnectDelay * 2, 10000);
  });
  socket.addEventListener("error", () => socket.close());
}

// the status and the suspend switch, which no event carries, every two seconds
setInterval(refresh, 2000);

// ── docking ─────────────────────────────────────────────────────────
// As the signal window: under the shell, Dock asks the shell to close the window and the shell
// tells the panel; in a browser this page closes itself and says so on a channel.
const tauri = window.__TAURI__;
let channel = null;
try {
  channel = new BroadcastChannel("aether-chat");
} catch {
  channel = null;
}

function announce(alive) {
  try {
    channel?.postMessage({ alive });
  } catch {
    // a closed channel says nothing
  }
}

$("btn-dock").addEventListener("click", async () => {
  if (tauri?.event?.emit) {
    try {
      await tauri.event.emit("panel-chat", {
        action: "dock",
        window: tauri.window?.getCurrentWindow?.().label ?? "chat",
      });
      return;
    } catch {
      // an older shell: close the window ourselves below
    }
  }
  announce(false);
  window.close();
});
channel?.addEventListener("message", (event) => {
  if (event.data?.dock === true) {
    announce(false);
    window.close();
  }
});

announce(true);
setInterval(() => announce(true), 2000);
window.addEventListener("pagehide", () => announce(false));

renderQuick();
renderConversations();
renderHeard();
setLink(false);
try {
  const kept = localStorage.getItem("aether.chat.current");
  const asked = new URLSearchParams(location.search).get("with");
  if (asked || kept) open(asked || kept);
} catch {
  // no conversation open
}
connect();
