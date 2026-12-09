// ADBHelper remote page (spec §9). Talks only to api.php on this origin and
// exchanges sealed JSON with the PC. Every PC-provided string goes through
// textContent; nothing here parses HTML.
// Modules load with the same `?v=` as app.js (set by index.php), so a phone
// never mixes a new page with cached old modules.
const ASSET_VERSION = new URL(import.meta.url).search;
const { b64urlEncode, deriveKeys, open, seal, TO_PC, TO_PHONE } = await import(
  `./crypto.js${ASSET_VERSION}`
);
const { pickLang, translator } = await import(`./i18n.js${ASSET_VERSION}`);
const {
  awaitRefresh,
  checkAction,
  checkRoutine,
  onFormEdit,
  readActionForm,
  readRoutineForm,
  renderActionForm,
  renderRoutineForm,
  renderSettingsList,
  setFormDisabled,
} = await import(`./settings.js${ASSET_VERSION}`);

export const PAGE_PROTO = 1;

const API = "api.php";
const STORE_PREFIX = "adbhelper-remote:";
const WATCH_EVERY_MS = 20_000;
const ACK_TIMEOUT_MS = 15_000;
const NO_ANSWER_MS = 45_000;
// A challenge stays valid for at least 30 s after the PC sent it (spec §6.4).
const CHALLENGE_FRESH_MS = 30_000;
const GET_PAGE = 50;
const ACTIVE_DEFAULT_S = 1;
const ACTIVE_MIN_S = 1;
const ACTIVE_MAX_S = 10;
const BACKOFF_START_S = 2;
const BACKOFF_MAX_S = 60;
const RETRY_AFTER_MAX_S = 300;

// ---------------------------------------------------------------- activity view

function textNode(doc, tag, className, text) {
  const node = doc.createElement(tag);
  node.className = className;
  node.textContent = text;
  return node;
}

/**
 * Shows the PC's Activity panel: a card with the current or last game mode,
 * then one card per mode with "label value" rows, the running mode
 * highlighted. All texts come display-ready from the PC and are set as text.
 * Without a usable `activity` it shows `emptyText` (the PC's empty state).
 */
export function renderActivity(container, activity, emptyText) {
  const doc = container.ownerDocument;
  while (container.firstChild) container.removeChild(container.firstChild);
  const view = activity && typeof activity === "object" ? activity : null;

  const head = doc.createElement("div");
  head.className = "mode-card";
  if (view && isStr(view.header) && isStr(view.mode)) {
    head.appendChild(textNode(doc, "p", "mode-head", view.header));
    head.appendChild(textNode(doc, "p", view.mode_is_label === true ? "mode-name current" : "mode-name", view.mode));
    if (isStr(view.sub)) head.appendChild(textNode(doc, "p", "muted", view.sub));
  } else {
    head.appendChild(textNode(doc, "p", "mode-name", emptyText));
  }
  container.appendChild(head);

  const cards = view && Array.isArray(view.cards) ? view.cards : [];
  for (const card of cards) {
    if (!card || typeof card !== "object" || !isStr(card.label)) continue;
    const box = doc.createElement("div");
    box.className = card.active === true ? "mode-card active" : "mode-card";
    box.appendChild(textNode(doc, "p", card.active === true ? "mode-name current" : "mode-name", card.label));
    const metrics = doc.createElement("div");
    metrics.className = "metrics";
    for (const metric of Array.isArray(card.metrics) ? card.metrics : []) {
      if (!metric || !isStr(metric.label) || !isStr(metric.value)) continue;
      const row = doc.createElement("div");
      row.className = "metric";
      row.appendChild(textNode(doc, "span", "metric-label", metric.label));
      row.appendChild(textNode(doc, "span", "metric-value", metric.value));
      metrics.appendChild(row);
    }
    box.appendChild(metrics);
    if (isStr(card.note)) box.appendChild(textNode(doc, "p", "muted", card.note));
    container.appendChild(box);
  }
}

// ---------------------------------------------------------------- helpers

const isStr = (v) => typeof v === "string";
const now = () => performance.now();

function randomB64(bytes) {
  return b64urlEncode(globalThis.crypto.getRandomValues(new Uint8Array(bytes)));
}

function newDevLabel() {
  const b = globalThis.crypto.getRandomValues(new Uint8Array(2));
  return Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("").toUpperCase();
}

function storageGet(key) {
  try {
    const value = JSON.parse(localStorage.getItem(key) || "null");
    return value && typeof value === "object" ? value : null;
  } catch {
    return null;
  }
}

function storageSet(key, value) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Private mode or full storage: the page still works from the link.
  }
}

function secretFromHash(hash) {
  if (!isStr(hash) || hash.length < 2) return null;
  const k = new URLSearchParams(hash.slice(1)).get("k");
  return k === null ? null : k;
}

/** The most recently used stored PC, if any. */
function storedRecord() {
  let best = null;
  try {
    for (let i = 0; i < localStorage.length; i += 1) {
      const key = localStorage.key(i);
      if (!key || !key.startsWith(STORE_PREFIX)) continue;
      const rec = storageGet(key);
      if (rec && isStr(rec.k) && (!best || (rec.used || 0) > (best.used || 0))) best = rec;
    }
  } catch {
    return null;
  }
  return best;
}

/** Body of a poll. `r: "phone"` only feeds the relay's usage counts (numbers only). */
export function getRequest(box, after) {
  return { op: "get", box, after, r: "phone" };
}

class HttpError extends Error {
  constructor(status, retryAfter) {
    super(`HTTP ${status}`);
    this.status = status;
    this.retryAfter = retryAfter;
  }
}

async function api(body) {
  const res = await fetch(API, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
    cache: "no-store",
    credentials: "omit",
    referrerPolicy: "no-referrer",
  });
  if (!res.ok) {
    const ra = parseInt(res.headers.get("Retry-After") || "", 10);
    throw new HttpError(res.status, Number.isFinite(ra) && ra > 0 ? Math.min(ra, RETRY_AFTER_MAX_S) : 0);
  }
  return res.json();
}

// ---------------------------------------------------------------- page

let t = (id) => id;
const ui = {};
let S = null;

function el(id) {
  return document.getElementById(id);
}

function setText(node, text) {
  node.textContent = text;
}

function showSetup(text) {
  ui.remote.hidden = true;
  ui.views.hidden = true;
  ui.setup.hidden = false;
  setText(ui.setup, text);
}

async function boot() {
  const lang = pickLang(navigator.language);
  t = translator(lang);
  document.documentElement.lang = lang;
  document.title = t("title");
  for (const id of [
    "setup", "remote", "conn", "proto", "emulator", "running", "daily-step", "actions", "stop",
    "cmd-status", "activity", "refresh-daily", "daily-result", "dev", "forget", "title",
    "view-control", "view-settings", "control-view", "settings-view", "settings-body", "routines-box",
    "routines", "views",
  ]) {
    ui[id.replace(/-(\w)/g, (_, c) => c.toUpperCase())] = el(id);
  }
  setText(ui.title, t("title"));
  setText(el("h-emulator"), t("emulator"));
  setText(el("h-actions"), t("actions"));
  setText(el("h-activity"), t("activity"));
  renderActivity(ui.activity, null, t("activityEmpty"));
  setText(el("h-daily"), t("lastDaily"));
  setText(ui.stop, t("stop"));
  setText(ui.refreshDaily, t("refresh"));
  setText(ui.forget, t("forget"));
  setText(ui.viewControl, t("viewControl"));
  setText(ui.viewSettings, t("viewSettings"));
  setText(el("h-routines"), t("myRoutinesStart"));
  setText(ui.settingsBody, t("settingsLoading"));

  if (!globalThis.crypto || !globalThis.crypto.subtle) {
    showSetup(t("noCrypto"));
    return;
  }
  const fromHash = secretFromHash(location.hash);
  const stored = fromHash === null ? storedRecord() : null;
  const secret = fromHash !== null ? fromHash : stored && stored.k;
  if (!secret) {
    showSetup(t("noCode"));
    return;
  }
  let keys;
  try {
    keys = await deriveKeys(secret);
  } catch {
    showSetup(t(fromHash !== null ? "badCode" : "noCode"));
    return;
  }
  const storeKey = STORE_PREFIX + keys.boxToPhone;
  const rec = storageGet(storeKey) || {};
  const dev = isStr(rec.dev) && /^[0-9A-F]{4}$/.test(rec.dev) ? rec.dev : newDevLabel();
  storageSet(storeKey, { k: secret, dev, used: Date.now() });

  S = {
    keys,
    dev,
    storeKey,
    after: 0,
    catchingUp: true,
    session: null,
    lastQ: -1,
    state: null,
    stateTime: 0,
    freshAt: 0,
    waitSince: now(),
    challenge: null,
    challengeAt: 0,
    activeS: ACTIVE_DEFAULT_S,
    backoffS: 0,
    relayText: "",
    proto: "",
    pending: null,
    actionsKey: "",
    lastBusy: null,
    dailyAsked: false,
    pollTimer: 0,
    watchTimer: 0,
    inflight: false,
    stopped: false,
    // Settings view (spec §6.4).
    settings: null,
    settingsS: null,
    settingsRev: 0,
    settingsAsked: false,
    routinesKey: "",
    view: "control",
    editing: null,
  };

  ui.setup.hidden = true;
  ui.remote.hidden = false;
  ui.views.hidden = false;
  setText(ui.dev, t("device", { dev }));
  ui.stop.addEventListener("click", () => sendCommand("stop", {}));
  ui.refreshDaily.addEventListener("click", () => sendPlain({ t: "last_daily" }));
  ui.forget.addEventListener("click", forget);
  ui.viewControl.addEventListener("click", () => showView("control"));
  ui.viewSettings.addEventListener("click", () => showView("settings"));
  showView("control");
  document.addEventListener("visibilitychange", onVisibility);
  setInterval(tick, 1000);
  tick();
  onVisibility();
}

function onVisibility() {
  if (!S || S.stopped) return;
  clearTimeout(S.pollTimer);
  clearInterval(S.watchTimer);
  if (document.visibilityState !== "visible") return;
  // Anything waiting in the relay is older than this moment: show it, but
  // only a state that arrives after the catch-up unlocks the buttons.
  S.catchingUp = true;
  S.challenge = null;
  S.waitSince = now();
  sendWatch();
  S.watchTimer = setInterval(sendWatch, WATCH_EVERY_MS);
  schedule(0);
  tick();
}

function schedule(ms) {
  clearTimeout(S.pollTimer);
  if (S.stopped || document.visibilityState !== "visible") return;
  S.pollTimer = setTimeout(pollOnce, ms);
}

async function pollOnce() {
  if (S.inflight || S.stopped) return;
  S.inflight = true;
  let next = S.activeS * 1000;
  try {
    const reply = await api(getRequest(S.keys.boxToPhone, S.after));
    S.backoffS = 0;
    S.relayText = "";
    await handleReply(reply);
    next = S.activeS * 1000;
  } catch (error) {
    S.backoffS = S.backoffS ? Math.min(S.backoffS * 2, BACKOFF_MAX_S) : BACKOFF_START_S;
    const wait = error instanceof HttpError && error.retryAfter ? error.retryAfter : S.backoffS;
    const busy = error instanceof HttpError && (error.status === 429 || error.status === 503);
    S.relayText = t(busy ? "relayBusy" : "relayError", { secs: wait });
    next = wait * 1000;
  } finally {
    S.inflight = false;
  }
  tick();
  schedule(next);
}

async function handleReply(reply) {
  if (!reply || typeof reply !== "object") return;
  const poll = reply.poll && typeof reply.poll === "object" ? reply.poll : {};
  const active = Number.isFinite(poll.active) ? poll.active : ACTIVE_DEFAULT_S;
  S.activeS = Math.min(Math.max(active, ACTIVE_MIN_S), ACTIVE_MAX_S);
  const msgs = Array.isArray(reply.msgs)
    ? reply.msgs.filter((m) => m && Number.isSafeInteger(m.id) && isStr(m.msg))
    : [];
  const full = msgs.length >= GET_PAGE;
  const newest = msgs.reduce((max, m) => Math.max(max, m.id), 0);
  const last = Number.isSafeInteger(reply.last) ? reply.last : 0;
  // Same cursor rule as the PC: a full page may end before `last`.
  S.after = Math.max(S.after, full ? newest : Math.max(newest, last));
  const fresh = !S.catchingUp;
  for (const m of msgs) {
    const obj = await open(S.keys.keyToPhone, TO_PHONE, m.msg);
    if (obj) handleMessage(obj, fresh);
  }
  if (!full) S.catchingUp = false;
}

function handleMessage(msg, fresh) {
  if (msg.t !== "state" && msg.t !== "last_daily" && msg.t !== "settings") return;
  if (!isStr(msg.s) || !Number.isSafeInteger(msg.q)) return;
  if (msg.s !== S.session) {
    // New ADBHelper start: counters begin again.
    S.session = msg.s;
    S.lastQ = -1;
    S.challenge = null;
    S.lastBusy = null;
    S.dailyAsked = false;
    S.settingsAsked = false;
  }
  if (msg.q <= S.lastQ) return;
  S.lastQ = msg.q;

  if (Number.isInteger(msg.proto) && msg.proto !== PAGE_PROTO) {
    S.proto = t(msg.proto > PAGE_PROTO ? "protoNewer" : "protoOlder");
    S.challenge = null;
    if (msg.t !== "settings") S.state = msg;
    S.stateTime = Number.isFinite(msg.time) ? msg.time : 0;
    if (fresh) S.freshAt = now();
    return;
  }
  S.proto = "";
  S.stateTime = Number.isFinite(msg.time) ? msg.time : 0;
  if (fresh) S.freshAt = now();

  if (msg.t === "last_daily") {
    renderDaily(msg.result);
    return;
  }
  if (msg.t === "settings") {
    handleSettings(msg);
    return;
  }
  S.state = msg;
  if (fresh && isStr(msg.ch) && msg.ch) {
    S.challenge = msg.ch;
    S.challengeAt = now();
  }
  renderState(msg);
  renderActivity(ui.activity, msg.activity, t("activityEmpty"));
  handleAcks(msg.acks);
  const busy = msg.busy === true;
  if (fresh && (!S.dailyAsked || (S.lastBusy === true && !busy))) {
    S.dailyAsked = true;
    sendPlain({ t: "last_daily" });
  }
  if (fresh && !S.settingsAsked) {
    S.settingsAsked = true;
    sendPlain({ t: "get_settings" });
  }
  S.lastBusy = busy;
}

function actionLabel(state, id) {
  const found = Array.isArray(state.actions)
    ? state.actions.find((a) => a && a.id === id && isStr(a.label))
    : null;
  return found ? found.label : id;
}

function renderState(state) {
  const device = state.device && typeof state.device === "object" ? state.device : {};
  setText(
    ui.emulator,
    device.connected === true
      ? t("emulatorConnected", { name: isStr(device.name) ? device.name : "" })
      : t("emulatorNone"),
  );
  const busy = state.busy === true;
  setText(
    ui.running,
    busy && isStr(state.action) ? `${t("running")}: ${actionLabel(state, state.action)}` : busy ? t("running") : t("idle"),
  );
  const daily = state.daily && typeof state.daily === "object" ? state.daily : null;
  if (daily && Array.isArray(daily.steps) && Number.isInteger(daily.step) && daily.steps.length) {
    const label = isStr(daily.steps[daily.step]) ? daily.steps[daily.step] : "";
    // A custom routine reports its steps here too; its name is in the running line.
    const stepKey = isStr(state.action) && state.action.startsWith("routine:") ? "routineStep" : "dailyStep";
    setText(ui.dailyStep, t(stepKey, { step: daily.step + 1, steps: daily.steps.length, label }));
    ui.dailyStep.hidden = false;
  } else {
    ui.dailyStep.hidden = true;
  }

  // A running custom routine shows up as `routine:<id>` only for its name;
  // routines get their start buttons from `settings` (renderRoutineButtons).
  const actions = Array.isArray(state.actions)
    ? state.actions.filter((a) => a && isStr(a.id) && isStr(a.label) && !a.id.startsWith("routine:"))
    : [];
  const key = JSON.stringify(actions.map((a) => [a.id, a.label]));
  if (key !== S.actionsKey) {
    S.actionsKey = key;
    while (ui.actions.firstChild) ui.actions.removeChild(ui.actions.firstChild);
    for (const a of actions) {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = a.label;
      button.dataset.id = a.id;
      button.addEventListener("click", () => sendCommand("start", { a: a.id }));
      ui.actions.appendChild(button);
    }
  }
  for (const button of [...ui.actions.children, ...ui.routines.children]) {
    button.classList.toggle("current", busy && button.dataset.id === state.action);
  }
  updateButtons();
}

// ---------------------------------------------------------------- settings view

function showView(view) {
  S.view = view;
  ui.controlView.hidden = view !== "control";
  ui.settingsView.hidden = view !== "settings";
  ui.viewControl.classList.toggle("current", view === "control");
  ui.viewSettings.classList.toggle("current", view === "settings");
  if (view === "settings" && S.settings && !S.editing) renderSettingsView();
}

function validRoutines(settings) {
  return Array.isArray(settings.routines)
    ? settings.routines.filter((r) => r && Number.isInteger(r.id) && isStr(r.name))
    : [];
}

function handleSettings(msg) {
  if (typeof msg.actions !== "object" || !msg.actions || !msg.daily || !Array.isArray(msg.catalog)) return;
  const rev = Number.isSafeInteger(msg.rev) ? msg.rev : 0;
  // `rev` is advisory: never step back to an older view of the same session.
  if (msg.s === S.settingsS && rev < S.settingsRev) return;
  S.settingsS = msg.s;
  S.settingsRev = rev;
  S.settings = msg;
  renderRoutineButtons();
  const editing = S.editing;
  if (!editing) {
    renderSettingsView();
  } else if (editing.refresh && !editing.saving) {
    // After a confirmed save the form shows what the PC stored, once.
    editing.refresh = false;
    openEditor(editing.target);
  } else {
    updateSettingsLocks();
  }
}

function renderRoutineButtons() {
  const routines = S.settings ? validRoutines(S.settings) : [];
  // A routine without steps cannot run (the PC disables its button too).
  const empty = (r) => !Array.isArray(r.steps) || r.steps.length === 0;
  const key = JSON.stringify(routines.map((r) => [r.id, r.name, empty(r)]));
  if (key !== S.routinesKey) {
    S.routinesKey = key;
    while (ui.routines.firstChild) ui.routines.removeChild(ui.routines.firstChild);
    for (const r of routines) {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = r.name;
      button.dataset.id = `routine:${r.id}`;
      if (empty(r)) button.dataset.empty = "1";
      button.addEventListener("click", () => sendCommand("start_routine", { rid: r.id }));
      ui.routines.appendChild(button);
    }
  }
  ui.routinesBox.hidden = routines.length === 0;
  const busy = !!S.state && S.state.busy === true;
  for (const button of ui.routines.children) {
    button.classList.toggle("current", busy && !!S.state && button.dataset.id === S.state.action);
  }
  updateButtons();
}

/** Busy wins from `state` (it comes more often), else from `settings`. */
function editsLocked() {
  if (S.state) return S.state.busy === true;
  return !!S.settings && S.settings.busy === true;
}

function renderSettingsView() {
  S.editing = null;
  if (!S.settings) {
    setText(ui.settingsBody, t("settingsLoading"));
    return;
  }
  const list = document.createElement("div");
  renderSettingsList(list, S.settings, t, {
    labelOf: (id) => (S.state ? actionLabel(S.state, id) : id),
    onOpen: openEditor,
  });
  ui.settingsBody.replaceChildren(list);
}

/** Opens the form for `target` (see renderSettingsList), filled from the latest settings. */
function openEditor(target) {
  const settings = S.settings;
  if (!settings) return;
  let title;
  let render;
  let save;
  let remove = null;
  const form = document.createElement("div");
  if (target.kind === "action") {
    const values = settings.actions[target.id];
    if (!values || typeof values !== "object") return renderSettingsView();
    title = S.state ? actionLabel(S.state, target.id) : target.id;
    render = () => renderActionForm(form, target.id, values, t);
    save = () => {
      const v = readActionForm(form, target.id);
      return { error: checkAction(target.id, v, t), type: "set_action", extra: { a: target.id, v } };
    };
  } else if (target.kind === "daily") {
    title = t("dailyRoutine");
    render = () => renderRoutineForm(form, settings.daily, settings.catalog, { custom: false }, t);
    save = () => {
      const v = readRoutineForm(form);
      return { error: checkRoutine(v, { custom: false }, t), type: "set_daily", extra: { v } };
    };
  } else {
    const routines = validRoutines(settings);
    let routine;
    if (target.kind === "routine") {
      routine = routines.find((r) => r.id === target.id);
      if (!routine) {
        renderSettingsView();
        return;
      }
      title = routine.name;
      remove = () => ({ type: "delete_routine", extra: { rid: routine.id } });
    } else {
      // Like the PC's editor: an empty routine with default budgets.
      routine = { name: t("newRoutineName", { number: routines.length + 1 }), steps: [] };
      title = t("customRoutine");
    }
    render = () => renderRoutineForm(form, routine, settings.catalog, { custom: true }, t);
    save = () => {
      const v = readRoutineForm(form);
      return { error: checkRoutine(v, { custom: true }, t), type: "set_routine", extra: { v } };
    };
  }
  render();

  const doc = document;
  const head = doc.createElement("div");
  head.className = "row";
  const heading = doc.createElement("h2");
  heading.textContent = title;
  const back = doc.createElement("button");
  back.type = "button";
  back.className = "small";
  back.textContent = t("back");
  back.addEventListener("click", () => {
    if (!S.editing || !S.editing.saving) renderSettingsView();
  });
  head.appendChild(heading);
  head.appendChild(back);

  const status = doc.createElement("p");
  status.className = "muted form-status";
  const buttons = doc.createElement("div");
  buttons.className = "form-buttons";
  const saveButton = doc.createElement("button");
  saveButton.type = "button";
  saveButton.className = "primary";
  saveButton.textContent = t("save");
  buttons.appendChild(saveButton);
  let deleteButton = null;
  if (remove) {
    deleteButton = doc.createElement("button");
    deleteButton.type = "button";
    deleteButton.className = "danger";
    deleteButton.textContent = t("deleteRoutine");
    buttons.appendChild(deleteButton);
  }

  const editing = {
    target,
    form,
    status,
    saveButton,
    deleteButton,
    saving: false,
    refresh: false,
    submittedAt: null,
    locked: null,
  };
  S.editing = editing;
  // A pending refresh (spec: "refreshes from the next settings message") must
  // never overwrite edits made after the save; the PC sends no new `settings`
  // for a save that changed nothing, so the flag could otherwise stay armed.
  onFormEdit(form, () => {
    editing.refresh = false;
  });

  const submit = (command, after) => {
    if (editing.saving || editsLocked() || !canSend()) return;
    editing.saving = true;
    editing.submittedAt = { s: S.settingsS, rev: S.settingsRev };
    editing.status.classList.remove("error");
    setText(status, t("saving"));
    updateSettingsLocks();
    sendCommand(command.type, command.extra, (ok, msg) => {
      editing.saving = false;
      if (S.editing !== editing) return;
      if (ok) {
        after();
      } else {
        // Keep the user's input and show the PC's reason.
        status.classList.add("error");
        setText(status, msg || t("noAck"));
        updateSettingsLocks();
      }
    });
  };
  const refreshed = () => {
    // A new or deleted routine has no form to come back to.
    if (target.kind === "new") {
      renderSettingsView();
      return;
    }
    const submittedAt = editing.submittedAt;
    openEditor(target);
    if (S.editing) {
      // Wait for the PC's settings only if they have not come in yet.
      S.editing.refresh = awaitRefresh(submittedAt, { s: S.settingsS, rev: S.settingsRev });
      setText(S.editing.status, t("ackOk"));
    }
  };
  saveButton.addEventListener("click", () => {
    const command = save();
    if (command.error) {
      status.classList.add("error");
      setText(status, command.error);
      return;
    }
    submit(command, refreshed);
  });
  if (deleteButton) {
    deleteButton.addEventListener("click", () => {
      if (!window.confirm(t("deleteConfirm"))) return;
      submit(remove(), () => renderSettingsView());
    });
  }

  ui.settingsBody.replaceChildren(head, form, status, buttons);
  updateSettingsLocks();
}

/** Locks the open form while busy, saving or without a fresh challenge. */
function updateSettingsLocks() {
  const editing = S && S.editing;
  if (!editing) return;
  const locked = editsLocked() || editing.saving;
  if (locked !== editing.locked) {
    editing.locked = locked;
    setFormDisabled(editing.form, locked);
    if (editsLocked() && !editing.saving) {
      editing.status.classList.remove("error");
      setText(editing.status, t("busyLocked"));
    } else if (!locked && editing.status.textContent === t("busyLocked")) {
      setText(editing.status, "");
    }
  }
  const send = locked || !canSend();
  editing.saveButton.disabled = send;
  if (editing.deleteButton) editing.deleteButton.disabled = send;
}

function renderDaily(result) {
  const box = ui.dailyResult;
  while (box.firstChild) box.removeChild(box.firstChild);
  const line = (text, cls) => {
    const div = document.createElement("div");
    if (cls) div.className = cls;
    div.textContent = text;
    box.appendChild(div);
  };
  if (!result || typeof result !== "object") {
    line(t("noDaily"), "muted");
    return;
  }
  if (isStr(result.finished)) line(t("finished", { when: result.finished }));
  if (result.stopped === true) line(t("stoppedEarly"), "failed");
  for (const step of Array.isArray(result.steps) ? result.steps : []) {
    if (!step || !isStr(step.label)) continue;
    const ok = step.ok === true;
    const error = !ok && isStr(step.error) && step.error ? ` – ${step.error}` : "";
    line(`${ok ? "✓" : "✗"} ${step.label}: ${t(ok ? "stepOk" : "stepFailed")}${error}`, ok ? "ok" : "failed");
  }
  const stats = Array.isArray(result.stats) ? result.stats.filter((s) => s && isStr(s.mode)) : [];
  if (stats.length) {
    line(t("statsHead"), "muted");
    for (const s of stats) {
      const num = (v) => (Number.isFinite(v) ? v : 0);
      line(`${s.mode} · ${num(s.attempts)} · ${num(s.cleared)} · ${num(s.wins)} · ${num(s.losses)}`);
    }
  }
}

function handleAcks(acks) {
  if (!S.pending || !Array.isArray(acks)) return;
  const ack = acks.find((a) => a && a.id === S.pending.id);
  if (!ack) return;
  const { timer, onResult } = S.pending;
  clearTimeout(timer);
  S.pending = null;
  const msg = isStr(ack.msg) ? ack.msg : "";
  if (onResult) {
    onResult(ack.ok === true, msg);
  } else {
    setText(ui.cmdStatus, ack.ok === true ? (msg ? `${t("ackOk")} ${msg}` : t("ackOk")) : msg || t("noAck"));
  }
  updateButtons();
}

function challengeFresh() {
  return !!S.challenge && !S.proto && now() - S.challengeAt < CHALLENGE_FRESH_MS;
}

function canSend() {
  return !!S && !S.stopped && challengeFresh() && !S.pending;
}

function updateButtons() {
  if (!S) return;
  const can = challengeFresh() && !S.pending;
  const busy = !!S.state && S.state.busy === true;
  for (const button of [...ui.actions.children, ...ui.routines.children]) {
    button.disabled = !can || busy || button.dataset.empty === "1";
  }
  ui.stop.disabled = !can || !busy;
  if (!S.pending && !challengeFresh() && !ui.cmdStatus.textContent) {
    setText(ui.cmdStatus, t("waitChallenge"));
  } else if (challengeFresh() && ui.cmdStatus.textContent === t("waitChallenge")) {
    setText(ui.cmdStatus, "");
  }
  updateSettingsLocks();
}

function tick() {
  if (!S || S.stopped) return;
  let text;
  const t0 = now();
  if (S.relayText) {
    text = S.relayText;
  } else if (S.freshAt && t0 - S.freshAt < NO_ANSWER_MS) {
    text = connectedText();
  } else if (t0 - Math.max(S.freshAt, S.waitSince) >= NO_ANSWER_MS) {
    text = t("noAnswer", { secs: Math.round((t0 - Math.max(S.freshAt, S.waitSince)) / 1000) });
  } else if (S.state) {
    text = connectedText();
  } else {
    text = t("connecting");
  }
  setText(ui.conn, text);
  ui.proto.hidden = !S.proto;
  setText(ui.proto, S.proto);
  updateButtons();
}

function connectedText() {
  const ver = S.state && isStr(S.state.ver) ? S.state.ver : "?";
  const age = S.stateTime ? Math.max(0, Math.round((Date.now() - S.stateTime) / 1000)) : 0;
  return t("connected", { ver, age });
}

async function put(obj) {
  const blob = await seal(S.keys.keyToPc, TO_PC, obj);
  await api({ op: "put", box: S.keys.boxToPc, msg: blob });
}

/** `watch` and `last_daily`: no challenge needed, errors only show in the poll line. */
function sendPlain(fields) {
  if (!S || S.stopped) return;
  put({ ...fields, id: randomB64(16), dev: S.dev }).catch(() => {});
}

function sendWatch() {
  if (document.visibilityState !== "visible") return;
  sendPlain({ t: "watch" });
}

/**
 * Sends a command that needs a challenge and waits for its ack. Without
 * `onResult(ok, msg)` the outcome shows in the control card's status line;
 * with it (settings forms) the caller shows it.
 */
async function sendCommand(type, extra, onResult = null) {
  if (!canSend()) return;
  const id = randomB64(16);
  const finish = (text) => {
    if (onResult) onResult(false, text);
    else setText(ui.cmdStatus, text);
  };
  const timer = setTimeout(() => {
    if (S.pending && S.pending.id === id) {
      S.pending = null;
      finish(t("noAck"));
      updateButtons();
    }
  }, ACK_TIMEOUT_MS);
  S.pending = { id, timer, onResult };
  if (!onResult) setText(ui.cmdStatus, t("waitAck"));
  updateButtons();
  try {
    await put({ t: type, id, ch: S.challenge, dev: S.dev, ...extra });
  } catch {
    clearTimeout(timer);
    if (S.pending && S.pending.id === id) {
      S.pending = null;
      finish(t("sendFailed"));
    }
    updateButtons();
  }
}

function forget() {
  if (!S) return;
  if (!window.confirm(t("forget") + "?")) return;
  S.stopped = true;
  clearTimeout(S.pollTimer);
  clearInterval(S.watchTimer);
  if (S.pending) clearTimeout(S.pending.timer);
  try {
    localStorage.removeItem(S.storeKey);
  } catch {
    // Nothing stored.
  }
  history.replaceState(null, "", location.pathname + location.search);
  showSetup(t("forgotten"));
}

if (typeof window !== "undefined" && typeof document !== "undefined" && document.getElementById("app")) {
  boot();
}
