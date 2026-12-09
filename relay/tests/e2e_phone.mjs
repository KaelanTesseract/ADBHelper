// Headless end-to-end check, phone side (see src/remote/e2e_tests.rs for the app side).
// Uses the page's own crypto.js against a real relay.
// Run: ADBHELPER_E2E_RELAY=http://localhost:8099/api.php ADBHELPER_E2E_DIR=<dir> node relay/tests/e2e_phone.mjs
// Without ADBHELPER_E2E_RELAY it only prints "skipped", so `node --test relay/tests/` stays green.
import assert from "node:assert/strict";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { b64urlEncode, deriveKeys, open, seal, TO_PC, TO_PHONE } from "../public/crypto.js";

const URL_ = process.env.ADBHELPER_E2E_RELAY;
const DIR = process.env.ADBHELPER_E2E_DIR;
const DEV = "7F3A";
const TIMEOUT_MS = 60_000;
const WATCH_EVERY_MS = 20_000;

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const randomId = () => b64urlEncode(globalThis.crypto.getRandomValues(new Uint8Array(16)));
const log = (...args) => console.log("[phone]", ...args);

async function api(body) {
  const res = await fetch(URL_, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return res.json();
}

async function waitFile(name) {
  const path = join(DIR, name);
  const end = Date.now() + 180_000;
  while (!existsSync(path)) {
    if (Date.now() > end) throw new Error(`timed out waiting for ${name}`);
    await sleep(200);
  }
  return path;
}

/** The phone page's receive rules (app.js handleMessage), minus the DOM. */
class Phone {
  constructor(keys) {
    this.keys = keys;
    this.after = 0;
    this.session = null;
    this.lastQ = -1;
    this.state = null;
    this.lastDaily = null;
    this.acks = []; // every ack seen, in order
    this.settings = null; // latest settings message
    this.lastWatch = 0;
  }

  async put(obj) {
    const blob = await seal(this.keys.keyToPc, TO_PC, obj);
    await api({ op: "put", box: this.keys.boxToPc, msg: blob });
    return blob;
  }

  async putRaw(blob) {
    await api({ op: "put", box: this.keys.boxToPc, msg: blob });
  }

  async watch() {
    await this.put({ t: "watch", id: randomId(), dev: DEV });
    this.lastWatch = Date.now();
  }

  async poll() {
    const reply = await api({ op: "get", box: this.keys.boxToPhone, after: this.after, r: "phone" });
    const full = reply.msgs.length >= 50;
    const newest = reply.msgs.reduce((max, m) => Math.max(max, m.id), 0);
    this.after = Math.max(this.after, full ? newest : Math.max(newest, reply.last));
    for (const m of reply.msgs) {
      const msg = await open(this.keys.keyToPhone, TO_PHONE, m.msg);
      if (msg) this.handle(msg);
    }
  }

  handle(msg) {
    if (msg.t !== "state" && msg.t !== "last_daily" && msg.t !== "settings") return;
    if (msg.s !== this.session) {
      this.session = msg.s;
      this.lastQ = -1;
    }
    if (msg.q <= this.lastQ) return;
    this.lastQ = msg.q;
    if (msg.t === "last_daily") {
      this.lastDaily = msg;
      return;
    }
    if (msg.t === "settings") {
      this.settings = msg;
      return;
    }
    this.state = msg;
    for (const ack of msg.acks) this.acks.push(ack);
  }

  async until(what, pred) {
    const end = Date.now() + TIMEOUT_MS;
    for (;;) {
      if (Date.now() - this.lastWatch > WATCH_EVERY_MS) await this.watch();
      await this.poll();
      const value = pred();
      if (value) return value;
      if (Date.now() > end) throw new Error(`timed out: ${what}`);
      await sleep(1000);
    }
  }

  ackFor(id) {
    return this.acks.find((a) => a.id === id);
  }

  async command(t, extra = {}) {
    const id = randomId();
    const blob = await this.put({ t, id, ch: this.state.ch, dev: DEV, ...extra });
    const ack = await this.until(`ack for ${t}`, () => this.ackFor(id));
    return { id, blob, ack };
  }
}

async function main() {
  if (!URL_ || !DIR) {
    log("ADBHELPER_E2E_RELAY / ADBHELPER_E2E_DIR not set, skipped");
    return;
  }
  const secret = readFileSync(await waitFile("secret"), "utf8").trim();
  const phone = new Phone(await deriveKeys(secret));

  // Phase 1: pair, watch, last Daily, start, stop, activity.
  await phone.watch();
  const first = await phone.until("first state", () => phone.state);
  assert.equal(first.proto, 1);
  assert.equal(first.busy, false);
  assert.ok(first.ch.length > 0, "state carries a challenge");
  assert.deepEqual(
    first.actions.map((a) => a.id),
    ["daily", "afk_stages", "legend_trial", "union_campaign", "duras_trials", "arena", "supreme_arena", "dream_realm"],
  );
  assert.equal(first.log, undefined, "no log in the state any more");
  assert.equal(typeof first.activity.header, "string");
  assert.equal(first.activity.mode_is_label, false, "no mode started yet");
  assert.ok(first.activity.mode.length > 0, "empty state text from the PC");
  assert.deepEqual(first.activity.cards, []);
  log(`state ok: session ${first.s.slice(0, 6)}…, ver ${first.ver}, device ${first.device.name}`);

  await phone.put({ t: "last_daily", id: randomId(), dev: DEV });
  const daily = await phone.until("last_daily", () => phone.lastDaily);
  assert.equal(daily.result.finished, "2026-12-07 08:00");
  assert.equal(daily.result.stats[0].wins, 4);
  log("last daily ok:", JSON.stringify(daily.result.steps));

  const start = await phone.command("start", { a: "arena" });
  assert.equal(start.ack.ok, true, `start ack: ${start.ack.msg}`);
  await phone.until("busy arena", () => phone.state.busy && phone.state.action === "arena");
  const running = await phone.until("arena activity", () => {
    const card = phone.state.activity.cards.find((c) => c.label === "Arena");
    return card && card.active && phone.state.activity;
  });
  assert.equal(running.mode, "Arena");
  assert.equal(running.mode_is_label, true);
  assert.deepEqual(
    running.cards[0].metrics.map((m) => m.value),
    ["1", "1"],
    "one attempt, one win",
  );
  log("start arena acked, state busy, activity card active:", JSON.stringify(running.cards[0]));

  // Replay of the exact same blob inside the challenge window: must be dropped (seen id).
  await phone.putRaw(start.blob);

  const stop = await phone.command("stop");
  assert.equal(stop.ack.ok, true, `stop ack: ${stop.ack.msg}`);
  await phone.until("idle again", () => !phone.state.busy);
  const finished = phone.state.activity;
  assert.notEqual(finished.header, running.header, "LAST instead of CURRENT GAME MODE");
  assert.equal(finished.mode, "Arena");
  assert.equal(finished.cards[0].active, false, "no card is active after the run");
  assert.equal(phone.acks.filter((a) => a.id === start.id).length, 1, "replayed start was dropped");
  log("stop acked, state idle, replayed start dropped");
  log("activity after stop:", JSON.stringify(finished));

  // Settings: the first watch published them; get_settings asks for them again.
  const first_settings = await phone.until("settings", () => phone.settings);
  assert.equal(first_settings.actions.arena.attempts, 5);
  const before = phone.settings;
  phone.settings = null;
  await phone.put({ t: "get_settings", dev: DEV });
  const again = await phone.until("settings after get_settings", () => phone.settings);
  assert.equal(again.rev, before.rev, "get_settings republishes the same revision");
  assert.equal(again.actions.arena.attempts, 5);
  log("get_settings ok, rev", again.rev);

  const set = await phone.command("set_action", { a: "arena", v: { attempts: 7, claim_free: true } });
  assert.equal(set.ack.ok, true, `set_action ack: ${set.ack.msg}`);
  const changed = await phone.until("new settings", () => phone.settings && phone.settings.rev > again.rev && phone.settings);
  assert.equal(changed.actions.arena.attempts, 7);
  assert.equal(changed.actions.arena.claim_free, true);
  log("set_action arena acked, settings rev", changed.rev);

  const oldSession = phone.state.s;
  const oldCh = phone.state.ch;
  writeFileSync(join(DIR, "phase1.done"), "");

  // Phase 2: PC is off; the phone still sends commands with the last challenge it saw.
  await waitFile("worker.stopped");
  const staleStart = randomId();
  const staleStop = randomId();
  await phone.put({ t: "start", id: staleStart, ch: oldCh, dev: DEV, a: "dream_realm" });
  await phone.put({ t: "stop", id: staleStop, ch: oldCh, dev: DEV });
  await phone.watch();
  writeFileSync(join(DIR, "stale.sent"), "");
  log("stale start/stop sent while no worker runs");

  const fresh = await phone.until("state of the restarted PC", () => phone.state.s !== oldSession && phone.state);
  assert.notEqual(fresh.ch, oldCh, "restarted PC has a new challenge");
  // Give the worker a few active polls to (wrongly) act on the stale commands.
  const settle = Date.now() + 5000;
  while (Date.now() < settle) {
    await phone.poll();
    await sleep(1000);
  }
  assert.equal(phone.ackFor(staleStart), undefined, "stale start not acked");
  assert.equal(phone.ackFor(staleStop), undefined, "stale stop not acked");
  assert.equal(phone.state.busy, false, "stale start did not run");
  log(`restarted PC: new session ${phone.state.s.slice(0, 6)}…, new challenge, stale commands dropped`);

  const start2 = await phone.command("start", { a: "afk_stages" });
  assert.equal(start2.ack.ok, true, `fresh start ack: ${start2.ack.msg}`);
  await phone.until("busy afk_stages", () => phone.state.busy && phone.state.action === "afk_stages");
  const stop2 = await phone.command("stop");
  assert.equal(stop2.ack.ok, true, `fresh stop ack: ${stop2.ack.msg}`);
  await phone.until("idle after restart", () => !phone.state.busy);
  log("fresh start afk_stages / stop acked on the restarted PC");

  writeFileSync(join(DIR, "done"), "");
  log("e2e passed");
}

main().catch((error) => {
  console.error("[phone] FAILED:", error);
  process.exit(1);
});
