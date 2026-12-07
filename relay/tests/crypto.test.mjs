// Run with: node relay/tests/crypto.test.mjs
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { deriveKeys, open, seal, sealWithNonce, TO_PC, TO_PHONE } from "../public/crypto.js";

const vectors = JSON.parse(
  readFileSync(new URL("../test-vectors.json", import.meta.url), "utf8"),
);

const hexBytes = (hex) => Uint8Array.from(hex.match(/../g).map((b) => parseInt(b, 16)));

const tests = [];
const test = (name, fn) => tests.push([name, fn]);

test("derives_vector_boxes", async () => {
  const keys = await deriveKeys(vectors.secret);
  assert.equal(keys.boxToPc, vectors.box_to_pc);
  assert.equal(keys.boxToPhone, vectors.box_to_phone);
  assert.equal(keys.keyToPc.extractable, false);
  assert.equal(keys.keyToPhone.extractable, false);
});

test("rejects_bad_secret", async () => {
  await assert.rejects(deriveKeys("AAEC"));
  await assert.rejects(deriveKeys("not base64!"));
  await assert.rejects(deriveKeys(vectors.secret + "A"));
});

test("opens_vector_blob", async () => {
  const keys = await deriveKeys(vectors.secret);
  const obj = await open(keys.keyToPc, TO_PC, vectors.blob_to_pc);
  assert.deepEqual(obj, JSON.parse(vectors.plaintext));
});

test("rejects_tampered_blob", async () => {
  const keys = await deriveKeys(vectors.secret);
  const blob = vectors.blob_to_pc;
  const flip = (index) => {
    const bytes = Buffer.from(blob, "base64url");
    bytes[index] ^= 0x01;
    return bytes.toString("base64url");
  };
  // Flipped bit in the tag, the ciphertext and the nonce.
  assert.equal(await open(keys.keyToPc, TO_PC, flip(-1 + Buffer.from(blob, "base64url").length)), null);
  assert.equal(await open(keys.keyToPc, TO_PC, flip(14)), null);
  assert.equal(await open(keys.keyToPc, TO_PC, flip(5)), null);
  // Wrong direction (AAD) and wrong key.
  assert.equal(await open(keys.keyToPc, TO_PHONE, blob), null);
  assert.equal(await open(keys.keyToPhone, TO_PC, blob), null);
  // Unknown version byte.
  const bytes = Buffer.from(blob, "base64url");
  bytes[0] = 0x02;
  assert.equal(await open(keys.keyToPc, TO_PC, bytes.toString("base64url")), null);
  // Garbage, too short, oversize.
  assert.equal(await open(keys.keyToPc, TO_PC, "***"), null);
  assert.equal(await open(keys.keyToPc, TO_PC, "AQAB"), null);
  assert.equal(await open(keys.keyToPc, TO_PC, "A".repeat(16_385)), null);
});

test("rust_and_js_agree", async () => {
  const keys = await deriveKeys(vectors.secret);
  // The Rust-made vector blob opens in JS ...
  const obj = await open(keys.keyToPc, TO_PC, vectors.blob_to_pc);
  assert.equal(JSON.stringify(obj), vectors.plaintext);
  // ... and JS with the same nonce produces the identical blob.
  const blob = await sealWithNonce(keys.keyToPc, TO_PC, obj, hexBytes(vectors.nonce_hex));
  assert.equal(blob, vectors.blob_to_pc);
});

test("key_to_phone_matches_vector", async () => {
  const keys = await deriveKeys(vectors.secret);
  const blob = await seal(keys.keyToPhone, TO_PHONE, { t: "state", q: 1 });
  const bytes = Buffer.from(blob, "base64url");
  assert.equal(bytes[0], 0x01);
  const raw = await crypto.subtle.importKey(
    "raw", hexBytes(vectors.key_to_phone_hex), "AES-GCM", false, ["decrypt"],
  );
  const plain = await crypto.subtle.decrypt(
    {
      name: "AES-GCM",
      iv: bytes.subarray(1, 13),
      additionalData: new TextEncoder().encode("adbhelper-remote-v1/to-phone"),
    },
    raw,
    bytes.subarray(13),
  );
  assert.deepEqual(JSON.parse(new TextDecoder().decode(plain)), { t: "state", q: 1 });
});

test("seal_round_trip_uses_fresh_nonce", async () => {
  const keys = await deriveKeys(vectors.secret);
  const a = await seal(keys.keyToPc, TO_PC, { t: "watch" });
  const b = await seal(keys.keyToPc, TO_PC, { t: "watch" });
  assert.notEqual(a, b);
  assert.match(a, /^[A-Za-z0-9_-]+$/);
  assert.deepEqual(await open(keys.keyToPc, TO_PC, a), { t: "watch" });
});

test("open_rejects_non_object_json", async () => {
  const keys = await deriveKeys(vectors.secret);
  const blob = await seal(keys.keyToPhone, TO_PHONE, [1, 2]);
  assert.equal(await open(keys.keyToPhone, TO_PHONE, blob), null);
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
