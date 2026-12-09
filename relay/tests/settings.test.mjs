// Run with: node --test "relay/tests/*.test.mjs"
// Settings view of the phone page (spec §6.4) against a minimal DOM stub that
// fails loudly if anything parses HTML.
import assert from "node:assert/strict";
import { test } from "node:test";
import {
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
} from "../public/settings.js";
import { translator } from "../public/i18n.js";

class StubNode {
  constructor(doc, tagName) {
    this.ownerDocument = doc;
    this.tagName = tagName.toUpperCase();
    this.childNodes = [];
    this.className = "";
    this.dataset = {};
    this.hidden = false;
    this.disabled = false;
    this.listeners = {};
    this._text = "";
  }
  get firstChild() {
    return this.childNodes[0] ?? null;
  }
  get children() {
    return this.childNodes;
  }
  appendChild(child) {
    this.childNodes.push(child);
    return child;
  }
  removeChild(child) {
    const index = this.childNodes.indexOf(child);
    assert.ok(index >= 0, "removeChild of a non-child");
    this.childNodes.splice(index, 1);
    return child;
  }
  replaceChildren(...children) {
    this.childNodes = [...children];
  }
  addEventListener(type, fn) {
    (this.listeners[type] ||= []).push(fn);
  }
  fire(type) {
    for (const fn of this.listeners[type] || []) fn({ type, target: this });
  }
  set textContent(value) {
    this.childNodes = [];
    this._text = String(value);
  }
  get textContent() {
    return this._text + this.childNodes.map((c) => c.textContent).join("");
  }
  set innerHTML(_value) {
    throw new Error("innerHTML must never be used");
  }
  insertAdjacentHTML() {
    throw new Error("insertAdjacentHTML must never be used");
  }
  setAttribute() {
    throw new Error("attributes are not needed");
  }
}

class StubDocument {
  constructor() {
    this.created = [];
  }
  createElement(tagName) {
    const node = new StubNode(this, tagName);
    this.created.push(node);
    return node;
  }
}

const descendants = (node) => node.childNodes.flatMap((c) => [c, ...descendants(c)]);
const byTag = (node, tag) => descendants(node).filter((n) => n.tagName === tag);
const buttonByText = (node, text) =>
  byTag(node, "BUTTON").find((b) => b.textContent === text);
const t = translator("en");

function newContainer() {
  return new StubDocument().createElement("div");
}

const BATTLE = {
  suggested: true,
  current_first: false,
  skip_manual: true,
  max_formations: 3,
  attempts_per_formation: 2,
};

const ACTIONS = {
  afk_stages: { season: true, normal: false, battle: BATTLE },
  legend_trial: { towers: [true, false, true, false], battle: { ...BATTLE, suggested: false } },
  union_campaign: { battle: { ...BATTLE, max_formations: 10 } },
  duras_trials: { sweep: true, battle: BATTLE },
  arena: { attempts: 4, claim_free: true },
  supreme_arena: { attempts: 7, opponent: "middle" },
  dream_realm: { battle_limit: 25, spend_gold: false },
};

const CATALOG = [
  { id: "afk_stages", label: "AFK Stages", category: "Battles", custom: false },
  { id: "arena", label: "Arena", category: "Battles", custom: false },
  { id: "mail", label: "Mail", category: "Rewards", custom: true },
  { id: "emporium", label: "Emporium", category: "Shop", custom: true },
  { id: "hero_essences", label: "Essences", category: "Heroes", custom: true },
];

const EMPORIUM = { diamonds: 210, pal_coins: 0, dream_fragments: 50, full_price_affinity: true };
const DIAMOND = { purchases: 2, budget: 100 };

function routine(id, name) {
  return { id, name, steps: ["mail"], emporium: EMPORIUM, diamond: DIAMOND };
}

function settings(routines) {
  return {
    t: "settings",
    rev: 1,
    busy: false,
    actions: ACTIONS,
    daily: { steps: ["mail", "arena"], emporium: EMPORIUM, diamond: DIAMOND },
    routines,
    catalog: CATALOG,
  };
}

test("hostile routine name renders as literal text", () => {
  const hostile = "<b>x</b>";
  const container = newContainer();
  renderSettingsList(container, settings([routine(1, hostile)]), t);
  assert.ok(buttonByText(container, hostile), "name shown as button text");
  const doc = container.ownerDocument;
  assert.ok(!doc.created.some((n) => n.tagName === "B"));

  const form = newContainer();
  renderRoutineForm(form, routine(1, hostile), CATALOG, { custom: true }, t);
  const name = byTag(form, "INPUT").find((i) => i.type === "text");
  assert.equal(name.value, hostile);
  assert.ok(!form.ownerDocument.created.some((n) => n.tagName === "B"));
});

test("every action form round-trips its values", () => {
  for (const [id, values] of Object.entries(ACTIONS)) {
    const container = newContainer();
    renderActionForm(container, id, values, t);
    assert.deepEqual(readActionForm(container, id), values, id);
    assert.equal(checkAction(id, readActionForm(container, id), t), "", id);
  }
});

test("action form reads edits and rejects out-of-range numbers", () => {
  const container = newContainer();
  renderActionForm(container, "arena", ACTIONS.arena, t);
  const [checkbox] = byTag(container, "INPUT").filter((i) => i.type === "checkbox");
  const [number] = byTag(container, "INPUT").filter((i) => i.type === "number");
  checkbox.checked = false;
  number.value = "2";
  assert.deepEqual(readActionForm(container, "arena"), { attempts: 2, claim_free: false });
  number.value = "6";
  assert.notEqual(checkAction("arena", readActionForm(container, "arena"), t), "");
  number.value = "";
  assert.notEqual(checkAction("arena", readActionForm(container, "arena"), t), "");
  number.value = "2.5";
  assert.equal(
    checkAction("arena", readActionForm(container, "arena"), t),
    t("outOfRange", { field: t("dailyAttempts"), min: 1, max: 5 }),
  );

  const stages = newContainer();
  renderActionForm(stages, "afk_stages", { ...ACTIONS.afk_stages, season: false }, t);
  assert.notEqual(checkAction("afk_stages", readActionForm(stages, "afk_stages"), t), "");
});

test("up and down reorder the steps, remove drops one", () => {
  const container = newContainer();
  const r = { ...routine(3, "Mine"), steps: ["mail", "emporium", "hero_essences"] };
  renderRoutineForm(container, r, CATALOG, { custom: true }, t);
  const ups = () => byTag(container, "BUTTON").filter((b) => b.textContent === t("stepUp"));
  const downs = () => byTag(container, "BUTTON").filter((b) => b.textContent === t("stepDown"));
  const removes = () => byTag(container, "BUTTON").filter((b) => b.textContent === t("stepRemove"));
  assert.equal(ups()[0].disabled, true, "first step cannot move up");
  assert.equal(downs()[2].disabled, true, "last step cannot move down");

  downs()[0].fire("click");
  assert.deepEqual(readRoutineForm(container).steps, ["emporium", "mail", "hero_essences"]);
  ups()[2].fire("click");
  assert.deepEqual(readRoutineForm(container).steps, ["emporium", "hero_essences", "mail"]);
  removes()[1].fire("click");
  assert.deepEqual(readRoutineForm(container).steps, ["emporium", "mail"]);
  assert.deepEqual(readRoutineForm(container), {
    id: 3,
    name: "Mine",
    steps: ["emporium", "mail"],
    emporium: EMPORIUM,
    diamond: DIAMOND,
  });
});

test("add select offers no battle step in custom mode and no step twice", () => {
  const custom = newContainer();
  renderRoutineForm(custom, routine(1, "A"), CATALOG, { custom: true }, t);
  const offered = (node) =>
    byTag(node, "OPTION")
      .map((o) => o.value)
      .filter(Boolean);
  assert.deepEqual(offered(custom), ["emporium", "hero_essences"]);

  const daily = newContainer();
  renderRoutineForm(daily, settings([]).daily, CATALOG, { custom: false }, t);
  assert.deepEqual(offered(daily), ["afk_stages", "emporium", "hero_essences"]);
  // Grouped by the PC's category string, in catalog order.
  assert.deepEqual(
    byTag(daily, "OPTGROUP").map((g) => g.label),
    ["Battles", "Shop", "Heroes"],
  );

  const [select] = byTag(custom, "SELECT");
  select.value = "hero_essences";
  select.fire("change");
  assert.deepEqual(readRoutineForm(custom).steps, ["mail", "hero_essences"]);
  assert.deepEqual(offered(custom), ["emporium"]);
});

test("daily form reads without id and name; new routine has no id", () => {
  const daily = newContainer();
  renderRoutineForm(daily, settings([]).daily, CATALOG, { custom: false }, t);
  assert.deepEqual(readRoutineForm(daily), settings([]).daily);
  assert.equal(checkRoutine(readRoutineForm(daily), { custom: false }, t), "");

  const fresh = newContainer();
  renderRoutineForm(
    fresh,
    { name: " New ", steps: [], emporium: EMPORIUM, diamond: DIAMOND },
    CATALOG,
    { custom: true },
    t,
  );
  const v = readRoutineForm(fresh);
  assert.equal("id" in v, false);
  assert.equal(v.name, "New");
});

test("routine checks mirror the PC limits", () => {
  const ok = { ...routine(1, "x".repeat(30)) };
  assert.equal(checkRoutine(ok, { custom: true }, t), "");
  assert.notEqual(checkRoutine({ ...ok, name: "x".repeat(31) }, { custom: true }, t), "");
  assert.notEqual(checkRoutine({ ...ok, name: "   " }, { custom: true }, t), "");
  assert.equal(checkRoutine({ ...ok, name: "\u{1F600}".repeat(30) }, { custom: true }, t), "");
  assert.notEqual(checkRoutine({ ...ok, diamond: { purchases: 0, budget: 1 } }, { custom: true }, t), "");
  assert.notEqual(checkRoutine({ ...ok, diamond: { purchases: 1, budget: 5001 } }, { custom: true }, t), "");
  assert.notEqual(
    checkRoutine({ ...ok, emporium: { ...EMPORIUM, pal_coins: 100001 } }, { custom: true }, t),
    "",
  );
});

test("new is disabled with 10 routines and enabled below", () => {
  const ten = Array.from({ length: 10 }, (_, i) => routine(i + 1, `R${i + 1}`));
  const full = newContainer();
  renderSettingsList(full, settings(ten), t);
  assert.equal(buttonByText(full, t("newRoutine")).disabled, true);

  const nine = newContainer();
  renderSettingsList(nine, settings(ten.slice(1)), t);
  assert.equal(buttonByText(nine, t("newRoutine")).disabled, false);
});

test("list shows the seven actions, the Daily and opens what was tapped", () => {
  const opened = [];
  const container = newContainer();
  renderSettingsList(container, settings([routine(5, "Five")]), t, {
    labelOf: (id) => `L:${id}`,
    onOpen: (target) => opened.push(target),
  });
  for (const id of Object.keys(ACTIONS)) assert.ok(buttonByText(container, `L:${id}`), id);
  buttonByText(container, "L:arena").fire("click");
  buttonByText(container, t("dailyRoutine")).fire("click");
  buttonByText(container, "Five").fire("click");
  buttonByText(container, t("newRoutine")).fire("click");
  assert.deepEqual(opened, [
    { kind: "action", id: "arena" },
    { kind: "daily" },
    { kind: "routine", id: 5 },
    { kind: "new" },
  ]);
});

test("setFormDisabled locks every control of a form", () => {
  const container = newContainer();
  renderRoutineForm(container, routine(1, "A"), CATALOG, { custom: true }, t);
  setFormDisabled(container, true);
  for (const node of descendants(container)) {
    if (["INPUT", "SELECT", "BUTTON"].includes(node.tagName)) assert.equal(node.disabled, true);
  }
  setFormDisabled(container, false);
  const [up] = byTag(container, "BUTTON").filter((b) => b.textContent === t("stepUp"));
  assert.equal(up.disabled, true, "re-enabling keeps first-step Up disabled");
});

test("refresh after an ok ack is armed only while the PC's settings are still due", () => {
  const at = { s: "S1", rev: 4 };
  // The worker sent `settings` (rev 5) before the ack: nothing left to wait for.
  assert.equal(awaitRefresh(at, { s: "S1", rev: 5 }), false);
  // Ack first, settings still due.
  assert.equal(awaitRefresh(at, { s: "S1", rev: 4 }), true);
  // A new ADBHelper session restarts rev: never wait across sessions.
  assert.equal(awaitRefresh(at, { s: "S2", rev: 1 }), false);
  assert.equal(awaitRefresh(null, { s: "S1", rev: 4 }), false);
});

test("every user edit of a form is reported, so a pending refresh can be dropped", () => {
  const action = newContainer();
  renderActionForm(action, "supreme_arena", ACTIONS.supreme_arena, t);
  let edits = 0;
  onFormEdit(action, () => (edits += 1));
  const [attempts] = byTag(action, "INPUT");
  attempts.value = "3";
  attempts.fire("input");
  byTag(action, "SELECT")[0].fire("change");
  assert.equal(edits, 2);

  const form = newContainer();
  renderRoutineForm(form, { ...routine(1, "A"), steps: ["mail", "emporium"] }, CATALOG, { custom: true }, t);
  let routineEdits = 0;
  onFormEdit(form, () => (routineEdits += 1));
  const name = byTag(form, "INPUT").find((i) => i.type === "text");
  name.fire("input");
  const checkbox = byTag(form, "INPUT").find((i) => i.type === "checkbox");
  checkbox.fire("change");
  byTag(form, "BUTTON").find((b) => b.textContent === t("stepDown")).fire("click");
  byTag(form, "BUTTON").find((b) => b.textContent === t("stepRemove")).fire("click");
  const [add] = byTag(form, "SELECT");
  add.value = "hero_essences";
  add.fire("change");
  assert.equal(routineEdits, 5);

  // Rendering alone is no edit; a re-rendered form starts without listeners.
  renderRoutineForm(form, routine(1, "A"), CATALOG, { custom: true }, t);
  assert.equal(routineEdits, 5);
  byTag(form, "INPUT").find((i) => i.type === "text").fire("input");
  assert.equal(routineEdits, 5);
});
