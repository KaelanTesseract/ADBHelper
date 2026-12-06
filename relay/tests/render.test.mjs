// Run with: node relay/tests/render.test.mjs
// A minimal DOM stub: enough for renderLog, and loud if anything parses HTML.
import assert from "node:assert/strict";
import { renderLog, resetLog, MAX_LOG_LINES } from "../public/app.js";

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

test("renders_log_as_text", () => {
  const doc = new StubDocument();
  const container = doc.createElement("div");
  const evil = "<img src=x onerror=alert(1)>";
  renderLog(container, [{ n: 1, time: "12:03:04", text: evil }]);
  assert.ok(container.textContent.includes(evil));
  assert.ok(container.textContent.includes("12:03:04"));
  const tags = doc.created.map((node) => node.tagName);
  assert.ok(!tags.includes("IMG"), `created ${tags}`);
  for (const node of descendants(container)) {
    assert.ok(["DIV", "SPAN"].includes(node.tagName), node.tagName);
  }
});

test("drops_duplicate_lines_by_n", () => {
  const doc = new StubDocument();
  const container = doc.createElement("div");
  renderLog(container, [
    { n: 1, time: "a", text: "one" },
    { n: 2, time: "b", text: "two" },
  ]);
  renderLog(container, [
    { n: 2, time: "b", text: "two" },
    { n: 3, time: "c", text: "three" },
    { n: 3, time: "c", text: "three" },
  ]);
  assert.equal(container.childNodes.length, 3);
  assert.equal(container.childNodes[2].textContent, "cthree");
});

test("keeps_last_300_lines", () => {
  const doc = new StubDocument();
  const container = doc.createElement("div");
  assert.equal(MAX_LOG_LINES, 300);
  const lines = Array.from({ length: 350 }, (_, i) => ({ n: i + 1, time: "t", text: `l${i + 1}` }));
  renderLog(container, lines.slice(0, 200));
  renderLog(container, lines.slice(200));
  assert.equal(container.childNodes.length, 300);
  assert.equal(container.childNodes[0].textContent, "tl51");
  assert.equal(container.childNodes[299].textContent, "tl350");
});

test("ignores_malformed_lines", () => {
  const doc = new StubDocument();
  const container = doc.createElement("div");
  renderLog(container, [
    null,
    { n: "x", time: "t", text: "bad n" },
    { n: 4, time: 5, text: { toString: () => "obj" } },
    { n: 5, time: "t", text: "fine" },
  ]);
  assert.equal(container.childNodes.length, 1);
  assert.equal(container.childNodes[0].textContent, "tfine");
});

test("reset_starts_a_new_session_log", () => {
  const doc = new StubDocument();
  const container = doc.createElement("div");
  renderLog(container, [{ n: 9, time: "t", text: "old" }]);
  resetLog(container);
  assert.equal(container.childNodes.length, 0);
  renderLog(container, [{ n: 1, time: "t", text: "new" }]);
  assert.equal(container.childNodes.length, 1);
});

test("auto_scrolls_to_bottom", () => {
  const doc = new StubDocument();
  const container = doc.createElement("div");
  const lines = Array.from({ length: 30 }, (_, i) => ({ n: i + 1, time: "t", text: "x" }));
  renderLog(container, lines);
  assert.equal(container.scrollTop, container.scrollHeight);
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
