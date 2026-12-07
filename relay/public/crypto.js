// Remote-control crypto (spec §6): HKDF-SHA256 derivation and AES-256-GCM blobs.
// Pure WebCrypto, no library. Keys are derived as non-extractable CryptoKeys.

export const TO_PC = "to-pc";
export const TO_PHONE = "to-phone";
export const MAX_BLOB_CHARS = 16384;

const VERSION = 0x01;
const NONCE_LEN = 12;
const TAG_LEN = 16;
const SECRET_LEN = 32;
const PREFIX = "adbhelper-remote-v1";
const enc = new TextEncoder();
const dec = new TextDecoder("utf-8", { fatal: true });

function subtle() {
  return globalThis.crypto.subtle;
}

/** Bytes -> base64url without padding. */
export function b64urlEncode(bytes) {
  let bin = "";
  for (let i = 0; i < bytes.length; i += 1) bin += String.fromCharCode(bytes[i]);
  return btoa(bin).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

/** base64url without padding -> bytes, or null if the text is not valid. */
export function b64urlDecode(text) {
  if (typeof text !== "string" || !/^[A-Za-z0-9_-]*$/.test(text) || text.length % 4 === 1) {
    return null;
  }
  const padded = text.replace(/-/g, "+").replace(/_/g, "/") + "===".slice((text.length + 3) % 4);
  let bin;
  try {
    bin = atob(padded);
  } catch {
    return null;
  }
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i += 1) out[i] = bin.charCodeAt(i);
  return out;
}

function aad(direction) {
  if (direction !== TO_PC && direction !== TO_PHONE) throw new Error("bad direction");
  return enc.encode(`${PREFIX}/${direction}`);
}

function hkdf(info) {
  return { name: "HKDF", hash: "SHA-256", salt: enc.encode(PREFIX), info: enc.encode(info) };
}

/** Derives both mailbox IDs and both AES keys from the base64url secret. */
export async function deriveKeys(secretB64) {
  const secret = b64urlDecode(secretB64);
  if (!secret || secret.length !== SECRET_LEN) throw new Error("bad secret");
  const ikm = await subtle().importKey("raw", secret, "HKDF", false, ["deriveBits", "deriveKey"]);
  const box = async (info) => b64urlEncode(new Uint8Array(await subtle().deriveBits(hkdf(info), ikm, 256)));
  const key = (info) =>
    subtle().deriveKey(hkdf(info), ikm, { name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]);
  const [boxToPc, boxToPhone, keyToPc, keyToPhone] = await Promise.all([
    box("box-to-pc"),
    box("box-to-phone"),
    key("key-to-pc"),
    key("key-to-phone"),
  ]);
  return { boxToPc, boxToPhone, keyToPc, keyToPhone };
}

/** Seals with a caller-chosen nonce. Only for test vectors; use `seal`. */
export async function sealWithNonce(key, direction, obj, nonce) {
  if (!(nonce instanceof Uint8Array) || nonce.length !== NONCE_LEN) throw new Error("bad nonce");
  const plain = enc.encode(JSON.stringify(obj));
  const ct = new Uint8Array(
    await subtle().encrypt(
      { name: "AES-GCM", iv: nonce, additionalData: aad(direction), tagLength: TAG_LEN * 8 },
      key,
      plain,
    ),
  );
  const blob = new Uint8Array(1 + NONCE_LEN + ct.length);
  blob[0] = VERSION;
  blob.set(nonce, 1);
  blob.set(ct, 1 + NONCE_LEN);
  const text = b64urlEncode(blob);
  if (text.length > MAX_BLOB_CHARS) throw new Error("blob too large");
  return text;
}

/** JSON-encodes `obj` and seals it with a fresh random nonce. */
export function seal(key, direction, obj) {
  return sealWithNonce(key, direction, obj, globalThis.crypto.getRandomValues(new Uint8Array(NONCE_LEN)));
}

/** Opens a blob; `null` for anything that is not a valid sealed JSON object. */
export async function open(key, direction, blob) {
  try {
    if (typeof blob !== "string" || blob.length > MAX_BLOB_CHARS) return null;
    const bytes = b64urlDecode(blob);
    if (!bytes || bytes.length < 1 + NONCE_LEN + TAG_LEN || bytes[0] !== VERSION) return null;
    const plain = await subtle().decrypt(
      {
        name: "AES-GCM",
        iv: bytes.subarray(1, 1 + NONCE_LEN),
        additionalData: aad(direction),
        tagLength: TAG_LEN * 8,
      },
      key,
      bytes.subarray(1 + NONCE_LEN),
    );
    const obj = JSON.parse(dec.decode(plain));
    if (obj === null || typeof obj !== "object" || Array.isArray(obj)) return null;
    return obj;
  } catch {
    return null;
  }
}
