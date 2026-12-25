const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (sel, root = document) => root.querySelector(sel);
const $$ = (sel, root = document) => [...root.querySelectorAll(sel)];

// Builds DOM without innerHTML: mod names and profile names are untrusted text.
function h(tag, attrs = {}, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k === "class") el.className = v;
    else if (k.startsWith("on")) el.addEventListener(k.slice(2), v);
    else if (v !== false && v != null) el.setAttribute(k, v === true ? "" : v);
  }
  for (const kid of kids.flat()) if (kid != null) el.append(kid instanceof Node ? kid : document.createTextNode(String(kid)));
  return el;
}
const NS = "http://www.w3.org/2000/svg";
function icon(name, cls = "") {
  const svg = document.createElementNS(NS, "svg");
  svg.setAttribute("class", "ico " + cls);
  const use = document.createElementNS(NS, "use");
  use.setAttribute("href", "#i-" + name);
  svg.append(use);
  return svg;
}
const fmtBytes = (n) => (n >= 1073741824 ? (n / 1073741824).toFixed(2) + " GB" : n >= 1048576 ? (n / 1048576).toFixed(2) + " MB" : n >= 1024 ? Math.round(n / 1024) + " KB" : n + " B");
const fmtDate = (s) => (s ? new Date(s * 1000).toLocaleString([], { dateStyle: "medium", timeStyle: "short" }) : "Never");
const call = (cmd, args) => invoke(cmd, args);

const LAUNCH_TIMEOUT_MS = 90_000;
const PAGES = ["dashboard", "profiles", "servers", "mods", "backups", "logs", "settings"];
const PROFILE_ICONS = ["users", "plane", "rocket", "shield", "bolt", "target", "radar", "star", "crown", "trophy", "flag", "flame", "globe", "compass", "anchor", "eye", "gamepad", "heart", "cloud", "wrench"];
const STATE = {
  ok: { cls: "go", icon: "go", tag: "GO" },
  warn: { cls: "caution", icon: "caution", tag: "CAUTION" },
  fail: { cls: "nogo", icon: "nogo", tag: "NO GO" },
};

const ui = {
  page: "dashboard",
  vr: localStorage.getItem("vr") || "steamvr",
  lastMode: localStorage.getItem("lastMode") || "modded",
  confirm: localStorage.getItem("confirm") !== "0",
  game: false, steam: false, launchingUntil: 0,
  checks: [], mods: [], missing: [], profiles: [], backups: [],
  state: {}, info: {},
  modFilter: "all", selMod: null, detailsOpen: true,
  selProfiles: new Set(), selBackup: null,
  logLines: [], logLvl: { info: true, warn: true, err: true },
  servers: [], srvStatus: "", srvLoaded: 0, srvLoading: false, scOpen: false,
};

// ---------- toasts and modals ----------
function toast(text, kind = "ok") {
  const t = h("div", { class: "toast " + (kind === "fail" ? "fail" : "") }, text);
  $("#toasts").append(t);
  setTimeout(() => { t.classList.add("out"); setTimeout(() => t.remove(), 240); }, kind === "fail" ? 6500 : 3800);
}

function openModal({ title, sub, iconName = "users", body, actions }) {
  return new Promise((resolve) => {
    const scrim = h("div", { class: "scrim" });
    let done = false;
    const close = (val) => {
      if (done) return;
      done = true;
      document.removeEventListener("keydown", onKey);
      scrim.classList.add("out");
      setTimeout(() => scrim.remove(), 170);
      resolve(val);
    };
    const onKey = (e) => { if (e.key === "Escape") close(null); };
    document.addEventListener("keydown", onKey);
    scrim.addEventListener("mousedown", (e) => { if (e.target === scrim) close(null); });
    const foot = h("div", { class: "modal-foot" }, h("span", { class: "hint" }, "Press Esc to cancel"),
      ...actions.map((a) => h("button", { class: "btn " + (a.cls || "secondary"), onclick: () => a.run ? a.run(close) : close(a.value) }, a.label)));
    scrim.append(h("div", { class: "modal", role: "dialog", "aria-modal": "true", "aria-label": title },
      h("div", { class: "modal-head" }, h("div", { class: "avatar" }, icon(iconName)), h("div", {}, h("h2", {}, title), sub ? h("p", { class: "muted" }, sub) : null)),
      body, foot));
    $("#modal-root").append(scrim);
    setTimeout(() => $("input[type=text], textarea", scrim)?.focus(), 60);
  });
}

async function confirmBox(title, text, okLabel = "Delete", always = false) {
  if (!ui.confirm && !always) return true;
  const r = await openModal({ title, iconName: "trash", body: h("p", { class: "muted" }, text), actions: [{ label: "Cancel", value: false }, { label: okLabel, cls: "danger", value: true }] });
  return r === true;
}

// ---------- sidebar indicator (0.28 s spring: overshoot 0.45 with squash, as in the old launcher) ----------
const navhost = $("#navhost"), indicator = $("#indicator");
let indY = 0, indRaf = 0;
const reduceMQ = matchMedia("(prefers-reduced-motion: reduce)");
const setInd = (y, sx = 1, sy = 1) => { indicator.style.transform = `translateY(${y}px) scale(${sx}, ${sy})`; };
function moveIndicator(btn, animate) {
  cancelAnimationFrame(indRaf);
  const target = btn.offsetTop;
  if (!animate || reduceMQ.matches || document.body.classList.contains("reduce") || Math.abs(target - indY) < 0.5) { indY = target; setInd(indY); return; }
  const start = indY, t0 = performance.now(), tension = 0.45;
  const step = (now) => {
    const p = Math.min(1, (now - t0) / 280);
    const eased = 1 + (tension + 1) * Math.pow(p - 1, 3) + tension * Math.pow(p - 1, 2);
    const c = Math.sin(p * Math.PI);
    setInd(start + (target - start) * eased, 1 - 0.012 * c, 1 + 0.022 * c);
    if (p < 1) indRaf = requestAnimationFrame(step); else { indY = target; setInd(indY); }
  };
  indRaf = requestAnimationFrame(step);
}

function go(name) {
  ui.page = name;
  const tab = name === "profile" ? "profiles" : name;
  for (const p of [...PAGES, "profile"]) $("#page-" + p).classList.toggle("on", p === name);
  for (const p of PAGES) $("#tab-" + p).classList.toggle("on", p === tab);
  $$("#page-" + name + " .stack > *").forEach((el, i) => el.style.setProperty("--i", i));
  $("#main").scrollTop = 0;
  moveIndicator($("#tab-" + tab), true);
  ({ dashboard: refreshDashboard, profiles: loadProfiles, servers: () => { if (Date.now() - ui.srvLoaded > 45000) loadServers(); }, mods: loadMods, backups: loadBackups, logs: loadLog, settings: renderSettings }[name] || (() => {}))();
}
for (const p of PAGES) $("#tab-" + p).addEventListener("click", () => { if (!dragSuppress) go(p); });

// Grab the selection highlight and drag it over another page; it springs into place on release.
let drag = null, dragSuppress = false;
const navItems = () => PAGES.map((p) => $("#tab-" + p));
const nearestItem = (y) => navItems().reduce((best, b) => (Math.abs(b.offsetTop - y) < Math.abs(best.offsetTop - y) ? b : best));
navhost.addEventListener("pointerdown", (e) => {
  if (e.button !== 0 || !$("#tab-" + (ui.page === "profile" ? "profiles" : ui.page)).contains(e.target)) return;
  drag = { y0: e.clientY, base: indY, moved: false };
  navhost.setPointerCapture(e.pointerId);
});
navhost.addEventListener("pointermove", (e) => {
  if (!drag) return;
  const dy = e.clientY - drag.y0;
  if (!drag.moved) {
    if (Math.abs(dy) < 4) return;
    drag.moved = true;
    cancelAnimationFrame(indRaf);
    navhost.classList.add("dragging");
  }
  const items = navItems();
  indY = Math.max(0, Math.min(items[items.length - 1].offsetTop, drag.base + dy));
  setInd(indY, 1.015, 0.99);
  const near = nearestItem(indY);
  items.forEach((b) => b.classList.toggle("target", b === near && b.id !== "tab-" + ui.page));
});
function endDrag() {
  if (!drag) return;
  const moved = drag.moved;
  drag = null;
  navhost.classList.remove("dragging");
  navItems().forEach((b) => b.classList.remove("target"));
  if (!moved) return;
  dragSuppress = true;
  setTimeout(() => { dragSuppress = false; }, 0);
  const near = nearestItem(indY);
  if (near.id === "tab-" + ui.page) moveIndicator(near, true);
  else go(near.id.slice(4));
}
navhost.addEventListener("pointerup", endDrag);
navhost.addEventListener("pointercancel", endDrag);
$$("[data-go]").forEach((b) => b.addEventListener("click", () => go(b.dataset.go)));
addEventListener("resize", () => moveIndicator($("#tab-" + ui.page), false));

// ---------- launch ----------
const problems = () => ui.checks.filter((c) => c.state === "fail");
const modeLabel = (m) => (m === "modded" ? "Modded" : "Vanilla");
function setMsg(text, kind = "") { const m = $("#play-msg"); m.textContent = text; m.className = "msg " + kind; }

function countTo(el, n) {
  const from = Number(el.textContent) || 0;
  if (from === n || reduceMQ.matches || document.body.classList.contains("reduce")) { el.textContent = n; return; }
  const t0 = performance.now(), dur = 520;
  const step = (now) => {
    const p = Math.min(1, (now - t0) / dur), e = 1 - Math.pow(1 - p, 3);
    el.textContent = Math.round(from + (n - from) * e);
    if (p < 1) requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
}

function renderPlay() {
  const launching = !ui.game && Date.now() < ui.launchingUntil;
  const bad = problems();
  const busy = ui.game || launching;
  for (const id of ["#btn-modded", "#btn-vanilla", "#fly-modded", "#fly-vanilla", "#bar-play"]) $(id).disabled = busy;
  $("#btn-modded span").textContent = ui.game ? "Running" : launching ? "Launching..." : "Play (Modded)";
  $("#bar-play").textContent = ui.game ? "Running" : launching ? "Launching" : "Play";
  $("#launch").classList.toggle("busy", launching);

  let status = "Ready to go!";
  if (ui.game) status = "VTOL VR is running";
  else if (launching) status = "Waiting for Steam to start the game";
  else if (!ui.checks.length) status = "Checking your setup";
  else if (bad.length) status = `${bad.length} ${bad.length === 1 ? "problem" : "problems"} found. Playing modded tries to repair first`;
  $("#hero-sub").replaceChildren("Last launch: ", h("b", {}, modeLabel(ui.lastMode)), h("i", {}, "|"), status);

  $("#st-steam").className = "lamp " + (ui.steam ? "on" : "idle");
  $("#st-steam-t").textContent = ui.steam ? "Steam running" : "Steam not running";
  $("#st-game").className = "lamp " + (ui.game ? "on" : "");
  $("#st-game-t").textContent = ui.game ? "Game running" : "Game not running";
  for (const b of $$("#vr button")) { const on = b.dataset.vr === ui.vr; b.classList.toggle("on", on); b.setAttribute("aria-checked", on); }

  countTo($("#kpi-total"), ui.mods.length);
  countTo($("#kpi-on"), ui.mods.filter((m) => m.enabled).length);
  countTo($("#kpi-warn"), ui.checks.filter((c) => c.state === "warn").length);
  countTo($("#kpi-miss"), ui.missing.length);
  $("#game-path").textContent = "Workshop path: " + (ui.info.workshop || ui.state.game || "not found");
  const badge = $("#issue-badge");
  badge.textContent = bad.length;
  badge.hidden = bad.length === 0;
}

async function play(modded) {
  closeFlyout();
  ui.lastMode = modded ? "modded" : "vanilla";
  localStorage.setItem("lastMode", ui.lastMode);
  ui.launchingUntil = Date.now() + LAUNCH_TIMEOUT_MS;
  if (ui.page !== "dashboard") toast(modded ? "Starting VTOL VR with mods" : "Starting VTOL VR without mods");
  setMsg(modded ? "Checking the mod setup, then asking Steam to start the game." : "Asking Steam to start the game without mods.");
  renderPlay();
  try {
    const msg = await call("launch_game", { modded, vr: ui.vr });
    if (!ui.game) setMsg(msg + " Waiting for the game window.");
  } catch (e) {
    ui.launchingUntil = 0;
    setMsg(String(e), "fail");
    renderPlay();
  }
}

listen("game-state", (ev) => {
  const was = ui.game;
  ui.steam = ev.payload.steam;
  ui.game = ev.payload.game;
  if (ui.game && !was) { ui.launchingUntil = 0; setMsg("VTOL VR is running.", "ok"); }
  else if (!ui.game && was) {
    setMsg("VTOL VR closed. If that was unexpected, open the Logs page.");
    // An update that waited for the end of the flight goes in now.
    if (update.state === "found" && autoUpdate()) installUpdate();
  }
  renderPlay();
});
setInterval(() => {
  if (!ui.launchingUntil) return;
  if (Date.now() > ui.launchingUntil && !ui.game) {
    ui.launchingUntil = 0;
    setMsg("Steam did not start the game within 90 seconds. Look for a pending update or login prompt in Steam, then check the setup list.", "fail");
  }
  renderPlay();
}, 1000);

$("#btn-modded").addEventListener("click", () => play(true));
$("#btn-vanilla").addEventListener("click", () => play(false));
$("#fly-modded").addEventListener("click", () => play(true));
$("#fly-vanilla").addEventListener("click", () => play(false));
$("#bar-play").addEventListener("click", () => play(ui.lastMode !== "vanilla"));
function setVr(v) { ui.vr = v; localStorage.setItem("vr", v); renderPlay(); renderSettings(); }
for (const b of $$("#vr button")) b.addEventListener("click", () => setVr(b.dataset.vr));

function closeFlyout() { $("#flyout").hidden = true; $("#bar-arrow").classList.remove("open"); $("#bar-arrow").setAttribute("aria-expanded", "false"); }
$("#bar-arrow").addEventListener("click", (e) => {
  e.stopPropagation();
  const open = $("#flyout").hidden;
  $("#flyout").hidden = !open;
  $("#bar-arrow").classList.toggle("open", open);
  $("#bar-arrow").setAttribute("aria-expanded", open);
});
document.addEventListener("click", (e) => { if (!e.target.closest(".play-wrap")) closeFlyout(); });
addEventListener("keydown", (e) => { if (e.key === "Escape") closeFlyout(); });

// ---------- dashboard ----------
async function loadChecks() {
  try { ui.checks = await call("diagnose"); }
  catch (e) { ui.checks = [{ id: "err", label: "Setup check", state: "fail", detail: String(e) }]; }
  try { ui.state = await call("get_state"); } catch { /* keep previous */ }
  renderSetupCheck();
  renderPlay();
}
function renderSetupCheck() {
  const bad = ui.checks.filter((c) => c.state === "fail");
  const warn = ui.checks.filter((c) => c.state === "warn");
  const ok = ui.checks.filter((c) => c.state === "ok");
  const kind = bad.length ? "bad" : warn.length ? "warn" : "good";
  const title = bad.length ? `${bad.length} ${bad.length === 1 ? "problem needs" : "problems need"} attention` : warn.length ? `${warn.length} ${warn.length === 1 ? "thing" : "things"} to look at` : "Everything looks good";
  const sub = bad.length || warn.length ? "Repair fixes most of these in one click." : "Steam, the game and the Mod Loader are ready.";
  const box = $("#pf");
  const parts = [h("div", { class: "sc-summary " + kind }, icon(bad.length ? "nogo" : warn.length ? "caution" : "go", bad.length ? "nogo" : warn.length ? "caution" : "go"), h("div", {}, h("b", {}, title), h("span", {}, sub)))];
  const issues = [...bad, ...warn];
  if (issues.length) {
    parts.push(h("div", { class: "sc-issues" }, issues.map((c) => h("div", { class: "sc-issue " + (c.state === "fail" ? "bad" : "warn") },
      icon(c.state === "fail" ? "nogo" : "caution", "st-ico " + (c.state === "fail" ? "nogo" : "caution")), h("div", {}, h("b", {}, c.label), h("p", {}, c.detail))))));
    parts.push(h("button", { class: "btn warning sc-fix", onclick: () => $("#btn-repair").click() }, icon("wrench"), "Repair setup"));
  }
  if (ok.length) {
    const list = h("div", { class: "sc-ok" }, ok.map((c) => h("div", { title: c.detail }, icon("check"), c.label)));
    list.hidden = !ui.scOpen;
    const tg = h("button", { class: "sc-toggle" + (ui.scOpen ? " open" : ""), "aria-expanded": ui.scOpen, onclick: () => { ui.scOpen = !ui.scOpen; tg.classList.toggle("open", ui.scOpen); tg.setAttribute("aria-expanded", ui.scOpen); list.hidden = !ui.scOpen; } },
      h("span", {}, `${ok.length} ${ok.length === 1 ? "check" : "checks"} passed`), icon("chevd"));
    parts.push(tg, list);
  }
  box.replaceChildren(...parts);
  renderPlay();
}
async function refreshDashboard() {
  await Promise.all([loadChecks(), loadModsData(), loadProfilesData()]);
  renderQuick();
  renderPlay();
}
function renderQuick() {
  const used = ui.profiles.filter((p) => p.last_used).sort((a, b) => b.last_used - a.last_used).slice(0, 3);
  const box = $("#quick");
  if (!used.length) {
    box.replaceChildren(h("div", { class: "empty-line" }, ui.profiles.length ? "No profile launches tracked yet. Apply a profile once and it will appear here." : "No profiles yet. Create one on the Profiles page to launch a mod set in one click."));
    return;
  }
  box.replaceChildren(...used.map((p) => h("div", { class: "quick-card" },
    h("div", { class: "avatar" }, icon(p.icon || "users")),
    h("div", {}, h("b", {}, p.name), h("span", { class: "muted" }, `${p.workshop.length + p.local.length} mods, last used ${fmtDate(p.last_used)}`)),
    h("button", { class: "btn primary sm", onclick: async () => { if (await applyProfile(p)) play(true); } }, icon("play"), "Apply and Play"))));
}
$("#btn-recheck").addEventListener("click", async () => { await loadChecks(); toast("Setup checked"); });
$("#btn-rescan").addEventListener("click", async () => { await refreshDashboard(); toast("Rescanned your mods and setup"); });
$("#btn-open-game").addEventListener("click", () => call("open_folder", { kind: "game" }).catch((e) => toast(String(e), "fail")));
$("#btn-quick-backup").addEventListener("click", async () => {
  try { const n = await call("create_backup"); toast("Backup created: " + n); } catch (e) { toast(String(e), "fail"); }
});
$("#btn-repair").addEventListener("click", async () => {
  try {
    const done = await call("repair");
    setMsg(done.length ? "Repaired: " + done.join(", ") + "." : "Nothing needed repair.", "ok");
  } catch (e) { setMsg(String(e), "fail"); }
  loadChecks();
});

// ---------- profiles ----------
async function loadProfilesData() { try { ui.profiles = await call("list_profiles"); } catch { ui.profiles = []; } }
async function loadProfiles() { await loadProfilesData(); renderProfiles(); }
function renderProfiles(anim = true) {
  const q = $("#prof-search").value.trim().toLowerCase();
  const shown = ui.profiles.filter((p) => !q || p.name.toLowerCase().includes(q) || p.notes.toLowerCase().includes(q));
  ui.selProfiles = new Set([...ui.selProfiles].filter((id) => ui.profiles.some((p) => p.id === id)));
  $("#prof-count").textContent = ui.profiles.length ? `${ui.profiles.length} ${ui.profiles.length === 1 ? "profile" : "profiles"}${ui.selProfiles.size ? `, ${ui.selProfiles.size} selected` : ""}` : "";
  const list = $("#profiles");
  list.classList.toggle("static", !anim);
  if (!shown.length) {
    list.replaceChildren(h("div", { class: "empty-state" }, icon("users", "big-ico"), h("h3", {}, ui.profiles.length ? "No profiles match" : "No profiles yet"),
      h("p", { class: "muted" }, ui.profiles.length ? "Try a different search." : "A profile remembers which mods load on start. Create one from your current selection, then switch between setups in one click.")));
    return;
  }
  list.replaceChildren(...shown.map((p, i) => {
    const cb = h("input", { type: "checkbox", "aria-label": "Select " + p.name });
    cb.checked = ui.selProfiles.has(p.id);
    const toggle = () => { ui.selProfiles.has(p.id) ? ui.selProfiles.delete(p.id) : ui.selProfiles.add(p.id); renderProfiles(false); };
    cb.addEventListener("click", (e) => e.stopPropagation());
    cb.addEventListener("change", toggle);
    const row = h("div", { class: "row" + (cb.checked ? " sel" : ""), style: `--i:${Math.min(i, 12)}` },
      h("label", { class: "check" }, cb, h("i")),
      h("div", { class: "avatar" }, icon(p.icon || "users")),
      h("div", { style: "min-width:0" }, h("b", {}, p.name), h("p", { class: "trunc" }, `${p.workshop.length + p.local.length} mods` + (p.notes ? " - " + p.notes : ""))),
      h("div", { class: "meta" },
        h("span", { class: "pill" }, "Profile"),
        h("button", { class: "btn secondary", style: "width:82px", onclick: (e) => { e.stopPropagation(); editProfile(p); } }, "Open")));
    row.addEventListener("click", toggle);
    row.addEventListener("dblclick", () => editProfile(p));
    return row;
  }));
}
let pe = null;
function editProfile(p) {
  pe = { id: p.id, name: p.name, notes: p.notes || "", icon: p.icon || PROFILE_ICONS[0], ws: [...p.workshop], lo: [...p.local], off: new Set(p.inactive || []), saved: p };
  $("#pd-search").value = ""; $("#pd-deps").checked = false;
  go("profile");
  renderProfilePage();
}
const peDirty = () => { const s = pe.saved; return pe.name !== s.name || pe.notes !== (s.notes || "") || pe.icon !== (s.icon || PROFILE_ICONS[0]) || JSON.stringify([pe.ws, pe.lo, [...pe.off].sort()]) !== JSON.stringify([s.workshop, s.local, [...(s.inactive || [])].sort()]); };
async function saveProfileEdit() {
  try {
    const r = await call("update_profile", { id: pe.id, name: pe.name, notes: pe.notes, icon: pe.icon, workshop: pe.ws, local: pe.lo, inactive: [...pe.off] });
    pe.saved = r; pe.name = r.name; await loadProfilesData(); toast(`Profile "${r.name}" saved`); renderProfilePage(); return true;
  } catch (e) { toast(String(e), "fail"); return false; }
}
function renderProfilePage() {
  if (!pe) return;
  const total = pe.ws.length + pe.lo.length;
  $("#pd-head").replaceChildren(
    h("button", { class: "btn secondary", onclick: () => go("profiles") }, icon("back"), "Back"),
    h("div", { class: "avatar" }, icon(pe.icon)),
    h("h1", { class: "section-title grow" }, pe.saved.name),
    h("button", { class: "btn secondary", onclick: () => doExport([pe.id]) }, icon("up"), "Export"),
    h("button", { class: "btn primary", onclick: addModsToEdit }, icon("plus"), "Add Mod"),
    h("button", { class: "btn secondary", onclick: reloadCheckDeps }, icon("refresh"), "Reload + Check Deps"),
    h("button", { class: "btn success", onclick: async () => { if (peDirty() && !(await saveProfileEdit())) return; if (await applyProfile(pe.saved)) play(true); } }, icon("play"), "Play Modded"));
  const name = h("input", { type: "text", maxlength: "60", value: pe.name, placeholder: "Profile name" });
  name.addEventListener("input", () => { pe.name = name.value; });
  const notes = h("input", { type: "text", maxlength: "300", value: pe.notes, placeholder: "Profile notes" });
  notes.addEventListener("input", () => { pe.notes = notes.value; });
  const iconBtn = h("button", { class: "btn secondary pd-icon", title: "Choose profile icon", onclick: () => pop.classList.toggle("open") }, icon(pe.icon));
  const pop = h("div", { class: "pd-pop" }, PROFILE_ICONS.map((n) => h("button", { type: "button", class: "btn secondary" + (n === pe.icon ? " on" : ""), title: n, onclick: () => { pe.icon = n; renderProfilePage(); } }, icon(n))));
  $("#pd-edit").replaceChildren(
    name, notes, h("div", { style: "position:relative" }, iconBtn, pop),
    h("button", { class: "btn primary", onclick: saveProfileEdit }, "Rename / Save"),
    h("button", { class: "btn secondary", onclick: async () => { if (peDirty() && !(await saveProfileEdit())) return; await applyProfile(pe.saved); } }, "Apply Profile"),
    h("button", { class: "btn danger", title: "Unsubscribe the Workshop mods in this profile", onclick: unsubscribePack }, "Unsubscribe Pack"),
    h("button", { class: "btn danger", style: "width:44px;padding:0", title: "Delete this profile", "aria-label": "Delete this profile", onclick: async () => {
      if (!(await confirmBox("Delete profile", `Delete "${pe.saved.name}"? Your mods are not touched.`))) return;
      try { await call("delete_profiles", { ids: [pe.id] }); toast("Profile deleted"); pe = null; go("profiles"); } catch (e) { toast(String(e), "fail"); }
    } }, icon("trash")));
  renderProfileMods();
  const active = total - pe.off.size;
  $("#pd-under").textContent = `Profile under edit: ${pe.saved.name} - ${active} of ${total} mods active${peDirty() ? " - unsaved changes" : ""}`;
}
function renderProfileMods() {
  const q = $("#pd-search").value.trim().toLowerCase();
  const info = (id, s) => ui.mods.find((m) => m.id === id && m.source === s);
  const items = [...pe.ws.map((id) => ({ s: "workshop", id })), ...pe.lo.map((id) => ({ s: "local", id }))].map((x) => ({ ...x, m: info(x.id, x.s) }));
  const dep = new Set(); if ($("#pd-deps").checked) for (const x of items) for (const d of x.m?.deps || []) if (!items.some((y) => y.id === d)) dep.add(d);
  for (const d of dep) items.push({ s: "workshop", id: d, m: info(d, "workshop"), dependencyOnly: true });
  const shown = items.filter((x) => !q || (x.m?.name || x.id).toLowerCase().includes(q) || x.id.includes(q));
  const box = $("#pd-mods");
  if (!shown.length) { box.replaceChildren(h("div", { class: "empty-state", style: "grid-column:1/-1" }, icon("mods", "big-ico"), h("h3", {}, "No mods in this profile"), h("p", { class: "muted" }, "Use Add Mod to put installed mods into it."))); return; }
  box.replaceChildren(...shown.map((x, i) => {
    const m = x.m || { id: x.id, name: x.id, source: x.s, enabled: false, allowed: true, deps: [] };
    const on = !pe.off.has(x.id);
    const state = x.dependencyOnly ? "Auto dependency" : !x.m ? "Not installed" : on ? "Active in profile" : "Inactive in profile";
    let sw = null;
    if (!x.dependencyOnly) {
      const cb = h("input", { type: "checkbox", "aria-label": "Active in profile" }); cb.checked = on;
      cb.addEventListener("click", (e) => e.stopPropagation());
      cb.addEventListener("change", () => { cb.checked ? pe.off.delete(x.id) : pe.off.add(x.id); renderProfilePage(); });
      sw = h("label", { class: "switch" }, cb, h("i"));
    }
    const card = h("div", { class: "mod-card", style: `--i:${Math.min(i, 24)}` },
      h("div", { style: "position:relative" }, h("span", { class: "tagline" }, x.s === "workshop" ? "WORKSHOP" : "LOCAL"), thumb(m)),
      h("div", { class: "name", title: m.name }, m.name), h("div", { class: "meta" }, x.id),
      h("div", { class: "pd-state" }, state),
      h("div", { class: "mod-foot" },
        x.m ? h("button", { class: "btn secondary sm", onclick: (e) => { e.stopPropagation(); ui.selMod = x.m; go("mods"); pickMod(x.m); } }, "Details") : h("span"),
        !x.dependencyOnly ? h("button", { class: "btn danger sm", onclick: (e) => { e.stopPropagation(); if (x.s === "workshop") pe.ws = pe.ws.filter((i2) => i2 !== x.id); else pe.lo = pe.lo.filter((i2) => i2 !== x.id); pe.off.delete(x.id); renderProfilePage(); } }, "Remove") : h("span"),
        sw));
    return card;
  }));
}
async function reloadCheckDeps() {
  await loadModsData();
  const inProfile = new Set([...pe.ws, ...pe.lo]);
  const need = new Map();
  for (const id of inProfile) { const m = ui.mods.find((x) => x.id === id); for (const d of m?.deps || []) if (!inProfile.has(d)) (need.get(d) || need.set(d, []).get(d)).push(m.name); }
  renderProfilePage();
  if (!need.size) return toast("Reloaded. Every dependency is already in this profile");
  const have = (id) => ui.mods.find((x) => x.id === id && x.source === "workshop");
  const addable = [...need.keys()].filter(have);
  const lines = [...need].map(([id, by]) => h("div", { class: "row", style: "grid-template-columns:minmax(0,1fr) auto" }, h("div", { style: "min-width:0" }, h("b", { class: "trunc" }, have(id)?.name || id), h("p", {}, "Needed by " + by.join(", "))), h("span", { class: "pill" }, have(id) ? "Installed" : "Not installed")));
  const r = await openModal({ title: "Missing Dependencies", sub: `${need.size} ${need.size === 1 ? "mod is" : "mods are"} needed by this profile.`, iconName: "mods",
    body: h("div", { class: "rows static", style: "max-height:320px;overflow:auto" }, lines),
    actions: [{ label: "Close", value: null }, ...(addable.length ? [{ label: `Add ${addable.length} installed`, cls: "primary", run: (c) => c(true) }] : [])] });
  if (r) { for (const id of addable) pe.ws.push(id); renderProfilePage(); toast("Dependencies added. Save to keep them"); }
}
async function addModsToEdit() {
  const free = ui.mods.filter((m) => !(m.source === "workshop" ? pe.ws : pe.lo).includes(m.id));
  if (!free.length) return toast("Every installed mod is already in this profile", "fail");
  const chosen = new Set();
  const rows = free.map((m) => { const r = h("div", { class: "row", style: "grid-template-columns:minmax(0,1fr)" }, h("b", { class: "trunc" }, m.name));
    r.addEventListener("click", () => { const k = m.source + ":" + m.id; chosen.has(k) ? chosen.delete(k) : chosen.add(k); r.classList.toggle("sel"); }); return r; });
  const picked = await openModal({ title: "Add Mods", sub: "Pick the mods to add to " + pe.saved.name, iconName: "plus",
    body: h("div", { class: "rows static", style: "max-height:320px;overflow:auto" }, rows),
    actions: [{ label: "Cancel", value: null }, { label: "Add", cls: "primary", run: (c) => c([...chosen]) }] });
  if (picked) { for (const k of picked) { const [s, ...r] = k.split(":"); (s === "workshop" ? pe.ws : pe.lo).push(r.join(":")); } renderProfilePage(); }
}
$("#pd-search").addEventListener("input", () => pe && renderProfileMods());
$("#pd-deps").addEventListener("change", () => pe && renderProfileMods());
async function applyProfile(p) {
  try {
    const msg = await call("apply_profile", { id: p.id });
    toast(msg);
    await loadModsData(); await loadProfilesData(); renderProfiles(); renderPlay();
    return true;
  } catch (e) { toast(String(e), "fail"); return false; }
}
$("#prof-search").addEventListener("input", renderProfiles);
$("#btn-add-profile").addEventListener("click", async () => {
  let pick = PROFILE_ICONS[0];
  const name = h("input", { type: "text", placeholder: "Enter a profile name", maxlength: "60" });
  const notes = h("textarea", { placeholder: "Optional notes", maxlength: "300" });
  const all = h("input", { type: "checkbox" });
  const err = h("div", { class: "field-err" });
  const picks = PROFILE_ICONS.map((n) => {
    const b = h("button", { type: "button", class: n === pick ? "on" : "", "aria-label": n, onclick: () => { pick = n; picks.forEach((x) => x.classList.toggle("on", x === b)); } }, icon(n));
    return b;
  });
  const body = h("div", { style: "display:grid;gap:14px" },
    h("div", { class: "field" }, h("b", {}, "Profile name"), name),
    h("div", { class: "field" }, h("b", {}, "Notes"), notes),
    h("div", { class: "field" }, h("b", {}, "Profile icon"), h("div", { class: "icon-pick" }, picks)),
    h("label", { class: "check-inline" }, all, "Activate all mods"),
    h("p", { class: "muted" }, "Without that option, the profile saves the mods that load on start right now."), err);
  const r = await openModal({
    title: "Create Profile", sub: "Save a new profile from your current mod selection.", body,
    actions: [{ label: "Cancel", value: null }, { label: "Create Profile", cls: "primary", run: async (close) => {
      try { const p = await call("create_profile", { name: name.value, notes: notes.value, icon: pick, all: all.checked }); close(p); }
      catch (e) { err.textContent = String(e); }
    } }],
  });
  if (r) { toast(`Profile "${r.name}" created`); loadProfiles(); }
});
$("#btn-del-profiles").addEventListener("click", async () => {
  const ids = [...ui.selProfiles];
  if (!ids.length) return toast("Select a profile first", "fail");
  if (!(await confirmBox("Delete profiles", `Delete ${ids.length} ${ids.length === 1 ? "profile" : "profiles"}? Your mods are not touched.`))) return;
  try { await call("delete_profiles", { ids }); ui.selProfiles.clear(); toast("Profiles deleted"); loadProfiles(); } catch (e) { toast(String(e), "fail"); }
});
async function doExport(ids) {
  try {
    const path = await call("export_profiles", { ids });
    toast("Exported to " + path);
    call("open_folder", { kind: "exports" }).catch(() => {});
  } catch (e) { toast(String(e), "fail"); }
}
$("#btn-export-sel").addEventListener("click", () => ui.selProfiles.size ? doExport([...ui.selProfiles]) : toast("Select a profile first", "fail"));
$("#btn-export-all").addEventListener("click", () => doExport([]));
$("#btn-import").addEventListener("click", async () => {
  const path = h("input", { type: "text", placeholder: "Paste the path of a profile export (.json)" });
  const err = h("div", { class: "field-err" });
  const r = await openModal({
    title: "Import Profiles", sub: "Add profiles from an export file.", iconName: "down",
    body: h("div", { style: "display:grid;gap:12px" }, h("div", { class: "field" }, h("b", {}, "File path"), path),
      h("button", { class: "btn secondary sm", style: "justify-self:start", onclick: () => call("open_folder", { kind: "exports" }).catch(() => {}) }, icon("folder"), "Open exports folder"), err),
    actions: [{ label: "Cancel", value: null }, { label: "Import", cls: "primary", run: async (close) => {
      try { close(await call("import_profiles", { path: path.value })); } catch (e) { err.textContent = String(e); }
    } }],
  });
  if (r != null) { toast(`Imported ${r} ${r === 1 ? "profile" : "profiles"}`); loadProfiles(); }
});

// ---------- servers ----------
async function loadServers() {
  if (ui.srvLoading) return;
  ui.srvLoading = true;
  $("#btn-srv-refresh").disabled = true;
  $("#srv-status").textContent = "Asking Steam for public lobbies...";
  $("#servers").replaceChildren(...Array.from({ length: 8 }, () => h("div", { class: "skeleton" })));
  try {
    const r = await call("load_servers");
    ui.servers = r.servers || [];
    ui.srvStatus = r.status || "";
  } catch (e) { ui.servers = []; ui.srvStatus = "Server refresh failed: " + e; }
  ui.srvLoaded = Date.now();
  ui.srvLoading = false;
  $("#btn-srv-refresh").disabled = false;
  renderServers();
}
function renderServers() {
  const q = $("#srv-search").value.trim().toLowerCase();
  const pass = $("#srv-pass").checked, modded = $("#srv-modded").checked;
  const shown = ui.servers.filter((s) => (pass || !s.is_password_protected) && (!modded || s.is_modded)
    && (!q || [s.name, s.creator_name, s.scenario_name].some((t) => (t || "").toLowerCase().includes(q))));
  $("#srv-status").textContent = ui.srvStatus;
  $("#srv-count").textContent = `${shown.length} shown / ${ui.servers.length} total`;
  const box = $("#servers");
  if (!shown.length) {
    box.replaceChildren(h("div", { class: "empty-state", style: "grid-column:1/-1" }, icon("server", "big-ico"), h("h3", {}, ui.servers.length ? "No servers match" : "No servers right now"),
      h("p", { class: "muted" }, ui.servers.length ? "Try a different search or filter." : (ui.srvStatus || "Press Refresh to ask Steam again."))));
    return;
  }
  box.replaceChildren(...shown.map((s, i) => {
    const t = h("div", { class: "thumb" }, h("span", { class: "letter" }, (s.name.match(/[A-Za-z0-9]/) || ["?"])[0].toUpperCase()));
    if (s.thumb) { const img = h("img", { alt: "", src: s.thumb, referrerpolicy: "no-referrer" }); img.addEventListener("load", () => img.classList.add("in")); t.append(img); }
    const flags = h("div", { class: "srv-flags" }, s.is_password_protected ? h("span", { class: "tagline", style: "position:static" }, "PASSWORD") : null, s.is_dedicated ? h("span", { class: "tagline", style: "position:static" }, "DEDICATED") : null);
    return h("div", { class: "srv-card", style: `--i:${Math.min(i, 16)}` },
      h("div", { style: "position:relative" }, flags, t),
      h("div", { class: "name", title: s.name }, s.name),
      h("div", { class: "sub", title: `${s.creator_name} - ${s.scenario_name}` }, `by ${s.creator_name} - ${s.scenario_name}`),
      h("div", { class: "srv-foot" },
        h("button", { class: "btn secondary sm", onclick: () => call("open_url", { url: `steam://joinlobby/667970/${s.lobby_id}/${s.creator_steam_id}` }).then(() => toast("Asked Steam to join " + s.name)).catch((e) => toast(String(e), "fail")) }, "Open"),
        h("button", { class: "btn secondary sm", title: "Save the server's required mods as a profile", onclick: () => packServer(s) }, "Pack"),
        h("span", { class: "grow" }, `${s.current_players}/${s.max_players} - ${s.is_modded ? "Modded" : "Vanilla"}`)));
  }));
}
async function packServer(s) {
  const ids = s.requirements.map((r) => r.workshop_id);
  if (!ids.length) return toast("This server needs no mods", "fail");
  const have = new Set(ui.mods.map((m) => m.id));
  const missing = ids.filter((id) => !have.has(id)).length;
  try {
    const p = await call("create_profile_ids", { name: s.name, notes: `Mods required by ${s.name}`, icon: "globe", workshop: ids });
    toast(missing ? `Profile "${p.name}" saved. ${missing} of ${ids.length} mods are not installed yet.` : `Profile "${p.name}" saved with ${ids.length} mods.`);
  } catch (e) { toast(String(e), "fail"); }
}
$("#btn-srv-refresh").addEventListener("click", loadServers);
$("#srv-search").addEventListener("input", renderServers);
$("#srv-pass").addEventListener("change", renderServers);
$("#srv-modded").addEventListener("change", renderServers);

// ---------- mods ----------
async function enrichMods() {
  const ids = ui.mods.filter((m) => m.source === "workshop").map((m) => m.id);
  if (!ids.length) return;
  let info;
  try { info = await call("workshop_details", { ids }); } catch { return; }
  let changed = false;
  for (const m of ui.mods) {
    const d = info[m.id];
    if (!d) continue;
    m.wd = d;
    if (!m.has_title && d.title) { m.name = d.title; changed = true; }
    if (d.preview_url) changed = true;
  }
  ui.mods.sort((x, y) => x.name.toLowerCase().localeCompare(y.name.toLowerCase()));
  if (changed && ui.page === "mods") { renderMods(); if (ui.selMod) showMod(ui.selMod); }
}
async function loadModsData() {
  try { ui.mods = (await call("list_mods")).filter((m) => m.source !== "workshop" || !gone.has(m.id)); } catch { ui.mods = []; }
  enrichMods();
  try { ui.missing = await call("missing_mods"); } catch { ui.missing = []; }
}
async function loadMods() {
  if (!ui.mods.length) $("#mods").replaceChildren(...Array.from({ length: 8 }, () => h("div", { class: "skeleton" })));
  await loadModsData();
  renderMods();
  renderPlay();
}
const previews = new Map();
const io = new IntersectionObserver((entries) => {
  for (const en of entries) {
    if (!en.isIntersecting) continue;
    io.unobserve(en.target);
    fillThumb(en.target, en.target.dataset.id, en.target.dataset.src);
  }
}, { root: $("#main"), rootMargin: "200px" });
// Workshop pictures can be many megabytes. Each one is shrunk to card size once, two at a time,
// so scrolling only ever draws small images.
const small = new Map(), waiting = [];
let shrinking = 0;
async function shrink(url) {
  if (!url.startsWith("data:")) return url.includes("?") ? url : url + "?imw=480&ima=fit";
  while (shrinking >= 2) await new Promise((r) => waiting.push(r));
  shrinking++;
  try {
    const bitmap = await createImageBitmap(await (await fetch(url)).blob(), { resizeWidth: 480, resizeQuality: "medium" });
    const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
    canvas.getContext("2d").drawImage(bitmap, 0, 0);
    bitmap.close();
    return URL.createObjectURL(await canvas.convertToBlob({ type: "image/webp", quality: 0.82 }));
  } catch { return url; } finally { shrinking--; waiting.shift()?.(); }
}
async function fillThumb(box, id, source) {
  const key = source + ":" + id;
  if (!previews.has(key)) previews.set(key, call("mod_preview", { id, source }).catch(() => null));
  if (!small.has(key)) small.set(key, previews.get(key).then((full) => {
    const url = full || ui.mods.find((x) => x.id === id && x.source === source)?.wd?.preview_url;
    previews.set(key, Promise.resolve(null)); // the full-size copy is no longer needed
    return url ? shrink(url) : null;
  }));
  const url = await small.get(key);
  if (!url) { small.delete(key); previews.delete(key); return; }
  if (box.isConnected) { const img = h("img", { alt: "", decoding: "async", src: url }); box.append(img); requestAnimationFrame(() => img.classList.add("in")); box.querySelector(".letter")?.remove(); }
}
function thumb(m) {
  const box = h("div", { class: "thumb", "data-id": m.id, "data-src": m.source }, h("span", { class: "letter" }, (m.name.match(/[A-Za-z0-9]/) || ["?"])[0].toUpperCase()));
  io.observe(box);
  return box;
}
function renderMods() {
  const q = $("#mod-search").value.trim().toLowerCase();
  const shown = ui.mods.filter((m) => {
    if (q && !m.name.toLowerCase().includes(q) && !m.id.includes(q)) return false;
    const f = ui.modFilter;
    if (f === "on") return m.enabled;
    if (f === "off") return !m.enabled;
    if (f === "fav") return FAVS.has(favKey(m));
    if (f.startsWith("cat:")) return modCategory(m) === f.slice(4);
    return true;
  });
  const on = ui.mods.filter((m) => m.enabled).length;
  $("#pill-total").textContent = "Total: " + ui.mods.length;
  $("#pill-on").textContent = "Enabled: " + on;
  const mb = $("#missing-bar"); mb.hidden = !ui.missing.length;
  if (ui.missing.length) { $("#miss-title").textContent = `Missing Mods (${ui.missing.length})`; $("#miss-sub").textContent = `${ui.missing.length} IDs missing locally`; }
  const list = $("#mods");
  if (!shown.length) {
    list.replaceChildren(h("div", { class: "empty-state", style: "grid-column:1/-1" }, icon("mods", "big-ico"), h("h3", {}, ui.mods.length ? "No mods match" : "No mods found"), h("p", { class: "muted" }, ui.mods.length ? "Try a different search or filter." : "Subscribe to mods in the Steam Workshop, or put a mod folder into the game's Mod Loader folder.")));
    return;
  }
  list.replaceChildren(...shown.map((m, i) => {
    const box = h("input", { type: "checkbox", disabled: !m.allowed, "aria-label": "Load " + m.name + " on start" });
    box.checked = m.enabled;
    box.addEventListener("click", (e) => e.stopPropagation());
    box.addEventListener("change", async () => {
      try {
        await call("set_load_on_start", { id: m.id, source: m.source, enabled: box.checked });
        m.enabled = box.checked;
        $("#pill-on").textContent = "Enabled: " + ui.mods.filter((x) => x.enabled).length;
        if (ui.selMod === m) showMod(m);
        renderPlay();
      } catch (e) { box.checked = !box.checked; toast(String(e), "fail"); }
    });
    const card = h("div", { class: "mod-card" + (ui.selMod === m ? " sel" : ""), tabindex: "0", style: `--i:${Math.min(i, 24)}` },
      h("div", { style: "position:relative" }, h("span", { class: "tagline" }, m.source === "workshop" ? "WORKSHOP" : "LOCAL"), thumb(m)),
      h("div", { class: "name", title: m.name }, m.name),
      h("div", { class: "meta" }, m.id),
      h("div", { class: "mod-foot" }, h("button", { class: "btn secondary sm", onclick: (e) => { e.stopPropagation(); pickMod(m); } }, "Details"),
        h("div", { style: "display:flex;gap:8px;align-items:center" }, (() => { const f = h("button", { class: "fav" + (FAVS.has(favKey(m)) ? " on" : ""), title: "Favorite", "aria-label": "Favorite" }, icon("star")); f.addEventListener("click", (e) => { e.stopPropagation(); const k = favKey(m); FAVS.has(k) ? FAVS.delete(k) : FAVS.add(k); localStorage.setItem("favs", JSON.stringify([...FAVS])); f.classList.toggle("on", FAVS.has(k)); }); return f; })(), h("label", { class: "switch", title: m.allowed ? "Load on start" : "This mod cannot load on start" }, box, h("i")))));
    card.addEventListener("click", () => pickMod(m));
    card.addEventListener("keydown", (e) => { if (e.key === "Enter") pickMod(m); });
    return card;
  }));
}
function pickMod(m) { ui.selMod = m; ui.detailsOpen = true; showMod(m); $$(".mod-card").forEach((c) => c.classList.toggle("sel", c.querySelector(".name")?.title === m.name)); }
function setDetails(open) {
  ui.detailsOpen = open;
  $("#mods-grid").classList.toggle("has-details", open);
  $("#mod-details").classList.toggle("open", open);
  $("#btn-toggle-details").classList.toggle("flip", open);
}
function cleanDesc(t) {
  return String(t || "")
    .replace(/\[img\][\s\S]*?\[\/img\]/gi, "")
    .replace(/\[url=[^\]]*\]([\s\S]*?)\[\/url\]/gi, "$1")
    .replace(/\[\/?(h[1-6]|olist|list|table|tr|td|th|hr|quote|code|noparse|spoiler|previewyoutube)[^\]]*\]/gi, "\n")
    .replace(/\[\*\]/g, "• ")
    .replace(/\[\/?[a-z]+[^\]]*\]/gi, "")
    .replace(/\r/g, "").replace(/\n{3,}/g, "\n\n").trim();
}
function showMod(m) {
  const wd = m.wd || {};
  const sizeDd = h("dd", {}, wd.file_size ? fmtBytes(wd.file_size) : "Calculating...");
  if (!wd.file_size) call("mod_size", { id: m.id, source: m.source }).then((n) => { sizeDd.textContent = n ? fmtBytes(n) : "Unknown"; }).catch(() => { sizeDd.textContent = "Unknown"; });
  const authorDd = h("dd", {}, m.author || (wd.creator ? "Loading..." : "Unknown"));
  if (!m.author && wd.creator) call("steam_user_name", { id: wd.creator }).then((n) => { authorDd.textContent = n || "Unknown"; }).catch(() => { authorDd.textContent = "Unknown"; });
  const text = cleanDesc(wd.description) || cleanDesc(m.description) || "This mod has no description.";
  const desc = h("div", { class: "md-desc clamped" }, text);
  const more = h("button", { class: "more-btn", hidden: true }, "Show more");
  more.addEventListener("click", () => { const open = desc.classList.toggle("clamped"); more.textContent = open ? "Show more" : "Show less"; });
  requestAnimationFrame(() => { more.hidden = !(desc.scrollHeight > desc.clientHeight + 2); });
  const rows = [
    [m.source === "workshop" ? "Workshop ID" : "Folder", h("dd", { class: "mono" }, m.id)],
    ["Author", authorDd],
    ["Source", h("dd", {}, m.source === "workshop" ? "Steam Workshop" : "Local mod")],
  ];
  if (m.version) rows.push(["Version", h("dd", {}, m.version)]);
  rows.push(["Assembly", h("dd", { class: "mono" }, m.dll || "none")], ["Size", sizeDd], ["Updated", h("dd", {}, fmtDate(wd.updated || m.updated))]);
  if (wd.subscriptions) rows.push(["Subscribers", h("dd", {}, wd.subscriptions.toLocaleString())]);
  rows.push(["Dependencies", h("dd", {}, m.deps.length ? m.deps.join(", ") : "None")], ["Load on start", h("dd", {}, !m.allowed ? "Not allowed by this mod" : m.enabled ? "Enabled" : "Disabled")]);
  $("#md-body").replaceChildren(
    thumb(m),
    h("div", { class: "md-name" }, m.name),
    ...(wd.missing ? [h("div", { class: "msg fail", style: "margin:0" }, "Steam no longer lists this Workshop item. The local copy still works.")] : []),
    h("dl", { class: "kv" }, rows.flatMap(([k, dd]) => [h("dt", {}, k), dd])),
    desc, more,
    h("div", { class: "md-actions" },
      m.source === "workshop"
        ? h("button", { class: "btn secondary", onclick: () => call("open_url", { url: "https://steamcommunity.com/sharedfiles/filedetails/?id=" + m.id }).catch((e) => toast(String(e), "fail")) }, icon("ext"), "Open Workshop")
        : h("button", { class: "btn secondary", onclick: () => call("open_folder", { kind: "game" }).catch(() => {}) }, icon("folder"), "Game Folder"),
      h("button", { class: "btn secondary", onclick: () => addToProfile(m) }, icon("plus"), "Add To Profile"),
      h("button", { class: "btn danger", style: "grid-column:1/-1", onclick: () => deleteMod(m) }, icon("trash"), m.source === "workshop" ? "Unsubscribe" : "Delete Mod")));
  setDetails(true);
}
async function addToProfile(m) {
  await loadProfilesData();
  if (!ui.profiles.length) return toast("Create a profile first on the Profiles page", "fail");
  let chosen = null;
  const err = h("div", { class: "field-err" });
  const rows = ui.profiles.map((p) => {
    const row = h("div", { class: "row", style: "grid-template-columns:42px minmax(0,1fr)" }, h("div", { class: "avatar" }, icon(p.icon || "users")), h("b", {}, p.name));
    row.addEventListener("click", () => { chosen = p; rows.forEach((x) => x.classList.toggle("sel", x === row)); });
    return row;
  });
  const r = await openModal({
    title: "Add To Profile", sub: m.name, iconName: "users",
    body: h("div", { style: "display:grid;gap:10px;max-height:300px;overflow:auto" }, h("div", { class: "rows" }, rows), err),
    actions: [{ label: "Cancel", value: null }, { label: "Add", cls: "primary", run: async (close) => {
      if (!chosen) { err.textContent = "Pick a profile"; return; }
      try { await call("add_mod_to_profile", { id: chosen.id, mod_id: m.id, source: m.source }); close(chosen); } catch (e) { err.textContent = String(e); }
    } }],
  });
  if (r) toast(`Added to "${r.name}"`);
}
const gone = new Set(); // unsubscribed this session; Steam removes the folders a little later
async function runUnsubscribe(ids) {
  toast(`Asking Steam to unsubscribe ${ids.length} ${ids.length === 1 ? "mod" : "mods"}...`);
  let done;
  try { done = await call("unsubscribe_mods", { ids }); } catch (e) { toast(String(e), "fail"); return null; }
  for (const id of done) {
    const m = ui.mods.find((x) => x.id === id && x.source === "workshop");
    if (m?.enabled) await call("set_load_on_start", { id, source: "workshop", enabled: false }).catch(() => {});
    gone.add(id);
  }
  if (ui.selMod && gone.has(ui.selMod.id)) { ui.selMod = null; setDetails(false); }
  await loadModsData();
  if (ui.page === "mods") renderMods();
  const left = ids.length - done.length;
  toast(left ? `${done.length} unsubscribed. Steam did not confirm ${left}; try those again.` : `Unsubscribed ${done.length} ${done.length === 1 ? "mod" : "mods"}`, left ? "fail" : undefined);
  return done;
}
async function unsubscribeMod(m) {
  const needers = ui.mods.filter((x) => x.enabled && x.deps.includes(m.id)).map((x) => x.name);
  const warn = needers.length ? ` These enabled mods depend on it: ${needers.join(", ")}.` : "";
  if (!(await confirmBox("Unsubscribe mod", `Steam will unsubscribe "${m.name}" and remove its files.${warn} You can subscribe again in the Workshop.`, "Unsubscribe", true))) return;
  await runUnsubscribe([m.id]);
}
async function unsubscribePack() {
  await loadProfilesData();
  await loadModsData();
  const installed = pe.ws.filter((id) => ui.mods.some((m) => m.id === id && m.source === "workshop"));
  if (!installed.length) return toast("None of this profile's Workshop mods are installed", "fail");
  const others = new Set(ui.profiles.filter((p) => p.id !== pe.id).flatMap((p) => p.workshop));
  const shared = installed.filter((id) => others.has(id));
  const keep = h("input", { type: "checkbox" }); keep.checked = true;
  const drop = h("input", { type: "checkbox" });
  const count = h("b");
  const picked = () => installed.filter((id) => !keep.checked || !others.has(id));
  const update = () => { const n = picked().length; count.textContent = `${n} ${n === 1 ? "mod" : "mods"} will be unsubscribed`; };
  keep.addEventListener("change", update);
  update();
  const names = installed.map((id) => ui.mods.find((m) => m.id === id && m.source === "workshop").name).sort((a, b) => a.localeCompare(b));
  const body = h("div", { style: "display:grid;gap:12px" }, count,
    h("div", { class: "rows static", style: "max-height:220px;overflow:auto" }, names.map((n) => h("div", { class: "row", style: "grid-template-columns:minmax(0,1fr);cursor:default" }, h("span", { class: "trunc" }, n)))),
    shared.length ? h("label", { class: "check-inline" }, keep, `Keep the ${shared.length} that other profiles also use`) : null,
    h("label", { class: "check-inline" }, drop, "Also delete this profile"));
  const ok = await openModal({ title: "Unsubscribe mod pack", sub: `Steam removes the files of "${pe.saved.name}". Local mods stay.`, iconName: "trash", body,
    actions: [{ label: "Cancel", value: false }, { label: "Unsubscribe", cls: "danger", value: true }] });
  if (ok !== true) return;
  const ids = picked();
  if (!ids.length) return toast("Every mod here is used by another profile", "fail");
  const done = await runUnsubscribe(ids);
  if (done && drop.checked && done.length === ids.length) {
    try { await call("delete_profiles", { ids: [pe.id] }); pe = null; go("profiles"); } catch (e) { toast(String(e), "fail"); }
  } else if (done && pe) renderProfilePage();
}
async function deleteMod(m) {
  if (m.source === "workshop") return unsubscribeMod(m);
  if (!(await confirmBox("Delete mod", `"${m.name}" will be moved to the launcher's trash folder. You can bring it back from there.`, "Move to trash"))) return;
  try { toast(await call("remove_local_mod", { id: m.id })); ui.selMod = null; setDetails(false); loadMods(); if (localStorage.getItem("steamAfter") === "1") call("open_url", { url: "https://steamcommunity.com/app/3018410/workshop/" }).catch(() => {}); } catch (e) { toast(String(e), "fail"); }
}
$("#mod-search").addEventListener("input", renderMods);
const FAVS = new Set(JSON.parse(localStorage.getItem("favs") || "[]"));
const favKey = (m) => m.source + ":" + m.id;
const CATS = { Aircraft: /aircraft|plane|jet|f-?\d|su-?\d|mig|helicopter|ah-|uh-|ef-|a-10|cockpit|vtol/i, Weapons: /weapon|missile|bomb|gun|rocket|ammo|cannon|munition|aim-?\d/i, Vehicles: /vehicle|tank|ship|boat|carrier|truck|sam\b|radar|npc|ground/i, "Maps & Scenarios": /map|scenario|island|terrain|campaign|mission/i, "Tools & UI": /tool|ui\b|hud|menu|binds?|input|settings|api|library|lib\b|framework|helper|debug|multiplayer|sound|audio|music/i };
function modCategory(m) { const t = m.name + " " + (m.description || ""); for (const [k, re] of Object.entries(CATS)) if (re.test(t)) return k; return "Other"; }
const FILTERS = [["all", "All Mods"], ["fav", "Favorites"], null, ...Object.keys(CATS).map((k) => ["cat:" + k, k]), ["cat:Other", "Other"], null, ["on", "Enabled"], ["off", "Disabled"]];
function closeMenus() { $$(".menu.open").forEach((m) => m.classList.remove("open")); }
document.addEventListener("click", (e) => { if (!e.target.closest(".menu-wrap")) closeMenus(); });
function buildFilterMenu() {
  const menu = $("#filter-menu");
  menu.replaceChildren(h("div", { class: "kick" }, "FILTER MODS"), ...FILTERS.map((f) => f ? h("button", { class: "btn secondary" + (ui.modFilter === f[0] ? " on" : ""), onclick: () => { ui.modFilter = f[0]; $("#filter-label").textContent = f[1]; closeMenus(); buildFilterMenu(); renderMods(); } }, f[1]) : h("hr", { style: "border:0;border-top:1px solid var(--border);width:100%;margin:2px 0" })),
    h("p", { class: "muted", style: "font-size:11px;padding:4px 6px 0" }, "Categories are inferred from names and descriptions."));
}
$("#btn-filter").addEventListener("click", () => { const open = !$("#filter-menu").classList.contains("open"); closeMenus(); buildFilterMenu(); $("#filter-menu").classList.toggle("open", open); });
$("#btn-more").addEventListener("click", () => {
  const open = !$("#more-menu").classList.contains("open"); closeMenus();
  const allOn = ui.mods.length && ui.mods.every((m) => m.enabled || !m.allowed);
  $("#more-menu").replaceChildren(
    h("button", { class: "btn secondary", onclick: () => { closeMenus(); toggleAllMods(!allOn); } }, allOn ? "Disable All Mods" : "Enable All Mods"),
    h("button", { class: "btn secondary", onclick: async () => { closeMenus(); await loadMods(); toast("Rescanned your mods"); } }, "Rescan Mods"),
    h("button", { class: "btn warning", onclick: () => { closeMenus(); dupeCleaner(); } }, "Dupe Cleaner"));
  $("#more-menu").classList.toggle("open", open);
});
async function toggleAllMods(on) {
  if (!on && !(await confirmBox("Disable all mods", "Every mod will stop loading on start. You can switch them back on one by one.", "Disable all"))) return;
  try {
    for (const m of ui.mods) if (m.allowed && m.enabled !== on) await call("set_load_on_start", { id: m.id, source: m.source, enabled: on });
    await loadMods(); toast(on ? "All mods enabled" : "All mods disabled");
  } catch (e) { toast(String(e), "fail"); }
}
function dupeCleaner() {
  const groups = {};
  for (const m of ui.mods) (groups[m.name.toLowerCase()] ||= []).push(m);
  const dups = Object.values(groups).filter((g) => g.length > 1);
  if (!dups.length) return toast("No duplicate mods found");
  openModal({ title: "Dupe Cleaner", sub: `${dups.length} mod ${dups.length === 1 ? "name appears" : "names appear"} more than once.`, iconName: "mods",
    body: h("div", { class: "rows static", style: "max-height:340px;overflow:auto" }, dups.flatMap((g) => g.map((m) => h("div", { class: "row", style: "grid-template-columns:minmax(0,1fr) auto" },
      h("div", { style: "min-width:0" }, h("b", { class: "trunc" }, m.name), h("p", {}, (m.source === "workshop" ? "Workshop " : "Local ") + m.id)),
      h("button", { class: "btn danger sm", onclick: () => { deleteMod(m); } }, m.source === "workshop" ? "Unsubscribe" : "Delete"))))),
    actions: [{ label: "Close", value: null }] });
}
$("#btn-miss-next").addEventListener("click", () => { const id = ui.missing.find((i) => /^\d+$/.test(i)); if (id) call("open_url", { url: "https://steamcommunity.com/sharedfiles/filedetails/?id=" + id }).catch((e) => toast(String(e), "fail")); else toast("The missing mods are local ones with no Workshop page", "fail"); });
$("#btn-toggle-details").addEventListener("click", () => { if (!ui.selMod && !ui.detailsOpen) return toast("Pick a mod to see its details"); setDetails(!ui.detailsOpen); });
$("#btn-add-mods").addEventListener("click", () => call("open_url", { url: "https://steamcommunity.com/app/3018410/workshop/" }).catch((e) => toast(String(e), "fail")));
$("#md-body").replaceChildren(h("div", { class: "md-empty" }, "Select a mod to see its details."));

// ---------- backups ----------
async function loadBackups() {
  try { ui.backups = await call("list_backups"); } catch { ui.backups = []; }
  if (!ui.backups.some((b) => b.name === ui.selBackup)) ui.selBackup = null;
  renderBackups();
}
function renderBackups(anim = true) {
  const list = $("#backups");
  list.classList.toggle("static", !anim);
  $("#bk-status").textContent = ui.backups.length ? `${ui.backups.length} backups. The launcher also saves one automatically before every change to Load on Start.` : "";
  if (!ui.backups.length) {
    list.replaceChildren(h("div", { class: "empty-state" }, icon("archive", "big-ico"), h("h3", {}, "No backups yet"), h("p", { class: "muted" }, "Create a snapshot of which mods load on start, so you can return to it later.")));
    return;
  }
  list.replaceChildren(...ui.backups.slice(0, 200).map((b, i) => {
    const row = h("div", { class: "row" + (ui.selBackup === b.name ? " sel" : ""), style: `--i:${Math.min(i, 12)};grid-template-columns:42px minmax(0,1fr) auto` },
      h("div", { class: "avatar" }, icon("archive")),
      h("div", { style: "min-width:0" }, h("b", {}, fmtDate(b.created)), h("p", { class: "trunc" }, `${b.enabled} mods load on start, ${fmtBytes(b.size)}`)),
      h("div", { class: "meta" }, h("span", { class: "pill " + (b.kind === "manual" ? "red" : "") }, b.kind === "manual" ? "Manual" : "Automatic")));
    row.addEventListener("click", () => { ui.selBackup = b.name; renderBackups(false); });
    return row;
  }));
}
$("#btn-bk-refresh").addEventListener("click", loadBackups);
$("#btn-bk-create").addEventListener("click", async () => { try { toast("Backup created: " + await call("create_backup")); loadBackups(); } catch (e) { toast(String(e), "fail"); } });
$("#btn-bk-restore").addEventListener("click", async () => {
  if (!ui.selBackup) return toast("Select a backup first", "fail");
  try { toast(await call("restore_backup", { name: ui.selBackup })); await loadModsData(); loadBackups(); } catch (e) { toast(String(e), "fail"); }
});
$("#btn-bk-delete").addEventListener("click", async () => {
  if (!ui.selBackup) return toast("Select a backup first", "fail");
  if (!(await confirmBox("Delete backup", "This backup will be removed permanently."))) return;
  try { await call("delete_backup", { name: ui.selBackup }); ui.selBackup = null; toast("Backup deleted"); loadBackups(); } catch (e) { toast(String(e), "fail"); }
});

// ---------- logs ----------
async function loadLog() {
  try {
    const text = await call("read_log", { kind: $("#log-kind").value, lines: 800 });
    ui.logLines = text.split("\n");
  } catch (e) { ui.logLines = ["", "", "", String(e)]; }
  renderLog();
  const v = $("#log"); v.scrollTop = v.scrollHeight;
}
function renderLog() {
  const nodes = [];
  let visible = 0;
  ui.logLines.forEach((line, i) => {
    if (i < 2) { nodes.push(h("div", { class: "ln p" }, h("span", {}, line || " "))); return; }
    if (i === 2 && !line.trim()) return;
    const lvl = /\[ERR|error|exception|fatal|crash/i.test(line) ? "err" : /\[WARN|\[WRN|warn/i.test(line) ? "warn" : "info";
    if (!ui.logLvl[lvl]) return;
    visible++;
    nodes.push(h("div", { class: "ln " + (lvl === "err" ? "e" : lvl === "warn" ? "w" : "") }, h("span", {}, line || " ")));
  });
  $("#log").replaceChildren(...nodes);
  $("#log-count").textContent = "Visible entries: " + visible;
}
for (const c of $$(".chip")) c.addEventListener("click", () => { ui.logLvl[c.dataset.lvl] = !ui.logLvl[c.dataset.lvl]; c.classList.toggle("on", ui.logLvl[c.dataset.lvl]); c.setAttribute("aria-pressed", ui.logLvl[c.dataset.lvl]); renderLog(); });
$("#btn-log-refresh").addEventListener("click", loadLog);
$("#btn-log-delete").addEventListener("click", async () => {
  if (!(await confirmBox("Delete old logs", "Older launcher log files will be removed. The current log stays.", "Delete"))) return;
  try { const n = await call("delete_logs"); toast(n ? `Deleted ${n} old log ${n === 1 ? "file" : "files"}` : "No old logs to delete"); loadLog(); } catch (e) { toast(String(e), "fail"); }
});
$("#log-kind").addEventListener("change", loadLog);
$("#btn-open-logs").addEventListener("click", () => call("open_folder", { kind: $("#log-kind").value === "app" ? "applogs" : "logs" }).catch((e) => toast(String(e), "fail")));

// ---------- settings ----------
// ---------- updates from GitHub releases ----------
const update = { state: "idle", version: "", current: "" };
const autoUpdate = () => localStorage.getItem("autoupdate") !== "0";
const UPDATE_EVERY = 5 * 60 * 1000;
const flying = () => ui.game || Date.now() < ui.launchingUntil;
let announced = "";
/* One notice per version, so a check every five minutes does not nag. */
function announce(version) {
  if (announced === version) return;
  announced = version;
  toast(flying() ? `Version ${version} is available. It will not download while you play.` : `Version ${version} is available. Install it in Settings.`);
}
function renderUpdate() {
  const text = $("#update-text"), btn = $("#btn-update");
  const v = update.version;
  text.textContent = {
    idle: "The launcher looks for a new version on GitHub when it starts.",
    checking: "Looking for a new version...",
    current: "You have the newest version.",
    found: `Version ${v} is available.`,
    working: `Downloading version ${v}...`,
    ready: `Version ${v} is installed. It starts the next time you open the launcher.`,
    failed: update.error,
  }[update.state];
  btn.textContent = update.state === "ready" ? "Restart now" : update.state === "found" ? "Install update" : "Check for updates";
  btn.disabled = update.state === "checking" || update.state === "working";
}
async function installUpdate() {
  update.state = "working"; renderUpdate();
  try {
    update.version = await call("install_update");
    update.state = "ready";
    toast(`Updated to version ${update.version}. It starts the next time you open the launcher.`);
  } catch (e) { update.state = "failed"; update.error = String(e); }
  renderUpdate();
}
async function checkUpdate(manual) {
  if (["checking", "working", "ready"].includes(update.state)) return;
  const before = update.state;
  update.state = "checking"; renderUpdate();
  try {
    const found = await call("check_update");
    if (!found) update.state = "current";
    else {
      update.state = "found"; update.version = found.version;
      if (autoUpdate() && !flying()) return installUpdate();
      announce(found.version);
    }
  } catch (e) {
    // Being offline is normal; only a check the user asked for reports it.
    update.state = manual ? "failed" : before; update.error = String(e);
  }
  renderUpdate();
}
$("#set-update").checked = autoUpdate();
$("#set-update").addEventListener("change", (e) => {
  localStorage.setItem("autoupdate", e.target.checked ? "1" : "0");
  if (e.target.checked && update.state === "found" && !flying()) installUpdate();
});
$("#btn-update").addEventListener("click", () => (update.state === "ready" ? call("restart") : update.state === "found" ? installUpdate() : checkUpdate(true)));
renderUpdate();
setTimeout(() => checkUpdate(false), 2500);
setInterval(() => checkUpdate(false), UPDATE_EVERY);

async function renderSteamVersion() {
  const text = $("#steam-ver-text"), btn = $("#btn-steam-ver");
  let state = "missing";
  try { state = await call("steam_version"); } catch {}
  btn.hidden = state === "missing";
  text.textContent = state === "replaced" ? "Pressing Play in Steam opens this launcher. Steam's original is kept and can be put back."
    : state === "original" ? "Steam opens its original Mod Manager. You can have it open this launcher instead."
    : "VTOL VR Mod Loader was not found in Steam.";
  btn.textContent = state === "replaced" ? "Restore the original" : "Replace the Steam version";
  btn.onclick = async () => {
    btn.disabled = true;
    try {
      await call("set_steam_version", { replace: state !== "replaced" });
      toast(state === "replaced" ? "Steam's original Mod Manager is back" : "Steam now opens this launcher");
    } catch (e) { toast(String(e), "fail"); }
    btn.disabled = false;
    renderSteamVersion();
  };
}
function renderSettings() {
  renderSteamVersion();
  const s = ui.state;
  const rows = [["Game", s.game, "game"], ["Mod Loader", s.loader, "loader"], ["Steam", s.steam_exe, null], ["Load on Start", s.load_on_start, null], ["Launcher data", ui.info.data, "data"]];
  $("#set-paths").replaceChildren(...rows.map(([k, v, kind]) => h("div", { class: "tile" },
    h("div", { style: "display:flex;justify-content:space-between;align-items:center;gap:8px" }, h("span", { class: "muted" }, k),
      kind && v ? h("button", { class: "btn secondary sm", onclick: () => call("open_folder", { kind }).catch((e) => toast(String(e), "fail")) }, icon("folder"), "Open") : h("span")),
    h("code", {}, v || "not found"))));
  for (const r of $$("#set-vr input")) r.checked = r.value === ui.vr;
  $("#set-motion").checked = document.body.classList.contains("reduce");
  $("#set-confirm").checked = ui.confirm;
  $("#set-steam-after").checked = localStorage.getItem("steamAfter") === "1";
}
$("#set-steam-after").addEventListener("change", (e) => localStorage.setItem("steamAfter", e.target.checked ? "1" : "0"));
$("#btn-unused").addEventListener("click", async () => {
  await loadProfilesData();
  const used = new Set(ui.profiles.flatMap((p) => p.workshop));
  const cutoff = Date.now() / 1000 - 21 * 86400;
  const list = ui.mods.filter((m) => m.source === "workshop" && !used.has(m.id) && m.updated && m.updated < cutoff).sort((x, y) => x.updated - y.updated).slice(0, 20);
  if (!list.length) return toast("No unused Workshop mods found");
  openModal({ title: "Unused Workshop Mods", sub: `${list.length} not in any profile and older than 21 days. Open a mod's Workshop page to unsubscribe.`, iconName: "mods",
    body: h("div", { class: "rows static", style: "max-height:340px;overflow:auto" }, list.map((m) => h("div", { class: "row", style: "grid-template-columns:minmax(0,1fr) auto" },
      h("div", { style: "min-width:0" }, h("b", { class: "trunc" }, m.name), h("p", {}, "Updated " + fmtDate(m.updated))),
      h("button", { class: "btn secondary sm", onclick: () => call("open_url", { url: "https://steamcommunity.com/sharedfiles/filedetails/?id=" + m.id }).catch(() => {}) }, "Open Workshop")))),
    actions: [{ label: "Close", value: null }] });
});
for (const r of $$("#set-vr input")) r.addEventListener("change", () => setVr(r.value));
$("#set-motion").addEventListener("change", (e) => { document.body.classList.toggle("reduce", e.target.checked); localStorage.setItem("reduce", e.target.checked ? "1" : "0"); });
$("#set-confirm").addEventListener("change", (e) => { ui.confirm = e.target.checked; localStorage.setItem("confirm", ui.confirm ? "1" : "0"); });

// ---------- start ----------
if (localStorage.getItem("reduce") === "1") document.body.classList.add("reduce");
setDetails(false);
moveIndicator($("#tab-dashboard"), false);
$$("#page-dashboard .stack > *").forEach((el, i) => el.style.setProperty("--i", i));
renderPlay();
call("app_info").then((i) => { ui.info = i; renderSettings(); }).catch(() => {});
refreshDashboard();
document.fonts?.ready.then(() => moveIndicator($("#tab-" + ui.page), false));
