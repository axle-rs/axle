use std::fmt;

use axle_hash::Hash;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::Sha256;

pub const KEY_LENGTH: usize = 32;
const MAGIC: &[u8; 4] = b"AXLE";
const VERSION: u8 = 1;
const SIGNED: u8 = 1;
const ENCRYPTED: u8 = 2;
const HEADER: usize = MAGIC.len() + 2;
const SIGNATURE: usize = 32;
const NONCE: usize = 24;
const SIGNATURE_INFO: &[u8] = b"axle remote cache signature 1";
const ENCRYPTION_INFO: &[u8] = b"axle remote cache encryption 1";

#[derive(Default, Clone)]
pub struct Keys {
    signature: Option<[u8; 32]>,
    encryption: Option<[u8; 32]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyError {
    Signature,
    Encryption,
}

impl fmt::Display for KeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let which = match self {
            Self::Signature => "signature",
            Self::Encryption => "encryption",
        };
        write!(f, "the {which} key is shorter than {KEY_LENGTH} characters")
    }
}

impl std::error::Error for KeyError {}

impl fmt::Debug for Keys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Keys")
            .field("signature", &self.signature.is_some())
            .field("encryption", &self.encryption.is_some())
            .finish()
    }
}

fn derived(secret: &str, info: &[u8], short: KeyError) -> Result<[u8; 32], KeyError> {
    if secret.chars().count() < KEY_LENGTH {
        return Err(short);
    }
    let mut key = [0; 32];
    Hkdf::<Sha256>::new(None, secret.as_bytes())
        .expand(info, &mut key)
        .map_err(|_| short)?;
    Ok(key)
}

impl Keys {
    pub fn new(signature: Option<&str>, encryption: Option<&str>) -> Result<Self, KeyError> {
        Ok(Self {
            signature: signature
                .map(|secret| derived(secret, SIGNATURE_INFO, KeyError::Signature))
                .transpose()?,
            encryption: encryption
                .map(|secret| derived(secret, ENCRYPTION_INFO, KeyError::Encryption))
                .transpose()?,
        })
    }

    fn flags(&self) -> u8 {
        let mut flags = 0;
        if self.signature.is_some() {
            flags |= SIGNED;
        }
        if self.encryption.is_some() {
            flags |= ENCRYPTED;
        }
        flags
    }

    fn mac(key: &[u8; 32], hash: &Hash, header: &[u8], rest: &[u8]) -> Hmac<Sha256> {
        let mut mac = <Hmac<Sha256>>::new_from_slice(key).expect("HMAC takes a key of any length");
        mac.update(hash.as_str().as_bytes());
        mac.update(header);
        mac.update(rest);
        mac
    }

    pub fn seal(&self, hash: &Hash, plain: &[u8]) -> Result<Vec<u8>, String> {
        let header = [MAGIC.as_slice(), &[VERSION, self.flags()]].concat();
        let rest = match &self.encryption {
            Some(key) => {
                let mut nonce = [0; NONCE];
                getrandom::fill(&mut nonce)
                    .map_err(|error| format!("the system gave no random numbers: {error}"))?;
                let sealed = XChaCha20Poly1305::new(key.into())
                    .encrypt(
                        &XNonce::from(nonce),
                        Payload {
                            msg: plain,
                            aad: hash.as_str().as_bytes(),
                        },
                    )
                    .map_err(|_| "it couldn't be encrypted".to_owned())?;
                [nonce.as_slice(), &sealed].concat()
            }
            None => plain.to_vec(),
        };
        let signature = self.signature.as_ref().map_or_else(Vec::new, |key| {
            Self::mac(key, hash, &header, &rest)
                .finalize()
                .into_bytes()
                .to_vec()
        });
        Ok([header, signature, rest].concat())
    }

    pub fn open(&self, hash: &Hash, bytes: &[u8]) -> Result<Vec<u8>, String> {
        let (header, body) = bytes
            .split_at_checked(HEADER)
            .filter(|(header, _)| header.starts_with(MAGIC))
            .ok_or("it isn't an Axle cache entry")?;
        if header[MAGIC.len()] != VERSION {
            return Err(format!(
                "it was written in format {}, which this version of Axle doesn't read",
                header[MAGIC.len()]
            ));
        }
        let flags = header[MAGIC.len() + 1];
        if flags & !(SIGNED | ENCRYPTED) != 0 {
            return Err("it has flags this version of Axle doesn't know".to_owned());
        }
        let body = if flags & SIGNED == 0 {
            if self.signature.is_some() {
                return Err("it isn't signed".to_owned());
            }
            body
        } else {
            let (signature, rest) = body.split_at_checked(SIGNATURE).ok_or("it's cut short")?;
            if let Some(key) = &self.signature {
                Self::mac(key, hash, header, rest)
                    .verify_slice(signature)
                    .map_err(|_| "its signature doesn't match".to_owned())?;
            }
            rest
        };
        match (&self.encryption, flags & ENCRYPTED != 0) {
            (Some(key), true) => {
                let (nonce, sealed) = body.split_at_checked(NONCE).ok_or("it's cut short")?;
                let nonce: [u8; NONCE] = nonce.try_into().map_err(|_| "it's cut short")?;
                XChaCha20Poly1305::new(key.into())
                    .decrypt(
                        &XNonce::from(nonce),
                        Payload {
                            msg: sealed,
                            aad: hash.as_str().as_bytes(),
                        },
                    )
                    .map_err(|_| "it can't be decrypted with this key".to_owned())
            }
            (Some(_), false) => Err("it isn't encrypted".to_owned()),
            (None, true) => Err("it's encrypted, and no encryption key is set".to_owned()),
            (None, false) => Ok(body.to_vec()),
        }
    }
}
