//! Verify the exact decoded payload bytes before parsing the release manifest.
//! The sole trust anchor is the ECDSA public key compiled into this executable.
use sha2::{Digest, Sha256};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Security::Cryptography::{
    BCryptCloseAlgorithmProvider, BCryptDestroyKey, BCryptImportKeyPair,
    BCryptOpenAlgorithmProvider, BCryptVerifySignature, BCRYPT_ECCPUBLIC_BLOB,
    BCRYPT_ECDSA_P256_ALGORITHM, BCRYPT_ECDSA_PUBLIC_P256_MAGIC,
};

const PUBLIC_KEY: &[u8; 72] = include_bytes!("../update-public-key.bin");

pub(super) fn verify(payload: &[u8], signature: &[u8]) -> bool {
    verify_with_key(PUBLIC_KEY, payload, signature)
}

fn verify_with_key(blob: &[u8], payload: &[u8], signature: &[u8]) -> bool {
    // BCRYPT_ECCPUBLIC_BLOB = magic, coordinate length, X, Y.
    // IEEE P1363 signatures are the two fixed-width big-endian integers r || s.
    if blob.len() != 72
        || blob[..4] != BCRYPT_ECDSA_PUBLIC_P256_MAGIC.to_le_bytes()
        || blob[4..8] != 32u32.to_le_bytes()
        || signature.len() != 64
    {
        return false;
    }
    let digest = Sha256::digest(payload);
    let mut provider = null_mut();
    let mut key = null_mut();
    // SAFETY: All inputs remain alive for these synchronous calls. Sizes are
    // fixed above. Each successful open/import is paired with its cleanup.
    unsafe {
        if BCryptOpenAlgorithmProvider(&mut provider, BCRYPT_ECDSA_P256_ALGORITHM, null(), 0) != 0 {
            return false;
        }
        let imported = BCryptImportKeyPair(
            provider,
            null_mut(),
            BCRYPT_ECCPUBLIC_BLOB,
            &mut key,
            blob.as_ptr(),
            blob.len() as u32,
            0,
        );
        let valid = if imported == 0 {
            let status = BCryptVerifySignature(
                key,
                null(),
                digest.as_ptr(),
                digest.len() as u32,
                signature.as_ptr(),
                signature.len() as u32,
                0,
            );
            BCryptDestroyKey(key);
            status == 0
        } else {
            false
        };
        BCryptCloseAlgorithmProvider(provider, 0);
        valid
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};

    // RFC 6979 A.2.5, P-256/SHA-256, message "sample". Public data only.
    fn vector() -> (Vec<u8>, Vec<u8>) {
        let key = STANDARD
            .decode("RUNTMSAAAABg/tS6JVqdMclh63TGNW1owEm4kjth+mzmaWIuYPKftnkD/hAIuLyZpBrp6VYovGTy8bIMLX6fUXejwpTURiKZ")
            .unwrap();
        let signature = STANDARD
            .decode("79SLKqy2qP0RQN2c1F6B1p0sh3tWqvmRw00OqE6vNxb3yxyULWV8QdQ2x6G24p9l8+kA27mv9AZNxKsvhDrNqA==")
            .unwrap();
        (key, signature)
    }

    #[test]
    fn verifies_only_the_exact_bytes_and_the_pinned_key() {
        let (key, signature) = vector();
        assert!(verify_with_key(&key, b"sample", &signature));
        assert!(!verify_with_key(&key, b"sample\n", &signature));
        assert!(!verify_with_key(&key, b"c2FtcGxl", &signature));
        assert!(!verify(b"sample", &signature));
    }

    #[test]
    fn rejects_tampered_or_malformed_signatures_and_keys() {
        let (key, mut signature) = vector();
        for n in [0, 4, 8, 71] {
            assert!(!verify_with_key(&key[..n], b"sample", &signature));
        }
        for index in [0, 4, 8, 71] {
            let mut other = key.clone();
            other[index] ^= 1;
            assert!(!verify_with_key(&other, b"sample", &signature));
        }
        for index in [0, 32, 63] {
            let mut other = signature.clone();
            other[index] ^= 1;
            assert!(!verify_with_key(&key, b"sample", &other));
        }
        assert!(!verify_with_key(&key, b"sample", &signature[..63]));
        signature.push(0);
        assert!(!verify_with_key(&key, b"sample", &signature));
    }
}
