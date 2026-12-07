// Run with: node --test relay/tests/request.test.mjs
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { getRequest } from "../public/app.js";

test("poll_says_phone_for_the_usage_counts", () => {
  assert.deepEqual(getRequest("abc", 12), { op: "get", box: "abc", after: 12, r: "phone" });
});

test("activity_panel_is_not_a_live_region", () => {
  // Every state message re-renders the panel; a live region would make screen readers read it all again.
  const page = readFileSync(new URL("../public/index.php", import.meta.url), "utf8");
  const panel = page.match(/<div id="activity"[^>]*>/);
  assert.ok(panel, "panel present");
  assert.ok(!panel[0].includes("aria-live"), panel[0]);
});
