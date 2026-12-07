//! Secret, key derivation and sealed message blobs (spec section 6).

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN};
use ring::hkdf::{KeyType, Prk, Salt, HKDF_SHA256};
use ring::rand::{SecureRandom, SystemRandom};

const SALT: &[u8] = b"adbhelper-remote-v1";
const AAD_TO_PC: &[u8] = b"adbhelper-remote-v1/to-pc";
const AAD_TO_PHONE: &[u8] = b"adbhelper-remote-v1/to-phone";
const VERSION: u8 = 0x01;
const TAG_LEN: usize = 16;
/// Longest accepted blob, in base64url characters.
pub const MAX_BLOB_CHARS: usize = 16_384;

/// The 32 random bytes shared by the PC and paired phones.
pub struct Secret([u8; 32]);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(…)")
    }
}

impl Secret {
    pub fn generate() -> Secret {
        let mut bytes = [0u8; 32];
        SystemRandom::new()
            .fill(&mut bytes)
            .expect("the OS random number generator failed");
        Secret(bytes)
    }

    pub fn from_b64(text: &str) -> Option<Secret> {
        let bytes = URL_SAFE_NO_PAD.decode(text).ok()?;
        Some(Secret(bytes.try_into().ok()?))
    }

    pub fn to_b64(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    ToPc,
    ToPhone,
}

impl Direction {
    fn aad(self) -> &'static [u8] {
        match self {
            Direction::ToPc => AAD_TO_PC,
            Direction::ToPhone => AAD_TO_PHONE,
        }
    }
}

/// Mailbox IDs and AEAD keys derived from a [`Secret`].
pub struct Keys {
    pub box_to_pc: String,
    pub box_to_phone: String,
    key_to_pc: LessSafeKey,
    key_to_phone: LessSafeKey,
    #[cfg(test)]
    raw_keys: ([u8; 32], [u8; 32]),
}

struct Len32;
impl KeyType for Len32 {
    fn len(&self) -> usize {
        32
    }
}

fn expand(prk: &Prk, info: &str) -> [u8; 32] {
    let mut out = [0u8; 32];
    prk.expand(&[info.as_bytes()], Len32)
        .and_then(|okm| okm.fill(&mut out))
        .expect("HKDF output length is valid");
    out
}

fn aead_key(bytes: &[u8; 32]) -> LessSafeKey {
    LessSafeKey::new(UnboundKey::new(&AES_256_GCM, bytes).expect("key length is 32"))
}

impl Keys {
    pub fn derive(secret: &Secret) -> Keys {
        let prk = Salt::new(HKDF_SHA256, SALT).extract(&secret.0);
        let to_pc = expand(&prk, "key-to-pc");
        let to_phone = expand(&prk, "key-to-phone");
        Keys {
            box_to_pc: URL_SAFE_NO_PAD.encode(expand(&prk, "box-to-pc")),
            box_to_phone: URL_SAFE_NO_PAD.encode(expand(&prk, "box-to-phone")),
            key_to_pc: aead_key(&to_pc),
            key_to_phone: aead_key(&to_phone),
            #[cfg(test)]
            raw_keys: (to_pc, to_phone),
        }
    }

    fn key(&self, dir: Direction) -> &LessSafeKey {
        match dir {
            Direction::ToPc => &self.key_to_pc,
            Direction::ToPhone => &self.key_to_phone,
        }
    }

    pub fn seal(&self, dir: Direction, plaintext: &[u8]) -> String {
        let mut nonce = [0u8; NONCE_LEN];
        SystemRandom::new()
            .fill(&mut nonce)
            .expect("the OS random number generator failed");
        self.seal_inner(dir, nonce, plaintext)
    }

    fn seal_inner(&self, dir: Direction, nonce: [u8; NONCE_LEN], plaintext: &[u8]) -> String {
        let mut data = plaintext.to_vec();
        self.key(dir)
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(dir.aad()),
                &mut data,
            )
            .expect("AES-GCM sealing cannot fail for in-memory data");
        let mut blob = Vec::with_capacity(1 + NONCE_LEN + data.len());
        blob.push(VERSION);
        blob.extend_from_slice(&nonce);
        blob.extend_from_slice(&data);
        URL_SAFE_NO_PAD.encode(blob)
    }

    /// `None` for bad base64, wrong version, oversize blobs or a failed tag.
    pub fn open(&self, dir: Direction, blob: &str) -> Option<Vec<u8>> {
        if blob.len() > MAX_BLOB_CHARS {
            return None;
        }
        let bytes = URL_SAFE_NO_PAD.decode(blob).ok()?;
        if bytes.len() < 1 + NONCE_LEN + TAG_LEN || bytes[0] != VERSION {
            return None;
        }
        let nonce: [u8; NONCE_LEN] = bytes[1..1 + NONCE_LEN].try_into().ok()?;
        let mut data = bytes[1 + NONCE_LEN..].to_vec();
        let plain = self
            .key(dir)
            .open_in_place(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(dir.aad()),
                &mut data,
            )
            .ok()?;
        Some(plain.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VECTORS: &str = include_str!("../../relay/test-vectors.json");

    fn vectors() -> serde_json::Value {
        serde_json::from_str(VECTORS).unwrap()
    }

    fn v(name: &str) -> String {
        vectors()[name].as_str().unwrap().to_string()
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn vector_keys() -> Keys {
        Keys::derive(&Secret::from_b64(&v("secret")).unwrap())
    }

    #[test]
    fn derivation_matches_vectors() {
        let keys = vector_keys();
        assert_eq!(keys.box_to_pc, v("box_to_pc"));
        assert_eq!(keys.box_to_phone, v("box_to_phone"));
        assert_eq!(hex(&keys.raw_keys.0), v("key_to_pc_hex"));
        assert_eq!(hex(&keys.raw_keys.1), v("key_to_phone_hex"));
    }

    #[test]
    fn fixed_nonce_blob_matches_vector() {
        let nonce: [u8; NONCE_LEN] = core::array::from_fn(|i| i as u8);
        assert_eq!(hex(&nonce), v("nonce_hex"));
        let blob = vector_keys().seal_inner(Direction::ToPc, nonce, v("plaintext").as_bytes());
        assert_eq!(blob, v("blob_to_pc"));
        let opened = vector_keys().open(Direction::ToPc, &blob).unwrap();
        assert_eq!(opened, v("plaintext").as_bytes());
    }

    #[test]
    fn seal_open_round_trip() {
        let keys = Keys::derive(&Secret::generate());
        for dir in [Direction::ToPc, Direction::ToPhone] {
            let blob = keys.seal(dir, b"hello");
            assert_eq!(keys.open(dir, &blob).unwrap(), b"hello");
        }
        assert_ne!(
            keys.seal(Direction::ToPc, b"x"),
            keys.seal(Direction::ToPc, b"x")
        );
    }

    #[test]
    fn secret_round_trip_and_debug() {
        let secret = Secret::generate();
        let again = Secret::from_b64(&secret.to_b64()).unwrap();
        assert_eq!(secret.0, again.0);
        assert_eq!(format!("{secret:?}"), "Secret(…)");
        assert!(Secret::from_b64("short").is_none());
    }

    #[test]
    fn open_rejects_wrong_direction() {
        let keys = vector_keys();
        let blob = keys.seal(Direction::ToPc, b"hello");
        assert!(keys.open(Direction::ToPhone, &blob).is_none());
    }

    #[test]
    fn open_rejects_unknown_version() {
        let keys = vector_keys();
        let mut bytes = URL_SAFE_NO_PAD
            .decode(keys.seal(Direction::ToPc, b"hello"))
            .unwrap();
        bytes[0] = 0x02;
        assert!(keys
            .open(Direction::ToPc, &URL_SAFE_NO_PAD.encode(bytes))
            .is_none());
    }

    #[test]
    fn open_rejects_tampered_tag() {
        let keys = vector_keys();
        let mut bytes = URL_SAFE_NO_PAD
            .decode(keys.seal(Direction::ToPc, b"hello"))
            .unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        assert!(keys
            .open(Direction::ToPc, &URL_SAFE_NO_PAD.encode(bytes))
            .is_none());
    }

    #[test]
    fn size_limit_is_enforced_exactly() {
        let keys = vector_keys();
        // blob bytes = 1 + 12 + plaintext + 16; 12 288 bytes = 16 384 chars.
        let at_limit = keys.seal(Direction::ToPc, &vec![7u8; 12_288 - 29]);
        assert_eq!(at_limit.len(), MAX_BLOB_CHARS);
        assert_eq!(keys.open(Direction::ToPc, &at_limit).unwrap().len(), 12_259);
        let over = keys.seal(Direction::ToPc, &vec![7u8; 12_291 - 29]);
        assert!(over.len() > MAX_BLOB_CHARS);
        assert!(keys.open(Direction::ToPc, &over).is_none());
    }

    #[test]
    fn open_rejects_oversize_and_garbage() {
        let keys = vector_keys();
        assert!(keys.open(Direction::ToPc, &"A".repeat(16_386)).is_none());
        assert!(keys.open(Direction::ToPc, "!!not base64!!").is_none());
        assert!(keys.open(Direction::ToPc, "").is_none());
    }
}
