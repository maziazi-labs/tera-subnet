//! The deterministic generator of the parameter sets (Dokumentasi.md section 8.3, decision D39).
//!
//! The generator is consensus critical: every validator must draw the same values from the same
//! seed. It is therefore plain arithmetic, without a random number crate:
//!
//! * `seed32raw` is the 32-byte seed of the sampler. A 16-byte chain seed becomes one through
//!   `expand_chain_seed`.
//! * `seed32` is `BLAKE2b-256(tag || seed32raw || task_id || set_index)`.
//! * The state of the generator is the first eight bytes of `seed32`, read as a big-endian number.
//! * `below(n)` is the rejection sampling of the reference: a draw of at least
//!   `2^64 - (2^64 mod n)` is thrown away.
//!
//! The frozen vectors of `tests/golden/prng_vectors.json` hold every row of this module.

use blake2::Blake2b;
use blake2::digest::Digest;
use blake2::digest::consts::U32;

/// The tag of the public seed (section 8.3).
pub const PUBLIC_TAG: &str = "pgfin/public/v1";

/// The tag of the hidden seed (section 8.3).
pub const HIDDEN_TAG: &str = "pgfin/hidden/v1";

/// The tag of the expansion of a chain seed (section 8.3).
pub const SEED_TAG: &str = "pgfin/seed/v1";

/// The largest bound `below` accepts; the reference draws bounds of at most `2^32`.
pub const MAX_BOUND: u64 = 1 << 32;

/// Which seed a set of parameters is drawn from (section 8.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SeedTag {
    /// The public seed; the miners see its sets.
    Public,
    /// The hidden seed; the miners never see its sets.
    Hidden,
}

impl SeedTag {
    /// The tag of the seed, as the bytes of the hash.
    #[must_use]
    pub fn as_bytes(self) -> &'static [u8] {
        match self {
            Self::Public => PUBLIC_TAG.as_bytes(),
            Self::Hidden => HIDDEN_TAG.as_bytes(),
        }
    }

    /// The tag of a seed, read from its bytes.
    #[must_use]
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        match bytes {
            tag if tag == PUBLIC_TAG.as_bytes() => Some(Self::Public),
            tag if tag == HIDDEN_TAG.as_bytes() => Some(Self::Hidden),
            _ => None,
        }
    }
}

/// The BLAKE2b-256 hash of the parts, in order.
#[must_use]
pub fn blake2b256(parts: &[&[u8]]) -> [u8; 32] {
    let mut hasher = Blake2b::<U32>::new();
    for part in parts {
        hasher.update(part);
    }
    hasher.finalize().into()
}

/// The `seed32raw` of a chain seed: `BLAKE2b-256("pgfin/seed/v1" || seed16)` (section 8.3).
#[must_use]
pub fn expand_chain_seed(chain_seed: &[u8; 16]) -> [u8; 32] {
    blake2b256(&[SEED_TAG.as_bytes(), chain_seed])
}

/// The seed of one set of parameters: `BLAKE2b-256(tag || seed32raw || task_id || set_index)`
/// (section 8.3).
#[must_use]
pub fn seed32(tag: SeedTag, seed32raw: &[u8; 32], task_id: &str, set_index: u32) -> [u8; 32] {
    blake2b256(&[
        tag.as_bytes(),
        seed32raw,
        task_id.as_bytes(),
        &set_index.to_be_bytes(),
    ])
}

/// The generator of section 8.3: the `SplitMix64` of the reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitMix64 {
    /// The state of the generator.
    state: u64,
}

impl SplitMix64 {
    /// The generator with the given state.
    #[must_use]
    pub fn new(state: u64) -> Self {
        Self { state }
    }

    /// The generator of a seed: the state is the first eight bytes of the seed, big-endian.
    #[must_use]
    pub fn from_seed32(seed: &[u8; 32]) -> Self {
        let mut bytes = [0_u8; 8];
        bytes.copy_from_slice(&seed[..8]);
        Self::new(u64::from_be_bytes(bytes))
    }

    /// The state of the generator.
    #[must_use]
    pub fn state(self) -> u64 {
        self.state
    }

    /// The next raw draw of the generator.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut value = self.state;
        value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        value ^ (value >> 31)
    }
}

/// A source of raw draws; the sampler draws from it and the tests script it.
pub trait Draws {
    /// The next raw draw.
    fn next_u64(&mut self) -> u64;
}

impl Draws for SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        SplitMix64::next_u64(self)
    }
}

/// The remainder of `2^64` under the bound; `0` when the bound divides `2^64`.
fn two_pow_64_rem(bound: u64) -> u64 {
    (u64::MAX % bound + 1) % bound
}

/// A draw below the bound, with the rejection sampling of section 8.3.
///
/// A draw of at least `2^64 - (2^64 mod bound)` is thrown away, so the result is uniform. Every
/// call consumes at least one draw.
///
/// # Panics
///
/// Panics when the bound is zero or larger than `2^32`; the reference accepts no other bound.
pub fn below(draws: &mut impl Draws, bound: u64) -> u64 {
    assert!(
        (1..=MAX_BOUND).contains(&bound),
        "the bound must be between 1 and 2^32"
    );
    let remainder = two_pow_64_rem(bound);
    loop {
        let draw = draws.next_u64();
        if remainder == 0 || draw <= u64::MAX - remainder {
            return draw % bound;
        }
    }
}
