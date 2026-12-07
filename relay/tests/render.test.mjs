// Run with: node relay/tests/render.test.mjs
// A minimal DOM stub: enough for renderActivity, and loud if anything parses HTML.
import assert from "node:assert/strict";
import { renderActivity } from "../public/app.js";

class StubNode {
  constructor(doc, tagName) {
    this.ownerDocument = doc;
    this.tagName = tagName.toUpperCase();
    this.childNodes = [];
    this.className = "";
    this._text = "";
    this.scrollTop = 0;
  }
  get firstChild() {
    return this.childNodes[0] ?? null;
  }
  get scrollHeight() {
    return this.childNodes.length * 20;
  }
  get clientHeight() {
    return 100;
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

const tests = [];
const test = (name, fn) => tests.push([name, fn]);

const EMPTY = "No mode started yet";

const view = (cards, extra = {}) => ({
  header: "CURRENT GAME MODE",
  mode: "Arena",
  mode_is_label: true,
  sub: null,
  cards,
  ...extra,
});

const arena = (extra = {}) => ({
  label: "Arena",
  active: true,
  metrics: [
    { label: "ATTEMPTS", value: "3" },
    { label: "WINS", value: "2" },
  ],
  note: null,
  ...extra,
});

const cardsOf = (container) => container.childNodes.slice(1);
const rows = (card) =>
  card.childNodes
    .find((c) => c.className === "metrics")
    .childNodes.map((row) => row.childNodes.map((c) => c.textContent));

test("renders_header_then_one_card_per_mode", () => {
  const doc = new StubDocument();
  const container = doc.createElement("div");
  const rewards = { label: "AFK Rewards", active: false, metrics: [{ label: "COLLECTED", value: "1" }], note: null };
  renderActivity(container, view([rewards, arena()]), EMPTY);
  const [head, ...cards] = container.childNodes;
  assert.equal(head.className, "mode-card");
  assert.deepEqual(
    head.childNodes.map((c) => [c.className, c.textContent]),
    [
      ["mode-head", "CURRENT GAME MODE"],
      ["mode-name current", "Arena"],
    ],
  );
  assert.equal(cards.length, 2);
  assert.equal(cards[0].className, "mode-card");
  assert.equal(cards[0].childNodes[0].textContent, "AFK Rewards");
  assert.deepEqual(rows(cards[0]), [["COLLECTED", "1"]]);
  assert.equal(cards[1].className, "mode-card active", "the running mode is highlighted");
  assert.equal(cards[1].childNodes[0].className, "mode-name current");
  assert.deepEqual(rows(cards[1]), [
    ["ATTEMPTS", "3"],
    ["WINS", "2"],
  ]);
});

test("opening_mode_shows_target_and_hourglass_note", () => {
  const doc = new StubDocument();
  const container = doc.createElement("div");
  const hourglasses = arena({ label: "Diamond Hourglasses", active: false, note: "Not enough diamonds." });
  renderActivity(
    container,
    view([hourglasses], { mode: "Opening game mode …", mode_is_label: false, sub: "Target: Arena" }),
    EMPTY,
  );
  const head = container.childNodes[0];
  assert.deepEqual(
    head.childNodes.map((c) => [c.className, c.textContent]),
    [
      ["mode-head", "CURRENT GAME MODE"],
      ["mode-name", "Opening game mode …"],
      ["muted", "Target: Arena"],
    ],
  );
  const card = cardsOf(container)[0];
  assert.equal(card.childNodes.at(-1).textContent, "Not enough diamonds.");
});

test("empty_state_matches_the_pc_text", () => {
  const doc = new StubDocument();
  const container = doc.createElement("div");
  renderActivity(container, null, EMPTY);
  assert.equal(container.childNodes.length, 1);
  assert.equal(container.textContent, EMPTY);
  // The PC's own empty state: no cards, its text shown as sent.
  renderActivity(container, view([], { header: "LAST GAME MODE", mode: EMPTY, mode_is_label: false }), "unused");
  assert.equal(container.childNodes.length, 1);
  assert.equal(container.textContent, `LAST GAME MODE${EMPTY}`);
});

test("hostile_labels_stay_text", () => {
  const doc = new StubDocument();
  const container = doc.createElement("div");
  const evil = "<img src=x onerror=alert(1)>";
  renderActivity(
    container,
    view([arena({ label: evil, metrics: [{ label: evil, value: `<b>${evil}</b>` }], note: evil })], {
      header: evil,
      mode: evil,
      sub: evil,
    }),
    EMPTY,
  );
  const text = container.textContent;
  assert.equal(text.split(evil).length - 1, 7, text);
  const tags = doc.created.map((node) => node.tagName);
  assert.ok(!tags.includes("IMG") && !tags.includes("B"), `created ${tags}`);
  for (const node of descendants(container)) {
    assert.ok(["DIV", "SPAN", "P"].includes(node.tagName), node.tagName);
  }
});

test("rerender_replaces_and_ignores_malformed_entries", () => {
  const doc = new StubDocument();
  const container = doc.createElement("div");
  renderActivity(container, view([arena(), arena({ label: "Supreme Arena", active: false })]), EMPTY);
  assert.equal(cardsOf(container).length, 2);
  renderActivity(
    container,
    view([
      null,
      { label: 5, metrics: [] },
      arena({ active: "yes", metrics: [null, { label: "X", value: 7 }, { label: "WINS", value: "1" }], note: 3 }),
    ]),
    EMPTY,
  );
  const cards = cardsOf(container);
  assert.equal(cards.length, 1, "old cards are gone, broken ones skipped");
  assert.equal(cards[0].className, "mode-card", "only `true` marks a card active");
  assert.deepEqual(rows(cards[0]), [["WINS", "1"]]);
  assert.equal(cards[0].childNodes.length, 2, "a non-text note is not shown");
  // A header with the wrong types falls back to the page's empty text.
  renderActivity(container, { header: 1, mode: null, cards: [] }, EMPTY);
  assert.equal(container.textContent, EMPTY);
});

let failed = 0;
for (const [name, fn] of tests) {
  try {
    await fn();
    console.log(`ok   ${name}`);
  } catch (error) {
    failed += 1;
    console.log(`FAIL ${name}\n  ${error && error.stack ? error.stack : error}`);
  }
}
console.log(`${tests.length - failed} passed, ${failed} failed`);
process.exitCode = failed ? 1 : 0;
