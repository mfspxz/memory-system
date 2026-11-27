//! comms-identity — the Reticulum profile's identity layer, translated
//! for organelles.
//!
//! One keyset per entity: X25519 (encryption) + Ed25519 (signing),
//! exactly as RNS defines it. The public key is 64 bytes
//! (X25519 pub ‖ Ed25519 pub); the identity hash is SHA-256 of the
//! public key truncated to 16 bytes. A destination address is
//! SHA-256(name_hash ‖ identity_hash) truncated to 16 bytes, where
//! name_hash is SHA-256 of the dotted full name truncated to 10
//! bytes. Announces are built and verified in the RNS 1.6.1 wire
//! shape:
//!
//!   announce_data = pubkey(64) ‖ name_hash(10) ‖ random_hash(10)
//!                   ‖ ratchet(0|32) ‖ signature(64) ‖ app_data
//!   signed_data   = destination_hash(16) ‖ pubkey ‖ name_hash
//!                   ‖ random_hash ‖ ratchet ‖ app_data
//!
//! Byte-compatibility is proven in tests against vectors generated
//! by the local Python RNS 1.6.1 checkout, and cross-checked
//! against the `rns-core` Rust implementation (a dependency; its
//! source is never vendored here).
//!
//! Identity persistence is explicit: RNS does not persist
//! identities automatically, and an organelle that restarts with a
//! fresh identity is unreachable at its old address. Callers use
//! [`Identity::save_private_key`] / [`Identity::load_private_key`].

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::Path;
use x25519_dalek::{PublicKey as XPublicKey, StaticSecret};

pub const TRUNCATED_HASH_LENGTH: usize = 16;
pub const NAME_HASH_LENGTH: usize = 10;
pub const KEY_SIZE: usize = 64;
pub const SIG_LENGTH: usize = 64;
pub const RATCHET_LENGTH: usize = 32;

#[derive(Debug)]
pub enum IdentityError {
    BadPrivateKeyLength(usize),
    BadPublicKeyLength(usize),
    BadSignature,
    BadAnnounce(String),
    Io(std::io::Error),
}

impl std::fmt::Display for IdentityError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IdentityError::BadPrivateKeyLength(n) => {
                write!(f, "private key must be 64 bytes, got {n}")
            }
            IdentityError::BadPublicKeyLength(n) => {
                write!(f, "public key must be 64 bytes, got {n}")
            }
            IdentityError::BadSignature => write!(f, "signature verification failed"),
            IdentityError::BadAnnounce(m) => write!(f, "bad announce: {m}"),
            IdentityError::Io(e) => write!(f, "io: {e}"),
        }
    }
}
impl std::error::Error for IdentityError {}
impl From<std::io::Error> for IdentityError {
    fn from(e: std::io::Error) -> Self {
        IdentityError::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, IdentityError>;

/// Read `n` bytes of OS randomness. Used for identity and ratchet
/// generation; deterministic construction is via
/// [`Identity::from_private_bytes`].
pub fn random_bytes(n: usize) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut buf = vec![0u8; n];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut buf)?;
    Ok(buf)
}

pub fn full_hash(data: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize().into()
}

pub fn truncated_hash(data: &[u8]) -> [u8; TRUNCATED_HASH_LENGTH] {
    let f = full_hash(data);
    let mut out = [0u8; TRUNCATED_HASH_LENGTH];
    out.copy_from_slice(&f[..TRUNCATED_HASH_LENGTH]);
    out
}

/// SHA-256 of the dotted full name, truncated to 10 bytes
/// (RNS `Destination.name_hash`).
pub fn name_hash(full_name: &str) -> [u8; NAME_HASH_LENGTH] {
    let f = full_hash(full_name.as_bytes());
    let mut out = [0u8; NAME_HASH_LENGTH];
    out.copy_from_slice(&f[..NAME_HASH_LENGTH]);
    out
}

/// The full dotted name for an app + aspects, as RNS expands it
/// (without the identity suffix).
pub fn expand_name(app_name: &str, aspects: &[&str]) -> String {
    let mut s = app_name.to_string();
    for a in aspects {
        s.push('.');
        s.push_str(a);
    }
    s
}

/// Destination hash for a name + identity hash
/// (RNS `Destination.hash`): SHA-256(name_hash ‖ identity_hash)[:16].
pub fn destination_hash(full_name: &str, identity_hash: &[u8; 16]) -> [u8; 16] {
    let nh = name_hash(full_name);
    let mut mat = Vec::with_capacity(NAME_HASH_LENGTH + 16);
    mat.extend_from_slice(&nh);
    mat.extend_from_slice(identity_hash);
    truncated_hash(&mat)
}

/// A Reticulum-profile identity: one X25519 + Ed25519 keyset.
pub struct Identity {
    encryption: StaticSecret,
    signing: SigningKey,
}

impl Identity {
    /// Generate a fresh identity from OS randomness.
    pub fn generate() -> Result<Self> {
        let raw = random_bytes(KEY_SIZE)?;
        Self::from_private_bytes(&raw)
    }

    /// Build from the 64-byte private key (X25519 priv ‖ Ed25519 seed),
    /// the RNS private-key layout.
    pub fn from_private_bytes(bytes: &[u8]) -> Result<Self> {
        if bytes.len() != KEY_SIZE {
            return Err(IdentityError::BadPrivateKeyLength(bytes.len()));
        }
        let mut x = [0u8; 32];
        x.copy_from_slice(&bytes[..32]);
        let mut e = [0u8; 32];
        e.copy_from_slice(&bytes[32..]);
        Ok(Identity {
            encryption: StaticSecret::from(x),
            signing: SigningKey::from_bytes(&e),
        })
    }

    pub fn private_bytes(&self) -> [u8; KEY_SIZE] {
        let mut out = [0u8; KEY_SIZE];
        out[..32].copy_from_slice(&self.encryption.to_bytes());
        out[32..].copy_from_slice(&self.signing.to_bytes());
        out
    }

    /// 64-byte public key: X25519 pub ‖ Ed25519 pub.
    pub fn public_bytes(&self) -> [u8; KEY_SIZE] {
        let mut out = [0u8; KEY_SIZE];
        out[..32].copy_from_slice(XPublicKey::from(&self.encryption).as_bytes());
        out[32..].copy_from_slice(self.signing.verifying_key().as_bytes());
        out
    }

    /// Identity hash: SHA-256(public key) truncated to 16 bytes.
    pub fn hash(&self) -> [u8; TRUNCATED_HASH_LENGTH] {
        truncated_hash(&self.public_bytes())
    }

    pub fn hexhash(&self) -> String {
        hex::encode(self.hash())
    }

    /// The destination hash of `app_name.aspects…` for this identity.
    pub fn destination(&self, app_name: &str, aspects: &[&str]) -> [u8; 16] {
        destination_hash(&expand_name(app_name, aspects), &self.hash())
    }

    pub fn sign(&self, data: &[u8]) -> [u8; SIG_LENGTH] {
        self.signing.sign(data).to_bytes()
    }

    /// Verify a signature by a peer from its 64-byte public key.
    pub fn verify(peer_public: &[u8], data: &[u8], signature: &[u8]) -> Result<()> {
        if peer_public.len() != KEY_SIZE {
            return Err(IdentityError::BadPublicKeyLength(peer_public.len()));
        }
        if signature.len() != SIG_LENGTH {
            return Err(IdentityError::BadSignature);
        }
        let mut e = [0u8; 32];
        e.copy_from_slice(&peer_public[32..]);
        let vk = VerifyingKey::from_bytes(&e).map_err(|_| IdentityError::BadSignature)?;
        let mut s = [0u8; SIG_LENGTH];
        s.copy_from_slice(signature);
        vk.verify(data, &Signature::from_bytes(&s))
            .map_err(|_| IdentityError::BadSignature)
    }

    /// X25519 agreement with a peer's X25519 public key (32 bytes).
    pub fn exchange(&self, peer_x_public: &[u8; 32]) -> [u8; 32] {
        *self
            .encryption
            .diffie_hellman(&XPublicKey::from(*peer_x_public))
            .as_bytes()
    }

    /// Persist the private key (hex, one line) — explicit, caller-chosen path.
    pub fn save_private_key(&self, path: &Path) -> Result<()> {
        std::fs::write(path, hex::encode(self.private_bytes()))?;
        Ok(())
    }

    pub fn load_private_key(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)?;
        let bytes = hex::decode(text.trim()).map_err(|e| IdentityError::BadAnnounce(e.to_string()))?;
        Self::from_private_bytes(&bytes)
    }
}

/// A rotating ratchet keypair (X25519), published in announces for
/// forward secrecy on link-less packets.
pub struct Ratchet {
    secret: StaticSecret,
}

impl Ratchet {
    pub fn generate() -> Result<Self> {
        let raw = random_bytes(32)?;
        let mut b = [0u8; 32];
        b.copy_from_slice(&raw);
        Ok(Ratchet {
            secret: StaticSecret::from(b),
        })
    }

    pub fn from_bytes(bytes: &[u8; 32]) -> Self {
        Ratchet {
            secret: StaticSecret::from(*bytes),
        }
    }

    pub fn public_bytes(&self) -> [u8; RATCHET_LENGTH] {
        *XPublicKey::from(&self.secret).as_bytes()
    }

    /// Ratchet id: SHA-256(ratchet public key) truncated to 10 bytes
    /// (RNS `Identity._ratchet_id`).
    pub fn id(&self) -> [u8; NAME_HASH_LENGTH] {
        let f = full_hash(&self.public_bytes());
        let mut out = [0u8; NAME_HASH_LENGTH];
        out.copy_from_slice(&f[..NAME_HASH_LENGTH]);
        out
    }

    pub fn exchange(&self, peer_x_public: &[u8; 32]) -> [u8; 32] {
        *self
            .secret
            .diffie_hellman(&XPublicKey::from(*peer_x_public))
            .as_bytes()
    }
}

/// A parsed, verifiable announce in the RNS wire shape.
#[derive(Debug, Clone, Serialize)]
pub struct Announce {
    pub destination_hash: [u8; 16],
    #[serde(serialize_with = "hex64")]
    pub public_key: [u8; KEY_SIZE],
    pub name_hash: [u8; NAME_HASH_LENGTH],
    pub random_hash: [u8; 10],
    pub ratchet: Option<[u8; RATCHET_LENGTH]>,
    #[serde(serialize_with = "hex64")]
    pub signature: [u8; SIG_LENGTH],
    pub app_data: Vec<u8>,
}

fn hex64<S: serde::Serializer>(b: &[u8], s: S) -> std::result::Result<S::Ok, S::Error> {
    s.serialize_str(&hex::encode(b))
}

impl Announce {
    /// Build + sign an announce for one of `identity`'s destinations.
    /// `random_hash` is caller-supplied (RNS uses 5 random bytes ‖
    /// 5 bytes of epoch seconds) so tests and callers control it.
    pub fn build(
        identity: &Identity,
        full_name: &str,
        random_hash: [u8; 10],
        ratchet: Option<&Ratchet>,
        app_data: &[u8],
    ) -> Announce {
        let nh = name_hash(full_name);
        let dh = destination_hash(full_name, &identity.hash());
        let ratchet_pub = ratchet.map(|r| r.public_bytes());
        let mut signed = Vec::new();
        signed.extend_from_slice(&dh);
        signed.extend_from_slice(&identity.public_bytes());
        signed.extend_from_slice(&nh);
        signed.extend_from_slice(&random_hash);
        if let Some(rp) = &ratchet_pub {
            signed.extend_from_slice(rp);
        }
        signed.extend_from_slice(app_data);
        let signature = identity.sign(&signed);
        Announce {
            destination_hash: dh,
            public_key: identity.public_bytes(),
            name_hash: nh,
            random_hash,
            ratchet: ratchet_pub,
            signature,
            app_data: app_data.to_vec(),
        }
    }

    /// Serialize to the RNS announce_data wire shape.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&self.public_key);
        out.extend_from_slice(&self.name_hash);
        out.extend_from_slice(&self.random_hash);
        if let Some(r) = &self.ratchet {
            out.extend_from_slice(r);
        }
        out.extend_from_slice(&self.signature);
        out.extend_from_slice(&self.app_data);
        out
    }

    /// Parse from wire bytes. `destination_hash` is taken from the
    /// packet header (as in RNS, it is not inside announce_data);
    /// `has_ratchet` is the packet context flag.
    pub fn parse(
        destination_hash: [u8; 16],
        data: &[u8],
        has_ratchet: bool,
    ) -> Result<Announce> {
        let fixed = KEY_SIZE + NAME_HASH_LENGTH + 10 + SIG_LENGTH;
        let ratchet_len = if has_ratchet { RATCHET_LENGTH } else { 0 };
        if data.len() < fixed + ratchet_len {
            return Err(IdentityError::BadAnnounce(format!(
                "announce too short: {} < {}",
                data.len(),
                fixed + ratchet_len
            )));
        }
        let mut off = 0;
        let mut public_key = [0u8; KEY_SIZE];
        public_key.copy_from_slice(&data[off..off + KEY_SIZE]);
        off += KEY_SIZE;
        let mut nh = [0u8; NAME_HASH_LENGTH];
        nh.copy_from_slice(&data[off..off + NAME_HASH_LENGTH]);
        off += NAME_HASH_LENGTH;
        let mut random_hash = [0u8; 10];
        random_hash.copy_from_slice(&data[off..off + 10]);
        off += 10;
        let ratchet = if has_ratchet {
            let mut r = [0u8; RATCHET_LENGTH];
            r.copy_from_slice(&data[off..off + RATCHET_LENGTH]);
            off += RATCHET_LENGTH;
            Some(r)
        } else {
            None
        };
        let mut signature = [0u8; SIG_LENGTH];
        signature.copy_from_slice(&data[off..off + SIG_LENGTH]);
        off += SIG_LENGTH;
        let app_data = data[off..].to_vec();
        Ok(Announce {
            destination_hash,
            public_key,
            name_hash: nh,
            random_hash,
            ratchet,
            signature,
            app_data,
        })
    }

    /// The identity hash implied by the announced public key.
    pub fn announced_identity_hash(&self) -> [u8; 16] {
        truncated_hash(&self.public_key)
    }

    /// Verify: the announced name + identity must hash to the
    /// destination hash, and the signature must cover
    /// destination ‖ public ‖ name_hash ‖ random ‖ ratchet ‖ app_data
    /// under the announced Ed25519 key.
    pub fn verify(&self, full_name: &str) -> Result<()> {
        if self.name_hash != name_hash(full_name) {
            return Err(IdentityError::BadAnnounce(
                "name hash does not match the expected name".into(),
            ));
        }
        let expect = destination_hash(full_name, &self.announced_identity_hash());
        if expect != self.destination_hash {
            return Err(IdentityError::BadAnnounce(
                "destination hash does not match name + identity".into(),
            ));
        }
        let mut signed = Vec::new();
        signed.extend_from_slice(&self.destination_hash);
        signed.extend_from_slice(&self.public_key);
        signed.extend_from_slice(&self.name_hash);
        signed.extend_from_slice(&self.random_hash);
        if let Some(r) = &self.ratchet {
            signed.extend_from_slice(r);
        }
        signed.extend_from_slice(&self.app_data);
        Identity::verify(&self.public_key, &signed, &self.signature)
    }
}
