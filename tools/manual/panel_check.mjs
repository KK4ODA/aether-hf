// SPDX-License-Identifier: MIT OR Apache-2.0
// The panel's own checks: the real panel in headless Chrome, fed the manual's made-up station
// (screens.mjs), and what an operator reads asserted rather than photographed.
//
//     node tools/manual/panel_check.mjs
//
// Each check opens one of the manual's scenes and asks the page for the problems it finds; any
// problem fails the run. They hold what report 22 changed (2026-11-25): the settings an external
// program sets greyed beside what is in use, the Mode tile's two rows, the speed chart's lines
// both ways, and the banner for a held DISCONNECT. Needs what screens.mjs needs: Node 22 or
// later, Chrome or Chromium ($CHROME names one) and uv.

import {EXTERNAL_CALL, ME, SCENES, Cdp, launch, openScene, serve, sleep} from "./screens.mjs";
import {rm} from "node:fs/promises";

/// The held DISCONNECT in a small view (KK4ODA, 2026-11-25: not seen in Compact): shown, on
/// screen and under the header's display, not over it; its × hides it, and a new held
/// DISCONNECT (another time) shows it again. The status is read every 5 s, so it waits 6.
const HELD_COMPACT = `(async () => {
  const out = [], $ = (id) => document.getElementById(id);
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const held = $("held-banner"), x = $("btn-held-dismiss");
  if (!document.body.classList.contains("compact")) out.push("the page is not in a small view");
  const box = held.getBoundingClientRect();
  if (held.hidden || box.height === 0) out.push("the held banner is hidden");
  if (box.bottom > innerHeight) out.push("the held banner ends at " + Math.round(box.bottom) + " px, under the window's " + innerHeight);
  const well = document.querySelector(".well-row").getBoundingClientRect();
  if (box.top < well.bottom - 1) out.push("the held banner starts at " + Math.round(box.top) + " px, over the display well ending at " + Math.round(well.bottom));
  if (!x || x.tagName !== "BUTTON") return out.concat(["the held banner has no dismiss button"]);
  if (x.getAttribute("aria-label") !== "Dismiss" || !x.title) out.push("its × has no name or tooltip");
  const xb = x.getBoundingClientRect();
  if (xb.width === 0 || xb.right > innerWidth) out.push("its × is not on screen");
  x.click();
  await sleep(6000);
  if (!held.hidden) out.push("the held banner came back after its × for the same disconnect");
  if ($("session-banner").hidden) out.push("the session banner went with it");
  window.__screens.held = Date.now();
  await sleep(6000);
  if (held.hidden) out.push("a new held disconnect does not show after the last one was dismissed");
  return out;
})()`;

/// A new profile from a preset (2026-11-29): *New from a preset…* opens the name form on the
/// first preset with its name filled in, a typed name is kept when the preset changes, *New
/// profile…* starts from the defaults, and OK asks `profile.create` with the preset's id.
const FROM_PRESET = `(async () => {
  const out = [], $ = (id) => document.getElementById(id);
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const sent = [];
  const send = WebSocket.prototype.send;
  WebSocket.prototype.send = function (text) {
    sent.push(JSON.parse(text));
    return send.call(this, text);
  };
  const row = $("profile-preset-row"), select = $("profile-preset"), name = $("profile-name");
  const button = $("profile-from-preset");
  if (!button) return ["the More menu has no New from a preset"];
  if (button.disabled) out.push("New from a preset is greyed with presets to offer");
  if (!button.title) out.push("New from a preset has no tooltip");
  button.click();
  await sleep(300);
  if (row.hidden || $("profile-name-form").hidden) out.push("the form is not open");
  const options = [...select.options];
  if (options.length < 2 || options[0].value !== "")
    out.push("Start from lists " + options.map((o) => o.textContent).join(", "));
  if (options.some((o) => !o.title)) out.push("a Start from option has no tooltip");
  const first = options[1], second = options[2];
  if (select.value !== first.value) out.push("the form opened on '" + select.value + "', not the first preset");
  if (name.value !== first.textContent) out.push("the name reads '" + name.value + "', not the preset's");
  if (!select.title.startsWith(first.title)) out.push("the list's tooltip is not the preset's description");
  select.value = second.value;
  select.dispatchEvent(new Event("change"));
  if (name.value !== second.textContent) out.push("the name did not follow the preset: '" + name.value + "'");
  name.value = "Mail from the truck";
  select.value = first.value;
  select.dispatchEvent(new Event("change"));
  if (name.value !== "Mail from the truck") out.push("a typed name was replaced by '" + name.value + "'");
  $("profile-name-ok").click();
  await sleep(500);
  const create = sent.find((r) => r.method === "profile.create");
  if (!create) out.push("OK sent no profile.create");
  else if (create.params.preset !== first.value || create.params.name !== "Mail from the truck")
    out.push("profile.create was asked " + JSON.stringify(create.params));
  if (!row.hidden) out.push("Start from stays open after OK");
  $("profile-new").click();
  await sleep(300);
  if (row.hidden) out.push("New profile has no Start from");
  if (select.value !== "") out.push("New profile starts from '" + select.value + "', not the defaults");
  if (name.value !== "") out.push("New profile's name reads '" + name.value + "'");
  $("profile-name-cancel").click();
  $("profile-save-as").click();
  await sleep(300);
  if (!row.hidden) out.push("Save as shows Start from");
  $("profile-name-cancel").click();
  WebSocket.prototype.send = send;
  return out;
})()`;

/// Debug mode's window when the modem goes (Barry's first start on a Mac, 2026-12-07: the
/// daemon answered once, went, and the window held every tab, its buttons answering only
/// "not connected to the modem"): it closes, no modal window is left over the panel, and it
/// asks again once the modem is back. The panel tries again 0.5, 1 and 2 s apart, so 5 s.
const DEBUG_LOST = `(async () => {
  const out = [], $ = (id) => document.getElementById(id);
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const dialog = $("debug-dialog");
  if (!dialog.open) return ["the debug window is not open before the modem goes"];
  window.__screens.modemGone();
  await sleep(500);
  if (dialog.open) out.push("the debug window stays open with the modem gone");
  if (document.querySelector("dialog:modal")) out.push("a modal window is left over the panel");
  if ($("strip-state").textContent.trim() !== "Not connected")
    out.push("the header reads '" + $("strip-state").textContent.trim() + "', not Not connected");
  window.__screens.modemBack();
  await sleep(5000);
  if (!dialog.open) out.push("the debug window does not ask again once the modem is back");
  return out;
})()`;

/// Problems found by an expression run in the page: each returns a list of sentences.
// the rules states of the TX warning (2027-01-01): a scan refused while the dial is legal,
// and the dial itself blocked
const SCAN_REFUSED = (r) => ({...r, limited: null,
  indicator: {...r.indicator, verdict: "legal"},
  refusal: {what: "scan", app: "RadioPost Gateway", dial_hz: 7102200, age_s: 42,
            summary: "TX BLOCKED: automatic station using a 2520 Hz emission outside the §97.221(b) segments"}});
const DIAL_BLOCKED = (r) => ({...r, limited: null, refusal: null,
  indicator: {...r.indicator, verdict: "blocked", summary: "TX BLOCKED: the radio is in LSB, not USB"}});
/// The page's check for a rules state: the badge's words (the short word in a small view that
/// needed it), the red banner's text, the header on one row with no chip cut and nothing past
/// the window's edge.
const RULES_PAGE = (word, short, banner) => `(async () => {
  const out = [], $ = (id) => document.getElementById(id), bar = document.querySelector("header.bar");
  await new Promise((r) => setTimeout(r, 1500));
  const badge = $("reg-badge-text"), shown = bar.classList.contains("sm-short-badge") ? badge.dataset.short : badge.textContent.trim();
  if (shown !== (bar.classList.contains("sm-short-badge") ? ${JSON.stringify(short)} : ${JSON.stringify(word)}))
    out.push("the badge reads '" + shown + "' (" + bar.className + ")");
  if (badge.dataset.full !== ${JSON.stringify(word)}) out.push("the badge's full word is '" + badge.dataset.full + "'");
  if ($("txoff-banner").hidden) out.push("the red banner is hidden");
  const text = $("txoff-banner-text").textContent;
  if (!${banner}.test(text)) out.push("the banner reads '" + text + "'");
  const past = [...bar.querySelectorAll("*")].filter((e) => e.offsetParent && e.getBoundingClientRect().right > innerWidth + 0.5);
  if (past.length) out.push("past the window's edge: " + past.map((e) => e.id || e.className).join(", "));
  const cut = [...bar.querySelectorAll(".chip-text")].filter((e) => e.offsetParent && e.scrollWidth > e.clientWidth + 1);
  if (cut.length) out.push("a chip is cut short: '" + cut.map((e) => e.textContent).join("', '") + "'");
  if (document.body.classList.contains("compact")) {
    const tops = [...bar.querySelectorAll(".brand, .head-right > *")].filter((e) => e.offsetParent)
      .map((e) => e.getBoundingClientRect().top);
    if (Math.max(...tops) - Math.min(...tops) > 2) out.push("the small header took more than one row (" + bar.className + ")");
  }
  return out;
})()`;

const CHECKS = [
  {
    scene: "setup-rules",
    what: "Setup step 1's rules (ADR-0167): the checked US file says who checked it, What this station may do follows the licence class, safe mode needs no class and shows no bands",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
      const us = [...$("reg-profile").options].find((o) => o.value === "us-fcc-part97");
      if (!us || us.textContent.includes("draft")) out.push("the checked US file is marked a draft: " + us?.textContent);
      if (![...$("reg-profile").options].some((o) => o.value === "safe")) out.push("Rules offers no safe mode");
      const box = $("reg-view");
      if (box.hidden) return out.concat(["What this station may do is hidden under the US file"]);
      if ($("reg-view-check").dataset.check !== "checked") out.push("the file's line is not marked checked");
      if (!$("reg-view-check").textContent.startsWith("Checked by KK4ODA")) out.push("the file's line says " + $("reg-view-check").textContent);
      for (const id of ["reg-view", "reg-view-check", "reg-view-automatic", "reg-view-third", "reg-view-bands", "reg-view-table"])
        if (!$(id).title && !$(id).closest("[title]")) out.push(id + " has no tooltip");
      const classes = [...$("reg-license").options].map((o) => o.value).filter(Boolean);
      if (classes.join() !== "extra,advanced,general,technician,novice") out.push("the classes are " + classes.join());
      if ($("reg-view-bands").hidden) out.push("the band table's fold is hidden under the US file");
      if ($("reg-view-bands").open) out.push("the band table starts open");
      if ($("reg-view-bands-summary").textContent !== "Band by band (" + $("reg-view-body").rows.length + " bands)") out.push("the fold's heading says " + $("reg-view-bands-summary").textContent);
      const rows = () => [...$("reg-view-body").rows].map((r) => r.cells[0].textContent);
      if (!rows().includes("20 m")) out.push("no 20 m row for a General: " + rows().join());
      $("reg-license").value = "technician";
      $("reg-license").dispatchEvent(new Event("change"));
      await sleep(400);
      if (rows().includes("20 m")) out.push("a Technician is shown 20 m");
      $("reg-profile").value = "safe";
      $("reg-profile").dispatchEvent(new Event("change"));
      await sleep(400);
      if (box.hidden) out.push("safe mode hides the box");
      else if (!$("reg-view-bands").hidden) out.push("safe mode shows a table of bands");
      if (!$("reg-view-automatic").textContent.includes("No automatic control")) out.push("safe mode says " + $("reg-view-automatic").textContent);
      $("reg-profile").value = "none";
      $("reg-profile").dispatchEvent(new Event("change"));
      await sleep(200);
      if (!box.hidden) out.push("None shows the box");
      return out;
    })()`,
  },
  {
    scene: "setup",
    what: "Setup step 2's + Add a radio and Other radios: the radios listed, and Add radio asks the shell for what the form says",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
      if ($("btn-radio-add").hidden) return ["+ Add a radio is hidden under the app"];
      if ($("btn-radio-add").closest(".step")?.dataset.step !== "2") out.push("+ Add a radio is not in step 2");
      const rows = [...document.querySelectorAll("#radios-rows tr")];
      if (rows.length !== 1) out.push(rows.length + " radios listed, not 1");
      else if (!rows[0].textContent.includes("FM (beta)")) out.push("the row reads " + rows[0].textContent);
      $("btn-radio-add").click();
      await sleep(100);
      if (!$("radio-dialog").open) return out.concat(["Add radio opens no window"]);
      for (const id of ["radio-name", "radio-air", "radio-call", "radio-in", "radio-out", "radio-keying", "radio-line"])
        if (!$(id).title) out.push(id + " has no tooltip");
      $("radio-dialog-go").click();
      await sleep(100);
      if ($("radio-dialog-error").hidden) out.push("a radio with no name is not refused in the window");
      $("radio-name").value = "TM-D710";
      $("radio-air").value = "fm";
      $("radio-call").value = "kk4oda-3";
      $("radio-dialog-go").click();
      await sleep(200);
      const asked = window.__screens.radioAsked ?? {};
      if (asked.name !== "TM-D710" || asked.air !== "fm" || asked.callsign !== "KK4ODA-3" || asked.keying !== "none")
        out.push("the shell was asked " + JSON.stringify(asked));
      if ($("radio-dialog").open) out.push("the window stays open after the radio was added");
      if (document.querySelectorAll("#radios-rows tr").length !== 2) out.push("the new radio is not listed");
      return out;
    })()`,
  },
  {
    scene: "setup",
    what: "Setup step 2's Air: FM hides Bandwidth and Radio mode, sets the rules to None and is saved as radio.air",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      if (!$("wz-air").title) out.push("Air has no tooltip");
      if ($("wz-air").closest(".step")?.dataset.step !== "2") out.push("Air is not in step 2");
      if ($("wz-air").value !== "hf") out.push("Air reads " + $("wz-air").value + " on an HF station");
      if ($("radio-bandwidth-row").hidden) out.push("Bandwidth is hidden on HF");
      if ($("brand-air")?.textContent !== "HF") out.push("the header names the air " + $("brand-air")?.textContent + " on an HF station");
      if (!$("brand-air")?.title) out.push("the header's air has no tooltip");
      if ($("brand-port")?.hidden) out.push("the header does not show the control port");
      if ($("brand-port")?.textContent !== "Port " + location.port) out.push("the header's port reads " + $("brand-port")?.textContent + ", the page is on " + location.port);
      if (!$("brand-port")?.title.includes("ws://127.0.0.1:" + location.port + "/v1")) out.push("the port's tooltip does not give RadioPost's address");
      $("wz-air").value = "fm";
      $("wz-air").dispatchEvent(new Event("change", { bubbles: true }));
      await new Promise((r) => setTimeout(r, 100));
      if (!$("radio-bandwidth-row").hidden) out.push("Bandwidth still shows on FM");
      if (!$("radio-mode-row").hidden) out.push("Radio mode still shows on FM");
      if ($("reg-profile").value !== "none") out.push("the rules read " + $("reg-profile").value + " on FM");
      if (!/: air[,.]/.test($("setup-unsaved").textContent)) out.push("Setup does not say the air is not saved: " + $("setup-unsaved").textContent);
      if ($("wz-air").closest(".step")?.dataset.unsaved !== "true") out.push("step 2 is not marked unsaved");
      $("btn-radio-add").click();
      if ($("radio-air").value !== "fm") out.push("Add a radio offers " + $("radio-air").value + " from an HF window");
      $("radio-dialog").close();
      return out;
    })()`,
  },
  {
    scene: "debug-mode",
    what: "debug mode's window lets go of the panel when the modem goes, and asks again when it is back",
    page: DEBUG_LOST,
  },
  {
    scene: "setup",
    what: "a new profile from a preset: the form, the name it offers, and what OK asks the modem",
    page: FROM_PRESET,
  },
  {
    scene: "varac",
    what: "Scans channels: greyed while External programs is off, and a tick is a change to save",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
      const on = $("host-enabled"), scans = $("host-scans");
      if (!scans) return ["Setup step 5 has no Scans channels box"];
      if (on.checked) out.push("the scene has External programs on");
      if (!scans.disabled) out.push("Scans channels is not greyed while External programs is off");
      if (!scans.title || !scans.closest("label").title) out.push("Scans channels has no tooltip");
      on.click();
      await sleep(300);
      if (scans.disabled) out.push("Scans channels stays greyed with External programs on");
      scans.click();
      await sleep(300);
      const note = $("setup-unsaved").textContent;
      if (!note.includes("scans channels")) out.push("the unsaved note reads '" + note + "'");
      return out;
    })()`,
  },
  {
    scene: "setup-external",
    what: "an external program's callsign and bandwidth: Aether's own greyed, what is in use beside them",
    page: `(() => {
      const out = [], $ = (id) => document.getElementById(id);
      const call = $("wz-call"), callNote = $("wz-call-note");
      if (!call.classList.contains("in-use-elsewhere")) out.push("the callsign is not greyed");
      if (call.value !== ${JSON.stringify(ME)})
        out.push("the callsign shows " + call.value + ", not Aether's own");
      if (!callNote.textContent.trim().startsWith(${JSON.stringify(`In use: ${EXTERNAL_CALL}`)}))
        out.push("the callsign's note reads '" + callNote.textContent.trim() + "'");
      const bw = $("radio-bandwidth"), bwNote = $("radio-bandwidth-note");
      if (!bw.classList.contains("in-use-elsewhere")) out.push("the bandwidth is not greyed");
      if (bw.value !== "500") out.push("the bandwidth shows " + bw.value + ", not Aether's own 500");
      if (bwNote.hidden || !bwNote.textContent.trim().startsWith("In use: 2300 Hz"))
        out.push("the bandwidth's note reads '" + bwNote.textContent.trim() + "'");
      if (!$("bw-chip").textContent.includes("External"))
        out.push("the header's chip reads '" + $("bw-chip").textContent.trim() + "'");
      return out;
    })()`,
  },
  {
    scene: "setup",
    what: "no external program: nothing greyed, the callsign's note says what it is for",
    page: `(() => {
      const out = [], $ = (id) => document.getElementById(id);
      if ($("wz-call").classList.contains("in-use-elsewhere")) out.push("the callsign is greyed");
      if ($("wz-call-note").textContent.trim() !== "(for Aether standalone use)")
        out.push("the callsign's note reads '" + $("wz-call-note").textContent.trim() + "'");
      if ($("radio-bandwidth").classList.contains("in-use-elsewhere"))
        out.push("the bandwidth is greyed");
      const note = $("radio-bandwidth-note");
      if (!note.hidden && note.textContent.trim()) out.push("the bandwidth has a note: " + note.textContent);
      return out;
    })()`,
  },
  {
    scene: "status",
    what: "a session both ways: the Mode tile's two rows and the speed chart's two lines",
    page: `(() => {
      const out = [], $ = (id) => document.getElementById(id);
      const labels = [...document.querySelectorAll("#mode-tile .mode-rows .dir")]
        .map((e) => e.textContent.trim());
      if (labels.join("|") !== "Sending|Receiving") out.push("the Mode tile's rows are " + labels.join(", "));
      for (const id of ["v-mode-send", "v-mode-recv"]) {
        if (!/^\\d+$/.test($(id).textContent.trim())) out.push(id + " reads '" + $(id).textContent + "'");
      }
      // the lines over the latest minutes: pixels near each way's state colour in the plot's
      // right quarter, clear of the legend's swatches (which sit top left, as high as the lines)
      const canvas = $("chart-speed");
      const ctx = canvas.getContext("2d");
      const {width, height} = canvas;
      const left = Math.round(width * 0.75);
      const pixels = ctx.getImageData(left, 0, width - left, height).data;
      const style = getComputedStyle(document.body);
      const rgb = (name) => {
        const probe = document.createElement("span");
        probe.style.color = style.getPropertyValue(name).trim();
        document.body.append(probe);
        const m = getComputedStyle(probe).color.match(/\\d+(\\.\\d+)?/g).map(Number);
        probe.remove();
        return m.slice(0, 3);
      };
      const near = ([r, g, b]) => {
        let n = 0;
        for (let i = 0; i < pixels.length; i += 4) {
          if (pixels[i + 3] > 100 && Math.abs(pixels[i] - r) < 40 && Math.abs(pixels[i + 1] - g) < 40
              && Math.abs(pixels[i + 2] - b) < 40) n++;
        }
        return n;
      };
      const tx = near(rgb("--status-tx")), rx = near(rgb("--status-rx"));
      if (tx < 100) out.push("the 'sending at' line has " + tx + " pixels in the plot");
      if (rx < 100) out.push("the 'receiving at' line has " + rx + " pixels in the plot");
      return out;
    })()`,
  },
  {
    scene: "status",
    what: "a session with nothing moving: Sending's next rung in the tile's numerals, no state colour, the header's rung shown; a dash and no header rung after it",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      const look = (id) => {
        const c = getComputedStyle($(id));
        return [c.fontFamily, c.fontWeight, c.fontSize, c.fontStyle, c.fontVariantNumeric, c.color].join(" | ");
      };
      const sending = look("v-mode-send");
      window.__screens.metrics({sending_rung: null, receiving_rung: null, mode: 3});
      await new Promise((done) => setTimeout(done, 300));
      const cell = $("v-mode-send"), name = $("v-mode-send-name");
      if (cell.textContent.trim() !== "3") out.push("in a session, Sending reads '" + cell.textContent + "', not the rung alone");
      if (!name.textContent.startsWith("next · ")) out.push("its name reads '" + name.textContent + "'");
      if (look("v-mode-send") !== sending)
        out.push("the next rung is drawn '" + look("v-mode-send") + "', the sending rung '" + sending + "'");
      const style = getComputedStyle(document.body);
      const probe = document.createElement("span");
      document.body.append(probe);
      const colours = ["--status-tx", "--status-rx", "--status-busy", "--status-warning", "--status-error", "--status-link"]
        .map((t) => style.getPropertyValue(t).trim()).filter(Boolean).map((v) => {
          probe.style.color = v;
          return getComputedStyle(probe).color;
        });
      probe.remove();
      for (const id of ["v-mode-send", "v-mode-send-name"]) {
        if (colours.includes(getComputedStyle($(id)).color)) out.push(id + " is drawn in a state colour");
      }
      const rung = $("strip-rung");
      if (rung.hidden || getComputedStyle(rung).display === "none")
        out.push("in a session, the header's rung is hidden");
      window.__screens.metrics({link: null});
      await new Promise((done) => setTimeout(done, 300));
      if (!rung.hidden || getComputedStyle(rung).display !== "none")
        out.push("after the session, the header's rung reads '" + rung.textContent + "'");
      if (cell.textContent.trim() !== "—") out.push("after the session, Sending reads '" + cell.textContent + "'");
      if (name.textContent) out.push("after the session, its name reads '" + name.textContent + "'");
      return out;
    })()`,
  },
  {
    scene: "status",
    with: {storage: {"aether.theme": "light"}},
    what: "the light theme, a session with nothing moving: Sending's next rung in the tile's numerals, no state colour, the header's rung shown; a dash and no header rung after it",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      const look = (id) => {
        const c = getComputedStyle($(id));
        return [c.fontFamily, c.fontWeight, c.fontSize, c.fontStyle, c.fontVariantNumeric, c.color].join(" | ");
      };
      const sending = look("v-mode-send");
      window.__screens.metrics({sending_rung: null, receiving_rung: null, mode: 3});
      await new Promise((done) => setTimeout(done, 300));
      const cell = $("v-mode-send"), name = $("v-mode-send-name");
      if (cell.textContent.trim() !== "3") out.push("in a session, Sending reads '" + cell.textContent + "', not the rung alone");
      if (!name.textContent.startsWith("next · ")) out.push("its name reads '" + name.textContent + "'");
      if (look("v-mode-send") !== sending)
        out.push("the next rung is drawn '" + look("v-mode-send") + "', the sending rung '" + sending + "'");
      const style = getComputedStyle(document.body);
      const probe = document.createElement("span");
      document.body.append(probe);
      const colours = ["--status-tx", "--status-rx", "--status-busy", "--status-warning", "--status-error", "--status-link"]
        .map((t) => style.getPropertyValue(t).trim()).filter(Boolean).map((v) => {
          probe.style.color = v;
          return getComputedStyle(probe).color;
        });
      probe.remove();
      for (const id of ["v-mode-send", "v-mode-send-name"]) {
        if (colours.includes(getComputedStyle($(id)).color)) out.push(id + " is drawn in a state colour");
      }
      const rung = $("strip-rung");
      if (rung.hidden || getComputedStyle(rung).display === "none")
        out.push("in a session, the header's rung is hidden");
      window.__screens.metrics({link: null});
      await new Promise((done) => setTimeout(done, 300));
      if (!rung.hidden || getComputedStyle(rung).display !== "none")
        out.push("after the session, the header's rung reads '" + rung.textContent + "'");
      if (cell.textContent.trim() !== "—") out.push("after the session, Sending reads '" + cell.textContent + "'");
      if (name.textContent) out.push("after the session, its name reads '" + name.textContent + "'");
      return out;
    })()`,
  },
  {
    scene: "answering",
    what: "the other station only answering: Receiving says Control and the family, no dash, no line",
    page: `(() => {
      const out = [], $ = (id) => document.getElementById(id);
      if (!/^\\d+$/.test($("v-mode-send").textContent.trim()))
        out.push("Sending reads '" + $("v-mode-send").textContent + "'");
      if ($("v-mode-recv").textContent.trim() !== "Control")
        out.push("Receiving reads '" + $("v-mode-recv").textContent + "', not Control");
      if ($("v-mode-recv-name").textContent.trim() !== "tone floor")
        out.push("Receiving's family reads '" + $("v-mode-recv-name").textContent + "'");
      if (!$("mode-tile").title.includes("control frames only"))
        out.push("the tile's tooltip does not say control frames only");
      return out;
    })()`,
  },
  {
    scene: "banners",
    what: "idle after a held DISCONNECT: the banner with its two buttons, and no next rung outside a session",
    page: `(() => {
      const out = [], $ = (id) => document.getElementById(id);
      const held = $("held-banner");
      if (held.hidden) out.push("the held banner is hidden");
      if (!held.textContent.includes("inactivity timeout")) out.push("the held banner reads '" + held.textContent.trim() + "'");
      for (const [id, word] of [["btn-held-disconnect", "Disconnect"], ["btn-held-abort", "Abort"]]) {
        const button = $(id);
        if (!button || button.textContent.trim() !== word) out.push("no " + word + " button in it");
      }
      if ($("v-mode-send").textContent.trim() !== "—")
        out.push("idle, Sending reads '" + $("v-mode-send").textContent + "'");
      return out;
    })()`,
  },
  {
    scene: "compact-held",
    // a window shorter than its content, as an operator's own Compact can be once a banner
    // comes: the header kept whole, the banner under it
    define: {held: true, storage: {"aether.view": "compact"}, view: "compact"},
    squeeze: 200,
    what: "Compact during a held DISCONNECT: the banner shows, its × hides it, a new one shows again",
    page: HELD_COMPACT,
  },
  {
    scene: "mini-held",
    define: {held: true, storage: {"aether.view": "mini"}, view: "mini"},
    what: "Mini during a held DISCONNECT: the banner shows over the readings, the header whole",
    page: HELD_COMPACT,
  },
  {
    // KK4ODA-1, 2026-11-26: RadioPost Gateway's claim and two connections from the RadioPost
    // client, whose sentence the tooltip said twice
    scene: "two connections from one program",
    define: {
      timeline: "idle",
      claims: [{id: 5, app: "radiopost-gateway 0.1.0-beta.40", kind: "control",
                callsigns: ["KK4ODA-1"], listening: true, since_ms: Date.now() - 600_000}],
      programs: [
        {id: 3, app: "RadioPost client 0.1.0-beta.40", kind: "control", since_ms: Date.now() - 900_000},
        {id: 6, app: "RadioPost client 0.1.0-beta.40", kind: "control", since_ms: Date.now() - 300_000},
      ],
    },
    what: "a program on two connections: the header's tooltip says it once, with the count",
    page: `(async () => {
      const out = [], chip = document.getElementById("apps-chip");
      await new Promise((r) => setTimeout(r, 1500));
      const said = chip.title;
      const sentence = "RadioPost client 0.1.0-beta.40 is using the station and answers for no callsign of its own now";
      const times = said.split(sentence).length - 1;
      if (times !== 1) out.push("the client's sentence is said " + times + " times: '" + said + "'");
      if (!said.includes(sentence + " (2 connections)")) out.push("the count is not said: '" + said + "'");
      if (!said.includes("radiopost-gateway 0.1.0-beta.40 answers calls to KK4ODA-1")) out.push("the gateway is not named: '" + said + "'");
      if ((chip.textContent.match(/✓ RadioPost/g) || []).length !== 1) out.push("the chip names the client other than once: '" + chip.textContent + "'");
      return out;
    })()`,
  },
  {
    // ADR-0161: K2MO's call to KK4ODA-1 on 2026-12-18 was answered while the RadioPost client
    // called out and no gateway ran; the chip read "✓ RadioPost client" and said nothing of
    // the gateway's callsign. The chip names the callsign a listening program answers, and
    // says when the station's own is answered by nothing
    scene: "the station's own callsign not answered",
    define: {
      timeline: "idle",
      claims: [{id: 7, app: "RadioPost client 0.1.0-beta.69", kind: "control",
                callsigns: ["KK4ODA"], listening: false, since_ms: Date.now() - 60_000}],
      programs: [],
      notAnswering: "RadioPost client 0.1.0-beta.69 answers for this station while it runs, as KK4ODA",
    },
    what: "the header's chip says the station's own callsign is not answered, beside the client",
    page: `(async () => {
      const out = [], chip = document.getElementById("apps-chip");
      await new Promise((r) => setTimeout(r, 1500));
      const text = chip.textContent;
      if (!text.includes("✓ RadioPost")) out.push("the client is not named: '" + text + "'");
      const own = [...chip.querySelectorAll(".app-unanswered")].map((e) => e.textContent);
      if (own.length !== 1 || !/ unanswered$/.test(own[0])) out.push("the own callsign's part is " + JSON.stringify(own));
      if (!chip.title.includes(" are not answered: RadioPost client")) out.push("the tooltip does not say why: '" + chip.title + "'");
      return out;
    })()`,
  },
  {
    // the header at a mid-size window (KK4ODA, 2026-12-31): nothing past the edge, every box
    // one height, the Modem lamp green while the modem is connected
    scene: "the header in a session at 1100 px",
    define: {
      width: 1100,
      claims: [{id: 5, app: "radiopost-gateway 0.1.0-beta.98", kind: "control",
                callsigns: ["KK4ODA-1"], listening: true, since_ms: Date.now() - 600_000},
               {id: 6, app: "RadioPost client 0.1.0-beta.91", kind: "control",
                callsigns: ["KK4ODA"], listening: true, since_ms: Date.now() - 600_000}],
    },
    what: "the header fits a 1100 px window, its boxes are one height and Modem is green",
    page: `(async () => {
      const out = [];
      await new Promise((r) => setTimeout(r, 1500));
      const past = [...document.querySelectorAll("header.bar *")]
        .filter((e) => e.offsetParent && e.getBoundingClientRect().right > innerWidth + 0.5);
      if (past.length) out.push("past the window's edge: " + past.map((e) => e.id || e.className).join(", "));
      const heights = ["brand-port", "strip", "reg-badge", "apps-chip", "view-switch", "btn-theme"]
        .map((id) => document.getElementById(id)).filter((e) => e && e.offsetParent)
        .map((e) => Math.round(e.getBoundingClientRect().height));
      if (new Set(heights).size !== 1) out.push("the boxes' heights are " + heights.join(", "));
      const cut = [...document.querySelectorAll("header.bar .chip-text")].filter((e) => e.offsetParent && e.scrollWidth > e.clientWidth + 1);
      if (cut.length) out.push("a chip is cut short: '" + cut.map((e) => e.textContent).join("', '") + "'");
      const lamp = document.getElementById("lamp-link"), root = getComputedStyle(document.documentElement);
      if (!lamp.classList.contains("on")) out.push("the Modem lamp is not lit");
      else if (getComputedStyle(lamp).getPropertyValue("--lit").trim() !== root.getPropertyValue("--status-rx").trim())
        out.push("the Modem lamp is lit " + getComputedStyle(lamp).getPropertyValue("--lit"));
      return out;
    })()`,
  },
  {
    // idle at about the width of KK4ODA's own window: the dial stays while there is room
    scene: "the header idle at 1114 px",
    define: {
      width: 1114, timeline: "idle", programs: [],
      claims: [{id: 5, app: "radiopost-gateway 0.1.0-beta.98", kind: "control",
                callsigns: ["KK4ODA-1"], listening: true, since_ms: Date.now() - 600_000}],
    },
    what: "idle at 1114 px with the gateway listening: one row, the dial shown, the chip whole",
    page: `(async () => {
      const out = [], bar = document.querySelector("header.bar");
      await new Promise((r) => setTimeout(r, 1500));
      if (bar.classList.contains("two-rows")) out.push("the header took two rows");
      if (!document.getElementById("dial").offsetParent) out.push("the dial is hidden: " + bar.className);
      const chip = document.querySelector("#apps-chip .chip-text");
      if (chip.scrollWidth > chip.clientWidth + 1) out.push("the chip is cut short: '" + chip.textContent + "'");
      return out;
    })()`,
  },
  {
    // KK4ODA-1, 2026-12-31: the rules refused RadioPost Gateway's scan of 7.1022 MHz three
    // times and the header stayed green. A refused scan leaves the radio on its dial, which
    // still transmits, so the badge says Scan refused, not TX disabled
    scene: "a scan the rules refused",
    define: {width: 1100, rules: SCAN_REFUSED},
    what: "Scan refused in the badge and a red banner that says the dial still transmits",
    page: RULES_PAGE("Scan refused", "Refused", /^Scan refused by the rules check: RadioPost Gateway asked to scan 7\.1022 MHz: .* still transmits on the radio's dial, 7\.101 MHz\.$/),
  },
  {
    scene: "the dial blocked by the rules",
    define: {width: 1114, timeline: "idle", rules: DIAL_BLOCKED},
    what: "TX disabled in solid red and a banner naming the rule",
    page: RULES_PAGE("TX disabled", "TX off", /^Modem TX disabled by the rules check: the radio is in LSB, not USB$/),
  },
  {
    scene: "a refused scan in Compact",
    define: {timeline: "idle", rules: SCAN_REFUSED, storage: {"aether.view": "compact"}, view: "compact"},
    what: "Compact keeps the header on one row with every chip whole and the banner shown",
    page: RULES_PAGE("Scan refused", "Refused", /^Scan refused by the rules check/),
  },
  {
    scene: "the dial blocked in Mini",
    define: {timeline: "idle", rules: DIAL_BLOCKED, storage: {"aether.view": "mini"}, view: "mini"},
    what: "Mini keeps the header on one row, the badge in its short word, the banner shown",
    page: RULES_PAGE("TX disabled", "TX off", /^Modem TX disabled by the rules check/),
  },
  {
    scene: "TX limited",
    define: {width: 1280, timeline: "idle", rules: (r) => ({...r, refusal: null,
      indicator: {...r.indicator, verdict: "warning",
        summary: "FCC: rungs 0–5 only here: automatic station using a 2520 Hz emission outside the §97.221(b) segments"},
      limited: {rung: 5, name: "tone100-153"}})},
    what: "TX limited in amber, no red banner",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      await new Promise((r) => setTimeout(r, 1500));
      if ($("reg-badge-text").textContent.trim() !== "TX limited") out.push("the badge reads '" + $("reg-badge-text").textContent + "'");
      if ($("reg-badge").dataset.verdict !== "limited") out.push("the badge's verdict is " + $("reg-badge").dataset.verdict);
      if (!$("txoff-banner").hidden) out.push("the red banner shows for a limit");
      return out;
    })()`,
  },
  {
    // a listening program: the chip names the callsign it answers to (ADR-0161)
    scene: "a listening program names its callsign",
    define: {
      timeline: "idle",
      claims: [{id: 5, app: "radiopost-gateway 0.1.0-beta.69", kind: "control",
                callsigns: ["KK4ODA-1"], listening: true, since_ms: Date.now() - 600_000}],
      programs: [],
    },
    what: "the gateway's part of the chip says which callsign it answers",
    page: `(async () => {
      const out = [], chip = document.getElementById("apps-chip");
      await new Promise((r) => setTimeout(r, 1500));
      if (!chip.textContent.includes("✓ Gateway KK4ODA-1")) out.push("the chip reads '" + chip.textContent + "'");
      if (chip.querySelector(".app-unanswered")) out.push("an own callsign is said not answered while the gateway holds it");
      return out;
    })()`,
  },
  {
    // Aether Chat, step 1 (ADR-0157): the docked Send box writes through chat.send and marks
    // what became of the message; a message received shows once, from its chat event, and
    // the raw bytes chat took are not shown again
    scene: "a chat message",
    define: {after: [`document.getElementById("tab-session").click()`]},
    what: "the Send box goes through Aether Chat, marks ✓✓ once received, and shows a chat message once",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
      const sent = [];
      const send = WebSocket.prototype.send;
      WebSocket.prototype.send = function (text) {
        sent.push(JSON.parse(text));
        return send.call(this, text);
      };
      await sleep(1500);
      $("outgoing").value = "Net check-in, all well here";
      $("btn-send").click();
      await sleep(500);
      WebSocket.prototype.send = send;
      const asked = sent.find((r) => r.method === "chat.send");
      if (!asked) return ["Send asked no chat.send: " + sent.map((r) => r.method).join(", ")];
      if (sent.some((r) => r.method === "send")) out.push("Send still asked a raw send");
      if (asked.params.text !== "Net check-in, all well here") out.push("chat.send was asked " + JSON.stringify(asked.params));
      const to = asked.params.to;
      if (!to) out.push("chat.send named no station");
      const last = () => $("sent-log").lastElementChild;
      if (last()?.querySelector(".tx-mark")?.textContent !== "…") out.push("a message on its way is marked '" + last()?.querySelector(".tx-mark")?.textContent + "'");
      window.__screens.push("chat", {callsign: to, dir: "out", id: 1, counter: 1,
        text: "Net check-in, all well here", state: "received", via: "records"});
      await sleep(300);
      if (last()?.querySelector(".tx-mark")?.textContent !== "✓✓") out.push("a received message is marked '" + last()?.querySelector(".tx-mark")?.textContent + "'");
      if (!last()?.title.includes("chat has it")) out.push("its tooltip reads '" + last()?.title + "'");
      const before = $("incoming").children.length;
      window.__screens.push("data", {data: btoa("raw bytes chat took"), chat: true});
      window.__screens.push("chat", {callsign: to, dir: "in", id: 1, counter: 7,
        text: "Copy, thanks", at_ms: Date.now(), state: "received", via: "records"});
      await sleep(300);
      const lines = [...$("incoming").children].slice(before).map((l) => l.querySelector(".rx-text")?.textContent);
      if (lines.length !== 1 || lines[0] !== "Copy, thanks") out.push("the Received pane gained " + JSON.stringify(lines));
      return out;
    })()`,
  },
  {
    // KK4ODA, 2026-11-28: the header's "2300 Hz" read as the beacon's width; the beacon itself
    // goes on the tone floor's rung 0, 400 Hz wide, and says so beside the button
    scene: "a beacon just sent",
    define: {timeline: "idle",
             after: [`document.getElementById("tab-session").click()`]},
    what: "a beacon sent: beside the Beacon button for a while, its rung and width",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
      const note = $("beacon-sent");
      if (!note) return ["no note beside the Beacon button"];
      await sleep(6000);
      if (!note.hidden) out.push("the note shows a beacon sent before the page opened");
      window.__screens.beaconSent = Date.now();
      await sleep(6000);
      if (note.hidden) return out.concat(["the note does not show the beacon just sent"]);
      if (note.textContent !== "Beacon sent · rung 0 · 400 Hz") out.push("the note reads '" + note.textContent + "'");
      if (!note.title.includes("tone-24")) out.push("its tooltip does not name the kind: '" + note.title + "'");
      const box = note.getBoundingClientRect(), button = $("btn-beacon").getBoundingClientRect();
      if (box.left < button.right) out.push("the note is not to the right of the Beacon button");
      if (box.right > innerWidth || box.width === 0) out.push("the note is not on screen");
      if (Math.abs((box.top + box.bottom) / 2 - (button.top + button.bottom) / 2) > 8)
        out.push("the note is not on the Beacon button's row");
      if (!$("beacon-note").textContent.includes("rung 0 · 400 Hz")) out.push("the beacon line reads '" + $("beacon-note").textContent + "'");
      await sleep(15000);
      if (!note.hidden) out.push("the note is still there 15 s later");
      return out;
    })()`,
  },
  {
    // 2026-12-21: Report a problem shows what the issue carries, editable, and opens GitHub's
    // bug form filled in from it; the log's lines go only when ticked, without email addresses
    scene: "report",
    what: "Report a problem: the station's facts and the Log tab's last lines, then a filled-in GitHub form",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
      const dialog = $("report-dialog");
      if (!dialog.open) return ["Report a problem did not open its window"];
      await sleep(1500);
      const facts = $("report-station").value;
      for (const want of ["Aether: ", "Computer: Windows x86_64", "Keying: ", "Sound card: "])
        if (!facts.includes(want)) out.push("the station box has no '" + want + "' line: " + JSON.stringify(facts));
      if ($("report-log-block").hidden) out.push("a bug report offers no log lines");
      const opened = [];
      window.__TAURI__ = undefined;
      window.open = (url) => { opened.push(url); return {}; };
      const pane = $("log"), line = document.createElement("div");
      line.className = "log-entry";
      line.innerHTML = '<span>12:00</span><span>share</span><span>files for kk4oda@example.org in /home/Facundo/aether</span>';
      pane.append(line);
      $("report-dialog-go").click();
      await sleep(300);
      if (opened.length !== 1) return out.concat(["Open on GitHub opened " + opened.length + " links"]);
      const url = new URL(opened[0]);
      if (url.origin + url.pathname !== "https://github.com/KK4ODA/aether-hf/issues/new") out.push("it opened " + url.origin + url.pathname);
      if (url.searchParams.get("template") !== "bug_report.yml") out.push("the template is " + url.searchParams.get("template"));
      if (!url.searchParams.get("version")) out.push("no version in the link");
      if (!(url.searchParams.get("os") ?? "").startsWith("Windows")) out.push("the computer reads " + url.searchParams.get("os"));
      if (!(url.searchParams.get("radio") ?? "").includes("Keying:")) out.push("the radio field lacks the keying");
      const logs = url.searchParams.get("logs") ?? "";
      if (!logs.includes("<email>") || logs.includes("example.org")) out.push("an email address went into the log: " + logs.slice(-120));
      if (logs.includes("Facundo")) out.push("the user's folder name went into the log");
      if (opened[0].length > 7600) out.push("the link is " + opened[0].length + " characters");
      if (dialog.open) out.push("the window stayed open after GitHub opened");
      $("btn-suggest").click();
      await sleep(1500);
      if ($("report-dialog-title").textContent !== "Suggest a feature") out.push("Suggest a feature is titled " + $("report-dialog-title").textContent);
      if (!$("report-log-block").hidden) out.push("a feature request offers the log");
      $("report-dialog-go").click();
      await sleep(300);
      const feature = new URL(opened[1] ?? "https://x/");
      if (feature.searchParams.get("template") !== "feature_request.yml") out.push("the feature link's template is " + feature.searchParams.get("template"));
      if (feature.searchParams.get("logs")) out.push("the feature link carries log lines");
      return out;
    })()`,
  },
  {
    // a scene of the check's own, not a screenshot (ADR-0137)
    scene: "sound card in another port",
    define: {timeline: "idle", audioCard: {
      fault: null, description: "in Microphone (2- USB Audio CODEC) (1 ch), out Speakers (2- USB Audio CODEC) (2 ch), 48000 Hz",
      input: "Microphone (2- USB Audio CODEC)", output: "Speakers (2- USB Audio CODEC)", tries: 0,
      moved: [
        {direction: "input", configured: "Microphone (USB Audio CODEC)", found: "Microphone (2- USB Audio CODEC)"},
        {direction: "output", configured: "Speakers (USB Audio CODEC)", found: "Speakers (2- USB Audio CODEC)"},
      ]}},
    what: "a codec found under Windows' new number: the banner names it, with Keep",
    page: `(() => {
      const out = [], $ = (id) => document.getElementById(id);
      const banner = $("audio-moved-banner");
      if (banner.hidden) out.push("the banner is hidden");
      const text = $("audio-moved-text").textContent;
      if (!text.includes("Speakers (2- USB Audio CODEC) in place of Speakers (USB Audio CODEC)"))
        out.push("the banner reads '" + text + "'");
      if ($("btn-audio-keep").textContent.trim() !== "Keep") out.push("no Keep button");
      if (!$("btn-audio-moved-dismiss")) out.push("no × to put it away");
      if (!$("btn-audio-keep").title) out.push("Keep has no tooltip");
      if (!$("fault-banner").hidden) out.push("a fault is shown with the card open");
      if (!$("mode-banner").hidden) out.push("the mode banner shows with the radio in DATA-U");
      return out;
    })()`,
  },
  {
    // Phase E, 2026-12-13: on FM the slider is a ceiling, and the stations asked above it
    scene: "FM asks above Max drive",
    define: {timeline: "idle",
             drive: {drive_db: -15, running_db: -16.5, calibrated: true, asks_db: -10}},
    what: "the FM air: the slider is Max drive, Running at shows the level, the far station's wish is amber, and Use this level moves the slider only when pressed",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
      if ($("tx-level-label").textContent !== "Max drive")
        out.push("the slider is labelled '" + $("tx-level-label").textContent + "'");
      if ($("fm-running-row").hidden || $("fm-running").textContent !== "−16.5 dB")
        out.push("Running at reads '" + $("fm-running").textContent + "'");
      const asks = $("fm-asks");
      if ($("fm-asks-row").hidden || !asks.classList.contains("warn") || !asks.textContent.includes("−10.0 dB"))
        out.push("the hint reads '" + asks.textContent + "'");
      const before = $("tx-level").value;
      await sleep(3000);
      if ($("tx-level").value !== before) out.push("the slider moved without a press");
      const use = $("btn-use-level");
      if (use.disabled || !use.title) out.push("Use this level is disabled or has no tooltip");
      use.click();
      await sleep(500);
      if ($("tx-level").value !== "-8") out.push("Use this level set the slider to " + $("tx-level").value);
      return out;
    })()`,
  },
  {
    // ADR-0143: KK4ODA-2's TS-480HX at 200 W with 65 W in Setup, 2026-11-28
    scene: "power above Setup's",
    define: {timeline: "idle", power: {radio_w: 200, setup_w: 65, over: true}},
    what: "the radio set above Setup's power: the banner says both, and its × keeps it away",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
      const banner = $("power-banner"), x = $("btn-power-dismiss");
      if (banner.hidden) out.push("the power banner is hidden");
      const text = $("power-banner-text").textContent;
      if (!text.includes("set to 200 W, more than the 65 W in Setup step 1"))
        out.push("the power banner reads '" + text + "'");
      if (!banner.title || !x.title || x.getAttribute("aria-label") !== "Dismiss")
        out.push("the banner or its × has no tooltip or name");
      x.click();
      await sleep(6000);
      if (!banner.hidden) out.push("the power banner came back after its × for the same powers");
      if (!$("fault-banner").hidden) out.push("a fault is shown for a power warning");
      return out;
    })()`,
  },
  {
    // P10-7: Windows put a USB codec back to 100 after an update
    scene: "a sound-card volume Windows changed",
    define: {timeline: "idle", levelsChanged: [{
      side: "playback", device: "Speakers (USB Audio CODEC)", by_db: 18.6, kept_at_ms: 1766000000000,
      was: {scalar: 0.3, db: -18.6, muted: false}, now: {scalar: 1.0, db: 0.0, muted: false},
      why: "after the session with WD5EMA"}]},
    what: "a volume that moved since the last good session: the banner says both, and Put back answers it",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
      const banner = $("levels-banner");
      if (banner.hidden) out.push("the levels banner is hidden");
      const text = $("levels-banner-text").textContent;
      if (!text.includes("Speakers (USB Audio CODEC) is 100 (+18.6 dB); it was 30 after the session with WD5EMA"))
        out.push("the levels banner reads '" + text + "'");
      for (const id of ["btn-levels-restore", "btn-levels-keep", "btn-levels-dismiss"])
        if (!$(id).title) out.push(id + " has no tooltip");
      $("btn-levels-restore").click();
      await sleep(1500);
      if (!banner.hidden) out.push("the levels banner stayed after Put back");
      return out;
    })()`,
  },
  {
    // P10-8: the three FM radios measured in Phase A
    scene: "a radio preset picked",
    define: {timeline: "idle"},
    what: "an FM radio picked in Setup step 2: the slider and Windows' volume are set, and the note says so with the radio's own settings",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
      const air = $("wz-air");
      if (!$("radio-preset-row").hidden) out.push("the Radio row shows on HF");
      air.value = "fm";
      air.dispatchEvent(new Event("change"));
      if ($("radio-preset-row").hidden) out.push("the Radio row is hidden on FM");
      const pick = $("wz-radio");
      if (!pick.title) out.push("the Radio list has no tooltip");
      if (pick.options.length !== 4) out.push("the Radio list has " + pick.options.length + " entries");
      pick.value = "ic-9700";
      pick.dispatchEvent(new Event("change"));
      await sleep(1500);
      if ($("tx-level").value !== "-22") out.push("the slider is at " + $("tx-level").value);
      const note = $("wz-radio-note").textContent;
      if (!note.includes("volume for") || !note.includes("30 %") || !note.includes("FM-D"))
        out.push("the note reads '" + note + "'");
      return out;
    })()`,
  },
  {
    // ADR-0138 §9: K5DAT's linbpq stepped between 500 and 2300 Hz channels with Scans channels
    // off, 2026-12-08
    scene: "a program scanning with Scans channels off",
    define: {timeline: "idle", stepsChannels: {id: 3, app: "linbpq", since_ms: 1765232043000}},
    what: "an external program stepping channels with Scans channels off: the banner names it, its × keeps it away, and Turn it on saves the setting with nothing left unsaved",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
      const banner = $("scans-banner"), x = $("btn-scans-dismiss"), on = $("btn-scans-on");
      if (banner.hidden) out.push("the scans banner is hidden");
      const text = $("scans-banner-text").textContent;
      if (!text.includes("linbpq steps the radio between channels, and Scans channels is off"))
        out.push("the scans banner reads '" + text + "'");
      if (!banner.title || !x.title || !on.title || x.getAttribute("aria-label") !== "Dismiss")
        out.push("the banner, its button or its × has no tooltip or name");
      if ($("host-scans").checked) out.push("Scans channels starts ticked");
      x.click();
      await sleep(6000);
      if (!banner.hidden) out.push("the scans banner came back after its × for the same program");
      localStorage.removeItem("aether.scansDismissed");
      await sleep(6000);
      if (banner.hidden) out.push("the scans banner did not come back once its × was forgotten");
      on.click();
      await sleep(6000);
      if (!banner.hidden) out.push("the scans banner stays after Turn it on");
      if (!$("host-scans").checked) out.push("Setup's Scans channels is not ticked after Turn it on");
      if ($("tab-setup").dataset.unsaved === "true") out.push("Setup shows Scans channels as unsaved");
      return out;
    })()`,
  },
  {
    // hiperiondev, issue #73: on a high-DPI screen the panel is very small. Setup's Interface
    // size zooms the shell's webview at once, keeps the choice, answers Ctrl + − 0 as a browser
    // does, and is no setting to save
    scene: "setup",
    what: "Setup step 5's Interface size: the webview's zoom, kept, with Ctrl + − 0, nothing to save",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
      await sleep(2000);
      const select = $("ui-zoom");
      if (!select || $("zoom-row").hidden) return ["Setup shows no Interface size under the shell"];
      if (select.value !== "1") out.push("it opened at " + select.value + ", not 100 %");
      if (!select.title.includes("Ctrl")) out.push("its tooltip does not name the keys");
      select.value = "1.5";
      select.dispatchEvent(new Event("change"));
      await sleep(300);
      if (window.__screens.zoom !== 1.5) out.push("the webview was asked " + window.__screens.zoom + ", not 1.5");
      if (localStorage.getItem("aether.zoom") !== "1.5") out.push("the choice was not kept");
      const key = (k) => document.dispatchEvent(new KeyboardEvent("keydown", {key: k, ctrlKey: true, bubbles: true}));
      key("=");
      await sleep(100);
      if (window.__screens.zoom !== 1.75 || select.value !== "1.75") out.push("Ctrl + gave " + window.__screens.zoom + ", the list " + select.value);
      key("-"); key("-");
      await sleep(100);
      if (window.__screens.zoom !== 1.25) out.push("Ctrl − twice gave " + window.__screens.zoom);
      key("0");
      await sleep(100);
      if (window.__screens.zoom !== 1 || select.value !== "1") out.push("Ctrl 0 gave " + window.__screens.zoom);
      await sleep(500);
      if ($("tab-setup").dataset.unsaved === "true") out.push("the size counted as an unsaved Setup change");
      localStorage.removeItem("aether.zoom");
      return out;
    })()`,
  },
  {
    scene: "setup",
    what: "on the HF air, which sends no packet, Setup step 5 hides Packet format",
    page: `(async () => {
      await new Promise((r) => setTimeout(r, 3000));
      const out = [];
      if (!document.getElementById("kiss-packet-row").hidden) out.push("Packet format shows on the HF air");
      if (!document.getElementById("agw-row").hidden) out.push("AGW programs shows on the HF air");
      return out;
    })()`,
  },
  {
    // ADR-0125 stage P-b: the FM air sends a KISS program's frames as packet, FX.25 unless set
    scene: "the FM air's packet format",
    define: {timeline: "idle", packetFormat: "fx25"},
    what: "on the FM air Setup step 5 shows Packet format, set from the configuration, with its three choices",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
      await sleep(3000);
      const row = $("kiss-packet-row"), pick = $("kiss-packet");
      if (row.hidden) out.push("Packet format is hidden on the FM air");
      if (pick.value !== "fx25") out.push("Packet format starts at '" + pick.value + "', not FX.25");
      if (!pick.title || !row.querySelector("label").title) out.push("Packet format has no tooltip");
      if ([...pick.options].map((o) => o.value).join() !== "fx25,hdlc,il2p")
        out.push("Packet format offers " + [...pick.options].map((o) => o.value).join());
      // the AGW port (ADR-0125 §8): shown, off, at AGWPE's 8000, with its state
      if ($("agw-row").hidden) out.push("AGW programs is hidden on the FM air");
      if ($("agw-enabled").checked) out.push("AGW programs starts ticked");
      if ($("agw-port").value !== "8000") out.push("the AGW port reads " + $("agw-port").value);
      if ($("agw-state").textContent !== "off") out.push("the AGW port's state reads '" + $("agw-state").textContent + "'");
      if (!$("agw-enabled").title || !$("agw-port").title) out.push("the AGW row has no tooltip");
      return out;
    })()`,
  },
  {
    scene: "radio moved during a call",
    define: {timeline: "idle", dialMoved: {from_hz: 3590000, to_hz: 7101300, during: "call", remote: "KK4ODA-1", at_ms: 1764950017000}},
    what: "the radio moved by another program during a call: the banner says from where to where, and its × keeps it away for that move",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
      const banner = $("dial-moved-banner"), x = $("btn-dial-moved-dismiss");
      if (banner.hidden) out.push("the moved-radio banner is hidden");
      const text = $("dial-moved-banner-text").textContent;
      if (!text.includes("moved from 3.5900 MHz to 7.1013 MHz during the call with KK4ODA-1") || !text.includes("puts it back on 3.5900 MHz"))
        out.push("the moved-radio banner reads '" + text + "'");
      if (!banner.title || !x.title || x.getAttribute("aria-label") !== "Dismiss")
        out.push("the banner or its × has no tooltip or name");
      x.click();
      await sleep(6000);
      if (!banner.hidden) out.push("the moved-radio banner came back after its × for the same move");
      if (!$("fault-banner").hidden) out.push("a fault is shown for a moved radio");
      return out;
    })()`,
  },
  {
    // KK4ODA-1, 2026-12-06: rigctld closed at 05:30 and the scan ended for the night (§19)
    scene: "scan waiting for the radio",
    define: {timeline: "idle", scan: true,
             scanSilent: "keying: cannot reach rigctld at 127.0.0.1:4532 (connection refused)"},
    what: "a scan whose radio answers nothing: the row says so in amber, with the cause and the way back in its tooltip",
    page: `(() => {
      const out = [], $ = (id) => document.getElementById(id);
      if ($("scan-row").hidden) out.push("the scan row is hidden");
      const held = $("scan-held");
      if (held.textContent !== "radio not answering") out.push("the scan row reads '" + held.textContent + "'");
      if (held.dataset.state !== "warn") out.push("the scan row's word is not amber");
      if (getComputedStyle(held).color === getComputedStyle($("scan-at")).color)
        out.push("the scan row's word has the readout's colour");
      if (!held.title.includes("cannot reach rigctld") || !held.title.includes("goes on by itself"))
        out.push("its tooltip reads '" + held.title + "'");
      return out;
    })()`,
  },
  {
    scene: "radio stuck in transmit",
    define: {timeline: "idle", radioStuck: "the radio still says it is transmitting after 3 releases (RX;): the release goes again every 2 s until it receives. RF in the CAT cable, a PTT line or VOX can hold a radio in transmit"},
    what: "a radio still transmitting after its release: said first in the fault banner, with no ×",
    page: `(() => {
      const out = [], $ = (id) => document.getElementById(id);
      const fault = $("fault-banner");
      if (fault.hidden) out.push("the fault banner is hidden");
      if (!fault.textContent.startsWith("The radio is still transmitting after Aether released it: the radio still says it is transmitting after 3 releases (RX;)"))
        out.push("the fault banner reads '" + fault.textContent + "'");
      if (fault.querySelector("button")) out.push("the fault banner can be put away");
      if (!$("power-banner").hidden) out.push("a power banner with no power reading");
      return out;
    })()`,
  },
  {
    // ADR-0055 §5: linbpq's interlock stood the station aside after it answered a probe (KG9NI,
    // 2026-12-02); the external program attached is the stand-in's claim 4
    scene: "identifier held for a program",
    define: {timeline: "idle", external: true,
      setupIdentifier: {as: "N1CALL", in_s: 0, after: "probe answer", waiting: false,
                        held_by: 4, latest_in_s: 500}},
    what: "an identifier held for the external program: the banner names it and the most it waits",
    page: `(() => {
      const out = [], $ = (id) => document.getElementById(id);
      const banner = $("session-banner");
      if (banner.hidden) out.push("the session banner is hidden");
      const text = $("session-banner-text").textContent;
      const wanted = "Identifying as N1CALL once the external program answers calls again (9 min at most), after answering a probe that no call followed.";
      if (text !== wanted) out.push("the banner reads '" + text + "'");
      return out;
    })()`,
  },
  {
    // ADR-0055 §6: KG9NI's identifier was owed on 3.590 MHz while a program had the radio on
    // 40 m (2026-12-05, report 24 §7); the stand-in's radio is on 7.101 MHz
    scene: "identifier on the call's dial",
    define: {timeline: "idle",
      setupIdentifier: {as: "N1CALL", in_s: 15, after: "call", waiting: false, held_by: null,
                        latest_in_s: null, dial_hz: 3590000}},
    what: "an identifier owed on another dial: the banner names the dial it goes on",
    page: `(() => {
      const out = [], $ = (id) => document.getElementById(id);
      const text = $("session-banner-text").textContent;
      const wanted = "Identifying as N1CALL on 3.5900 MHz in 15 s, after a call nobody answered.";
      if (text !== wanted) out.push("the banner reads '" + text + "'");
      return out;
    })()`,
  },
  {
    // K2MO called K4NWX 16 s after aborting a session, before its DISC and identifier had
    // gone, and the call wiped both (2027-01-01): the call now waits, and the banner says so
    scene: "a call waiting for the last one's sign-off",
    define: {timeline: "idle", signingOff: {call_held: "N3CALL"}},
    what: "a call held for an aborted session's sign-off: the banner says it finishes the last call first",
    page: `(() => {
      const out = [], $ = (id) => document.getElementById(id);
      if ($("session-banner").hidden) out.push("the session banner is hidden");
      const text = $("session-banner-text").textContent;
      const wanted = "Finishing the last call, then calling N3CALL";
      if (text !== wanted) out.push("the banner reads '" + text + "'");
      return out;
    })()`,
  },
  {
    scene: "signing off after an abort",
    define: {timeline: "idle", signingOff: {call_held: null}},
    what: "an aborted session still signing off: the banner says the station is finishing the last call",
    page: `(() => {
      const out = [], $ = (id) => document.getElementById(id);
      const text = $("session-banner-text").textContent;
      const wanted = "Finishing the last call: disconnect and callsign";
      if (text !== wanted) out.push("the banner reads '" + text + "'");
      return out;
    })()`,
  },
  {
    scene: "sound card gone",
    define: {timeline: "idle",
      audioFault: "the playback device went away (The requested device is no longer available)",
      audioCard: {fault: "the playback device went away", description: "", input: null,
                  output: null, moved: [], tries: 3}},
    what: "no sound card: the fault banner says so, its tooltip says what to do, no moved banner",
    page: `(() => {
      const out = [], $ = (id) => document.getElementById(id);
      const fault = $("fault-banner");
      if (fault.hidden) out.push("the fault banner is hidden");
      if (!fault.textContent.startsWith("Sound card unavailable"))
        out.push("the fault banner reads '" + fault.textContent + "'");
      if (!fault.title.includes("48000 Hz")) out.push("its tooltip does not name Windows' format");
      if (!$("audio-moved-banner").hidden) out.push("the moved banner shows with no card");
      return out;
    })()`,
  },
  {
    // the home station of 2026-12-02, left in LSB after a phone contact
    scene: "radio left in LSB",
    define: {timeline: "idle", radioMode: {mode: "LSB", data: null, carries: false,
      sideband: "usb", setting: "data", fixing: true, refused: null, read_s_ago: 1}},
    what: "a radio in LSB: the banner says Aether is setting it back, Setup step 2 shows its mode",
    page: `(() => {
      const out = [], $ = (id) => document.getElementById(id);
      const banner = $("mode-banner");
      if (banner.hidden) out.push("the banner is hidden");
      const text = $("mode-banner-text").textContent;
      if (text !== "The radio is in LSB: Aether is setting it to USB's data mode. Nothing is transmitted until it is.")
        out.push("the banner reads '" + text + "'");
      if (!$("btn-mode-setup").title) out.push("Setup step 2 has no tooltip");
      if ($("radio-mode-row").hidden) out.push("Radio mode is hidden on a CAT-keyed station");
      if ($("radio-mode-reading").textContent !== "Radio: LSB")
        out.push("the reading is '" + $("radio-mode-reading").textContent + "'");
      if ($("radio-mode").value !== "data") out.push("Radio mode is '" + $("radio-mode").value + "'");
      return out;
    })()`,
  },
  {
    scene: "radio that refuses its mode",
    define: {timeline: "idle", radioMode: {mode: "CW", data: null, carries: false,
      sideband: "usb", setting: "data", fixing: false,
      refused: "the radio answered NG (it refused the command)", read_s_ago: 1}},
    what: "a radio that did not take the change: the banner asks the operator, with the reason in its tooltip",
    page: `(() => {
      const out = [], $ = (id) => document.getElementById(id);
      const text = $("mode-banner-text");
      if ($("mode-banner").hidden) out.push("the banner is hidden");
      if (!text.textContent.startsWith("The radio is in CW and did not take Aether's change: set it to USB or its data mode."))
        out.push("the banner reads '" + text.textContent + "'");
      if (!text.title.includes("answered NG")) out.push("its tooltip does not say why: '" + text.title + "'");
      return out;
    })()`,
  },
  {
    scene: "chat window",
    define: {timeline: "idle", page: "chat.html",
      chat: [{callsign: "N1CALL", unread: 1, messages: [
        {dir: "out", text: "Net at 1900?", at: -300, state: "delivered"},
        {dir: "in", text: "Yes, on 3.590.", at: -240, state: "received"},
        {dir: "out", text: "73", at: -60, state: "queued"}]}]},
    what: "the undocked chat: a conversation listed and open, its states in words, Suspend toggling and said in the status bar",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
      const items = document.querySelectorAll("#conversations [data-call]");
      if (items.length !== 1) out.push(items.length + " conversations listed, not 1");
      if ($("chat-with").textContent.trim() !== "N1CALL") out.push("the open conversation is '" + $("chat-with").textContent + "'");
      const text = $("chat-msgs").textContent;
      for (const words of ["Net at 1900?", "Yes, on 3.590.", "73"])
        if (!text.includes(words)) out.push("the conversation does not show '" + words + "'");
      if (!/waiting/i.test(text)) out.push("the queued message does not say it is waiting");
      for (const el of document.querySelectorAll("button, input, textarea, select"))
        if (!el.hidden && !el.title && !el.getAttribute("aria-label") && el.offsetParent)
          out.push((el.id || el.tagName) + " has no tooltip");
      const auto = $("st-auto").textContent;
      $("btn-suspend").click();
      await sleep(600);
      if ($("st-auto").textContent === auto) out.push("Suspend did not change the status bar: '" + auto + "'");
      $("btn-suspend").click();
      await sleep(600);
      if ($("st-auto").textContent !== auto) out.push("lifting Suspend left '" + $("st-auto").textContent + "'");
      return out;
    })()`,
  },
  {
    scene: "chat roll call",
    define: {timeline: "idle", page: "chat.html",
      chat: [{callsign: "ALL", messages: [
        {dir: "out", text: "", at: -600, state: "sent", kind: "rollcall", via: "datagram",
         roll: {gap_ds: 15, slot_ds: 123, over: true, stations: [
           {callsign: "ND1J", answered_ms: Date.now() - 590000, snr_db: 4, remark: "QRV"},
           {callsign: "WC4Y"}]}},
        {dir: "in", from: "KE4QCM", text: "Net in ten minutes", at: -120, state: "received",
         via: "datagram"}]},
        {callsign: "N1CALL", messages: [{dir: "out", text: "Net at 1900?", at: -300,
         state: "unanswered", via: "datagram"}]}]},
    what: "the conversation with every station: a roll call's answers and the missing station, a broadcast's sender, an unanswered datagram in words, and Roll call sending one",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
      const all = document.querySelector('#conversations [data-call="ALL"]');
      if (!all) { out.push("no conversation with every station listed"); return out; }
      if (!/All stations/.test(all.textContent)) out.push("ALL is listed as '" + all.textContent + "'");
      all.click();
      await sleep(600);
      if ($("chat-with").textContent.trim() !== "All stations") out.push("the head reads '" + $("chat-with").textContent + "'");
      if ($("btn-chat-rollcall").hidden) out.push("Roll call is hidden in the conversation with every station");
      if (!$("btn-chat-call").hidden) out.push("Call is offered for every station");
      if ($("chat-via").value !== "datagram" || !$("chat-via").disabled) out.push("a broadcast is not held to On the air now");
      const text = $("chat-msgs").textContent;
      if (!/1 of 2 answered/.test(text)) out.push("the roll call does not say 1 of 2 answered");
      if (!/Missing/.test(text)) out.push("WC4Y is not marked missing");
      if (!/QRV/.test(text) || !/4 dB/.test(text)) out.push("ND1J's remark or SNR is not shown");
      if (!/KE4QCM/.test(text)) out.push("the broadcast's sender is not shown");
      for (const el of document.querySelectorAll("button, input, textarea, select"))
        if (!el.hidden && !el.title && !el.getAttribute("aria-label") && el.offsetParent)
          out.push((el.id || el.tagName) + " has no tooltip");
      document.querySelector('#conversations [data-call="N1CALL"]').click();
      await sleep(600);
      if (!/next session with N1CALL/.test($("chat-msgs").textContent)) out.push("the unanswered datagram is not said in words");
      if ($("chat-via").disabled) out.push("How it goes is fixed in a conversation with one station");
      document.querySelector('#conversations [data-call="ALL"]').click();
      await sleep(600);
      $("btn-chat-rollcall").click();
      $("roll-stations").value = "nd1j, wc4y kq4sax";
      $("btn-roll-call").click();
      await sleep(600);
      if ($("roll-dialog").open) out.push("the roll call dialog stayed open: '" + $("roll-said").textContent + "'");
      if (!/0 of 3 so far/.test($("chat-msgs").textContent)) out.push("the new roll call does not show its three stations");
      return out;
    })()`,
  },
  {
    scene: "chat files",
    define: {timeline: "idle", page: "chat.html",
      chat: [{callsign: "W4ARES", messages: [
        {dir: "in", text: "shelter2.jpg", at: -600, state: "received", via: "records", kind: "file",
         file: {name: "shelter2.jpg", size: 41230, media: "image/jpeg", sha256: "a".repeat(64),
                state: "complete", done: 41230}},
        {dir: "in", text: "roster.csv", at: -300, state: "received", via: "records", kind: "file",
         file: {name: "roster.csv", size: 3100, media: "text/csv", sha256: "b".repeat(64),
                state: "offered", done: 0}},
        {dir: "in", text: "logo.svg", at: -200, state: "received", via: "records", kind: "file",
         file: {name: "logo.svg", size: 900, media: "image/svg+xml", sha256: "c".repeat(64),
                state: "complete", done: 900}},
        {dir: "out", text: "map.png", at: -100, state: "received", via: "records", kind: "file",
         file: {name: "map.png", size: 20000, media: "image/png", sha256: "d".repeat(64),
                state: "accepted", done: 7168}}]}]},
    what: "files in a conversation: a picture received with Save and Show, an offer with Accept and Refuse, an SVG never shown, a file going with its progress, and File… offering one",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
      const box = (id) => document.querySelector('.chat-msg[data-id="' + id + '"]');
      const words = (id) => [...(box(id)?.querySelectorAll("button") ?? [])].map((b) => b.textContent).join("|");
      if (!box(1)) return ["the files are not shown"];
      if (words(1) !== "Save|Show") out.push("a picture received offers " + words(1));
      if (!/40 kB/.test(box(1).textContent)) out.push("the picture's size is not said: " + box(1).textContent);
      if (words(2) !== "Accept|Refuse") out.push("an offer offers " + words(2));
      if (words(3) !== "Save") out.push("an SVG offers " + words(3) + "; it is never shown");
      if (!/Sending: 7.0 kB of 20 kB/.test(box(4).textContent)) out.push("the file going says " + box(4).textContent);
      if (words(4) !== "Cancel") out.push("a file going offers " + words(4));
      for (const b of document.querySelectorAll(".chat-msg button")) if (!b.title) out.push(b.textContent + " has no tooltip");
      [...box(1).querySelectorAll("button")].find((b) => b.textContent === "Show").click();
      await sleep(600);
      if (!box(1).querySelector("img.chat-picture")) out.push("Show did not show the picture");
      [...box(2).querySelectorAll("button")].find((b) => b.textContent === "Accept").click();
      await sleep(600);
      if (!/Accepted/.test(box(2).textContent)) out.push("the offer accepted says " + box(2).textContent);
      $("btn-chat-file").click();
      if (!$("file-dialog").open) return [...out, "File… did not open its dialog"];
      if (!$("btn-file-send").disabled) out.push("Offer file is ready with no file picked");
      const dt = new DataTransfer();
      dt.items.add(new File([new Uint8Array(5000)], "notes.bin", {type: "application/octet-stream"}));
      $("file-pick").files = dt.files;
      $("file-pick").dispatchEvent(new Event("change"));
      await sleep(400);
      if (!/notes.bin · 4.9 kB/.test($("file-info").textContent)) out.push("the dialog says " + $("file-info").textContent);
      if (!$("file-size-row").hidden) out.push("Picture is offered for a file that is no picture");
      $("btn-file-send").click();
      await sleep(600);
      if ($("file-dialog").open) out.push("the dialog stayed open: " + $("file-said").textContent);
      if (!/notes.bin/.test($("chat-msgs").textContent)) out.push("the file offered is not shown");
      return out;
    })()`,
  },
  {
    scene: "chat acknowledgement",
    define: {timeline: "idle", page: "chat.html",
      chat: [{callsign: "W4ARES", unread: 1, messages: [
        {dir: "out", text: "Shelter 2 status?", at: -300, state: "received", via: "records"},
        {dir: "in", text: "Need 40 cots at shelter 2", at: -240, state: "received",
         via: "records", precedence: 2, ack: true}]}]},
    what: "a priority message asking for an acknowledgement shows the four answers, Will do sends one, and Emergency ticks the acknowledgement box",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
      const box = document.querySelector('.chat-msg.in[data-id="2"]');
      if (!box) return ["the received message is not shown"];
      const buttons = [...box.querySelectorAll(".chat-ack-parts button")].filter((b) => b.offsetParent);
      const words = buttons.map((b) => b.textContent);
      if (words.join("|") !== "Received|Understood|Will do|Unable") out.push("the answers shown are " + words.join(", "));
      for (const b of buttons) if (!b.title) out.push(b.textContent + " has no tooltip");
      box.querySelector(".chat-ack-comment").value = "truck at 1400";
      buttons.find((b) => b.dataset.code === "will_do").click();
      await sleep(800);
      const ack = document.querySelector(".chat-msg.ack");
      if (!ack) out.push("the acknowledgement sent is not shown");
      else {
        if (!/acknowledges #2/.test(ack.textContent)) out.push("the acknowledgement does not name #2: " + ack.textContent);
        if (!/Will do: truck at 1400/.test(ack.textContent)) out.push("the acknowledgement does not say 'Will do: truck at 1400'");
      }
      if (!/You answered: Will do/.test($("chat-msgs").textContent)) out.push("the message answered does not say so");
      $("chat-prec").value = "emergency";
      $("chat-prec").dispatchEvent(new Event("change"));
      if (!$("chat-ack").checked) out.push("Emergency did not tick Ask for acknowledgement");
      $("chat-prec").value = "routine";
      $("chat-prec").dispatchEvent(new Event("change"));
      if ($("chat-ack").checked) out.push("Routine left Ask for acknowledgement ticked");
      return out;
    })()`,
  },
  {
    scene: "chat form",
    define: {timeline: "idle", page: "chat.html",
      chat: [{callsign: "W4ARES", messages: [
        {dir: "in", text: "Send the cots request on a 213", at: -120, state: "received", via: "records"}]}]},
    what: "Form… opens the ICS-213 with its fields, a required field left empty stops the send, and a form sent shows as a form with Print",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
      if ($("btn-chat-form").disabled) return ["Form… is disabled in an open conversation"];
      $("btn-chat-form").click();
      await sleep(500);
      if (!$("form-dialog").open) return ["Form… did not open the form"];
      if (!/ICS-213/.test($("form-template").selectedOptions[0]?.textContent ?? "")) out.push("the ICS-213 is not offered first");
      const labels = [...$("form-fields").querySelectorAll("label")].map((l) => l.textContent);
      if (!labels.includes("Message *")) out.push("the Message field is not shown as required: " + labels.join(", "));
      if (!/filled in when sent/.test($("form-fields").textContent)) out.push("the bound date and time are not said to be filled in when sent");
      $("form-f2").value = "Shelter manager";
      $("form-f3").value = "EOC radio";
      $("form-f4").value = "Cots";
      $("btn-form-send").click();
      await sleep(400);
      if (!$("form-dialog").open) out.push("the form went with its Message empty");
      if (document.querySelector(".chat-msg.form")) out.push("a form was sent with its Message empty");
      $("form-f7").value = "40 cots to shelter 2";
      $("btn-form-send").click();
      await sleep(800);
      if ($("form-dialog").open) out.push("the form did not close once sent: " + $("form-said").textContent);
      const sent = document.querySelector(".chat-msg.form.out");
      if (!sent) out.push("the form sent is not shown");
      else {
        if (!/Subject: Cots/.test(sent.textContent)) out.push("the subject did not go with the form");
        const print = [...sent.querySelectorAll("button")].find((b) => b.textContent === "Print");
        if (!print) out.push("the form has no Print button");
        else if (!print.title) out.push("Print has no tooltip");
      }
      return out;
    })()`,
  },
  {
    scene: "chat incident",
    define: {timeline: "idle", page: "chat.html",
      chat: [{callsign: "W4ARES", tactical: "EOC", incident: "Ice storm", exercise: "Ice storm",
        messages: [{dir: "in", text: "Shelter 2, report status", at: -120, state: "received", via: "records"}]}]},
    what: "Incident… names an exercise and a tactical call, the bar turns striped and reads EXERCISE, the other station's tactical call shows, and Export CSV says where the file went",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
      if (!$("incident-bar").hidden) out.push("the incident bar shows with no incident");
      if (!/EOC/.test($("conversations").textContent)) out.push("the other station's tactical call is not in the list");
      if (!/EOC/.test($("chat-heard-there").textContent)) out.push("the other station's tactical call is not in the head");
      if ($("btn-incident").disabled) return [...out, "Incident… is disabled"];
      $("btn-incident").click();
      await sleep(300);
      if (!$("incident-dialog").open) return [...out, "Incident… did not open"];
      $("incident-name-in").value = "Ice storm";
      $("incident-tactical-in").value = "shelter 2";
      $("incident-exercise").checked = true;
      $("btn-incident-save").click();
      await sleep(500);
      if ($("incident-dialog").open) out.push("the dialog did not close on Save");
      const bar = $("incident-bar");
      if (bar.hidden) out.push("the incident bar is not shown");
      if (!bar.classList.contains("exercise")) out.push("the bar is not marked as an exercise");
      if ($("incident-tag").hidden || $("incident-tag").textContent !== "EXERCISE") out.push("the bar does not read EXERCISE in words");
      if (!/SHELTER 2/.test(bar.textContent)) out.push("the tactical call was not kept upper-case: " + bar.textContent);
      if (!bar.title) out.push("the bar has no tooltip");
      $("btn-incident").click();
      await sleep(300);
      if ($("export-scope").value !== "incident") out.push("the export does not start with this incident");
      $("btn-export-csv").click();
      await sleep(500);
      if (!$("incident-dialog").open) out.push("Export CSV closed the dialog");
      if (!/written to .*aether-chat-Ice-storm-.*\.csv/.test($("export-said").textContent)) out.push("the export did not say where it went: " + $("export-said").textContent);
      $("incident-dialog").close();
      return out;
    })()`,
  },
  {
    scene: "chat net",
    define: {timeline: "idle", page: "chat.html",
      chat: [{callsign: "WC4Y", messages: [{dir: "in", text: "", kind: "status", code: 2, at: -300, state: "received", via: "datagram"}]}],
      chatNet: {name: "Ice storm", tactical: "NET", bulletin: {id: 7, at_ms: Date.now() - 600000}, stations: [
        {callsign: "KK4ODA", listed: true, tactical: "SHELTER-2", last_heard_ms: Date.now() - 60000, snr_db: 6.2,
         status: {kind: "checkin", code: null, words: "", at_ms: Date.now() - 60000}, task: null, bulletin: 1, roll: "answered"},
        {callsign: "WC4Y", listed: true, tactical: null, last_heard_ms: Date.now() - 300000, snr_db: -2.4,
         status: {kind: "status", code: 5, words: "flooded road", at_ms: Date.now() - 300000},
         task: {id: 3, words: "check Route 12", state: 1, at_ms: Date.now() - 200000}, bulletin: null, roll: "missing"},
        {callsign: "ND1J", listed: true, tactical: null, last_heard_ms: null, snr_db: null, status: null, task: null, bulletin: null, roll: null},
      ]}},
    what: "Net control lists each station with its status, assignment and answer to the bulletin in words, Cancel changes a task, and Task… gives one",
    page: `(async () => {
      const out = [], $ = (id) => document.getElementById(id);
      const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
      if (!$("net-view").hidden) out.push("the net view shows before it is asked for");
      $("btn-net").click();
      await sleep(500);
      if ($("net-view").hidden) return [...out, "Net control did not open the net view"];
      if (!/Ice storm/.test($("net-name").textContent)) out.push("the net's name is not shown: " + $("net-name").textContent);
      if (!/Bulletin #7/.test($("net-bulletin-head").textContent)) out.push("the bulletin's number is not in its column's head");
      const rows = [...$("net-rows").querySelectorAll("tr")];
      if (rows.length !== 3) return [...out, "the table has " + rows.length + " rows, not 3"];
      const text = (i) => rows[i].textContent;
      if (!/Checked in/.test(text(0))) out.push("a check-in is not said in words");
      if (!/SHELTER-2/.test(text(0))) out.push("a tactical call is not shown");
      if (!/Answered/.test(text(0))) out.push("a roll call answer is not shown");
      if (!/Needs assistance: flooded road/.test(text(1))) out.push("a status is not said in words with its words: " + text(1));
      if (!/check Route 12/.test(text(1))) out.push("the assignment is not shown");
      if (!/No answer/.test(text(1))) out.push("a station silent to the bulletin or the roll is not said");
      if (!/not yet/.test(text(2)) || !/Expected/.test(text(2))) out.push("a listed station not yet heard is not said: " + text(2));
      for (const cell of rows[1].querySelectorAll("td")) {
        if (cell.textContent && !/^(WC4Y|-2 dB)$/.test(cell.textContent) && !cell.title && !cell.className) out.push("a cell has neither a tooltip nor a state: " + cell.textContent);
      }
      const cancel = rows[1].querySelector("button");
      if (!cancel) return [...out, "an assigned task has no Cancel"];
      if (!cancel.title) out.push("Cancel has no tooltip");
      cancel.click();
      await sleep(600);
      if (!/Cancelled/.test($("net-rows").querySelectorAll("tr")[1].textContent)) out.push("Cancel did not change the task: " + $("net-rows").querySelectorAll("tr")[1].textContent);
      $("btn-net-task").click();
      await sleep(300);
      if (!$("task-dialog").open) return [...out, "Task… did not open"];
      $("task-to").value = "";
      $("task-words").value = "relay to EOC";
      $("task-form").requestSubmit($("task-form").querySelector("button[value=send]") ?? undefined);
      await sleep(300);
      if (!$("task-dialog").open) out.push("a task with no station closed the dialog");
      if (!/one station/.test($("task-said").textContent)) out.push("a task with no station was not refused in words");
      $("task-to").value = "nd1j";
      $("task-form").requestSubmit($("task-form").querySelector("button[value=send]") ?? undefined);
      await sleep(600);
      if ($("task-dialog").open) out.push("Task… did not close once sent: " + $("task-said").textContent);
      if (!/relay to EOC/.test($("net-rows").querySelectorAll("tr")[2].textContent)) out.push("the task given is not in its station's row");
      $("btn-my-status").click();
      await sleep(300);
      if (!$("status-dialog").open) out.push("Status… did not open");
      else $("status-dialog").close();
      return out;
    })()`,
  },
];

async function main() {
  const server = await serve();
  const origin = `http://127.0.0.1:${server.address().port}`;
  const {chrome, profile, url} = await launch();
  const cdp = new Cdp(url);
  await cdp.open();
  let failed = 0;
  try {
    const only = process.argv[2];
    for (const check of CHECKS.filter((c) => !only || c.scene === only)) {
      // a check's own scene, where the manual has no picture of it
      const scene = check.define ?? {...SCENES[check.scene], ...check.with};
      const opened = await openScene(cdp, origin, check.scene, scene);
      if (check.squeeze) {
        await opened.send("Emulation.setDeviceMetricsOverride", {width: 640,
          height: check.squeeze, deviceScaleFactor: 1, mobile: false});
      }
      await sleep(scene.settle ?? 1500);
      const found = await opened.evaluate(check.page);
      const errors = await opened.evaluate("window.__screens.errors");
      await opened.close();
      const problems = [...found, ...errors, ...opened.problems];
      if (problems.length) failed += 1;
      console.log(`${problems.length ? "FAIL" : "ok  "} ${check.scene}: ${check.what}`);
      for (const problem of problems) console.log(`       ${problem}`);
    }
  } finally {
    chrome.kill();
    server.close();
    await sleep(500);
    await rm(profile, {recursive: true, force: true}).catch(() => {});
  }
  if (failed) process.exit(1);
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
