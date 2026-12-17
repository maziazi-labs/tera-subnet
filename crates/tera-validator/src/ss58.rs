//! The public key of a hotkey (Dokumentasi.md section 7.5).
//!
//! The lottery of section 7.5 orders a cluster by `blake2b(RESULT_SEED || hotkey_public_key)`,
//! so the validator needs the 32 bytes of the public key of every hotkey. The hotkeys of the
//! metagraph are SS58 addresses of the Bittensor network, so the bytes are decoded from the
//! address. A hotkey that is not an SS58 address — the strings of the unit tests, for example —
//! has no public key, and the validator hashes its text instead, so that every validator of the
//! subnet draws the same ticket for it.

use blake2::Blake2b;
use blake2::digest::Digest;
use blake2::digest::consts::{U16, U32, U64};

/// The prefix of the addresses of the Bittensor network.
pub const SS58_PREFIX: u8 = 42;

/// The alphabet of the base58 encoding.
const BASE58: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";

/// The prefix of the checksum of an SS58 address.
const SS58_PRE: &[u8] = b"SS58PRE";

/// The 32 bytes of the public key of a hotkey.
///
/// The bytes are the public key of an SS58 address of the Bittensor network. A hotkey that is
/// not such an address has no public key, and the hash of its text is used instead.
#[must_use]
pub fn public_key_of(hotkey: &str) -> [u8; 32] {
    decode(hotkey).unwrap_or_else(|| blake2b256(hotkey.as_bytes()))
}

/// The 32 bytes that identify a hotkey, whatever the spelling of the hotkey is.
///
/// An SS58 address of any network carries the same 32 bytes of the public key, so the
/// exclusion of the subnet owner holds for every spelling of its hotkey. A hotkey that
/// is not an SS58 address has no public key; its text in lowercase is hashed instead.
#[must_use]
pub fn canonical_hotkey(hotkey: &str) -> [u8; 32] {
    decode_any_prefix(hotkey).unwrap_or_else(|| blake2b256(hotkey.to_lowercase().as_bytes()))
}

/// The 32 bytes of the public key of an SS58 address.
///
/// The address is read as the prefix byte of the network, the 32 bytes of the public key, and
/// the two bytes of the checksum. An address of another network, an address of another length,
/// and an address whose checksum does not match have no public key.
#[must_use]
pub fn decode(hotkey: &str) -> Option<[u8; 32]> {
    let bytes = base58_decode(hotkey)?;
    if bytes.len() != 35 || bytes[0] != SS58_PREFIX {
        return None;
    }
    if checksum(&bytes[..33]) != bytes[33..35] {
        return None;
    }
    let mut key = [0u8; 32];
    key.copy_from_slice(&bytes[1..33]);
    Some(key)
}

/// The 32 bytes of the public key of an SS58 address of any network.
fn decode_any_prefix(hotkey: &str) -> Option<[u8; 32]> {
    let bytes = base58_decode(hotkey)?;
    if bytes.len() != 35 {
        return None;
    }
    if checksum(&bytes[..33]) != bytes[33..35] {
        return None;
    }
    let mut key = [0u8; 32];
    key.copy_from_slice(&bytes[1..33]);
    Some(key)
}

/// The two bytes of the checksum of an address.
fn checksum(prefix_and_key: &[u8]) -> [u8; 2] {
    let mut hasher = Blake2b::<U64>::new();
    hasher.update(SS58_PRE);
    hasher.update(prefix_and_key);
    let digest = hasher.finalize();
    [digest[0], digest[1]]
}

/// The BLAKE2b-256 hash of the bytes.
fn blake2b256(bytes: &[u8]) -> [u8; 32] {
    let mut hasher = Blake2b::<U32>::new();
    hasher.update(bytes);
    hasher.finalize().into()
}

/// The BLAKE2b-128 hash of the bytes; the seeds of the chain are 16 bytes long.
#[must_use]
pub fn blake2b128(bytes: &[u8]) -> [u8; 16] {
    let mut hasher = Blake2b::<U16>::new();
    hasher.update(bytes);
    hasher.finalize().into()
}

/// The bytes of a base58 text.
///
/// The text is a number in base 58, and every leading `1` is a leading zero byte.
fn base58_decode(text: &str) -> Option<Vec<u8>> {
    let mut bytes: Vec<u8> = Vec::with_capacity(text.len());
    for character in text.chars() {
        let digit = u8::try_from(character).ok()?;
        let value = u32::try_from(BASE58.iter().position(|letter| *letter == digit)?).ok()?;
        let mut carry = value;
        for byte in bytes.iter_mut().rev() {
            carry += u32::from(*byte) * 58;
            *byte = (carry & 0xff) as u8;
            carry >>= 8;
        }
        while carry > 0 {
            bytes.insert(0, (carry & 0xff) as u8);
            carry >>= 8;
        }
    }
    let zeros = text
        .chars()
        .take_while(|character| *character == '1')
        .count();
    let mut out = vec![0_u8; zeros];
    out.extend(bytes);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::{base58_decode, blake2b128, canonical_hotkey, decode, public_key_of};

    #[test]
    fn the_bytes_of_a_base58_text_are_read() {
        assert_eq!(base58_decode("1").unwrap(), vec![0]);
        assert_eq!(base58_decode("z").unwrap(), vec![57]);
        assert_eq!(base58_decode("21").unwrap(), vec![58]);
        assert_eq!(base58_decode("abc").unwrap(), vec![1, 185, 123]);
    }

    #[test]
    fn a_text_that_is_not_base58_has_no_bytes() {
        assert!(base58_decode("0OIl").is_none());
    }

    #[test]
    fn the_public_key_of_an_address_is_its_bytes() {
        // The address of the public key of all ones, with the prefix 42 and a valid checksum.
        let address = address_of([7_u8; 32]);
        assert_eq!(decode(&address), Some([7_u8; 32]));
        assert_eq!(public_key_of(&address), [7_u8; 32]);
    }

    #[test]
    fn an_address_with_a_broken_checksum_has_no_public_key() {
        let address = address_of([7_u8; 32]);
        let mut broken: Vec<char> = address.chars().collect();
        let last = broken.len() - 1;
        broken[last] = if broken[last] == 'A' { 'B' } else { 'A' };
        let broken: String = broken.into_iter().collect();
        assert_eq!(decode(&broken), None);
    }

    #[test]
    fn a_text_that_is_not_an_address_hashes_its_text() {
        let key = public_key_of("hotkey-of-the-test");
        assert_ne!(key, [0_u8; 32]);
        assert_eq!(key, public_key_of("hotkey-of-the-test"));
        assert_ne!(key, public_key_of("hotkey-of-the-other-test"));
    }

    #[test]
    fn the_hash_of_the_chain_is_sixteen_bytes() {
        let hash = blake2b128(b"the hash of a block");
        assert_eq!(hash.len(), 16);
        assert_ne!(hash, blake2b128(b"the hash of another block"));
    }

    #[test]
    fn the_canonical_form_of_a_hotkey_is_its_key_in_every_network() {
        let key = [9_u8; 32];
        let bittensor = address_of_with_prefix(super::SS58_PREFIX, key);
        let polkadot = address_of_with_prefix(0, key);
        assert_ne!(bittensor, polkadot, "the two spellings differ");
        assert_eq!(canonical_hotkey(&bittensor), key);
        assert_eq!(canonical_hotkey(&polkadot), key);
    }

    #[test]
    fn the_canonical_form_of_a_text_ignores_its_case() {
        assert_eq!(
            canonical_hotkey("Hotkey-Of-The-Test"),
            canonical_hotkey("hotkey-of-the-test")
        );
        assert_ne!(
            canonical_hotkey("hotkey-of-the-test"),
            canonical_hotkey("hotkey-of-the-other-test")
        );
    }

    /// The SS58 address of a public key.
    fn address_of(key: [u8; 32]) -> String {
        address_of_with_prefix(super::SS58_PREFIX, key)
    }

    /// The SS58 address of a public key, in the spelling of a network.
    fn address_of_with_prefix(prefix: u8, key: [u8; 32]) -> String {
        let mut payload = vec![prefix];
        payload.extend_from_slice(&key);
        let checksum = super::checksum(&payload);
        payload.extend_from_slice(&checksum);
        base58_encode(&payload)
    }

    /// The base58 text of the bytes.
    fn base58_encode(bytes: &[u8]) -> String {
        let mut digits: Vec<u8> = Vec::new();
        for byte in bytes {
            let mut carry = u32::from(*byte);
            for digit in &mut digits {
                carry += u32::from(*digit) << 8;
                *digit = (carry % 58) as u8;
                carry /= 58;
            }
            while carry > 0 {
                digits.push((carry % 58) as u8);
                carry /= 58;
            }
        }
        let mut text = String::new();
        for byte in bytes.iter().take_while(|byte| **byte == 0) {
            let _ = byte;
            text.push('1');
        }
        for digit in digits.iter().rev() {
            text.push(char::from(super::BASE58[usize::from(*digit)]));
        }
        text
    }
}
