//! Cache keys of types: the key builder, its hash, and each key form.

use crate::prelude::*;

// Go: checker/checker.go:17786 CacheHashKey
// PORT: Go `CacheHashKey` is an `xxh3.Uint128` (`{Hi, Lo uint64}`). It is
// 4-byte aligned so cache entries with a 4-byte value take 20 bytes, not 24.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[repr(C, packed(4))]
pub struct CacheHashKey {
    pub hi: u64,
    pub lo: u64,
}

// PORT: the key is already an xxh3 hash, so map hashing feeds only its low
// half to the hasher. Equality still compares both halves. No code depends on
// the iteration order of maps with these keys.
impl std::hash::Hash for CacheHashKey {
    #[inline]
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        state.write_u64(self.lo);
    }
}

impl CacheHashKey {
    // Go: checker/checker.go:17788 CacheHashKey.IsZero
    pub fn is_zero(&self) -> bool {
        self.hi == 0 && self.lo == 0
    }
}

/// xxh3 default secret (`zeebo/xxh3` `key`, the XXH3 kSecret).
const XXH3_SECRET: [u8; 192] = [
    0xb8, 0xfe, 0x6c, 0x39, 0x23, 0xa4, 0x4b, 0xbe, 0x7c, 0x01, 0x81, 0x2c, 0xf7, 0x21, 0xad, 0x1c,
    0xde, 0xd4, 0x6d, 0xe9, 0x83, 0x90, 0x97, 0xdb, 0x72, 0x40, 0xa4, 0xa4, 0xb7, 0xb3, 0x67, 0x1f,
    0xcb, 0x79, 0xe6, 0x4e, 0xcc, 0xc0, 0xe5, 0x78, 0x82, 0x5a, 0xd0, 0x7d, 0xcc, 0xff, 0x72, 0x21,
    0xb8, 0x08, 0x46, 0x74, 0xf7, 0x43, 0x24, 0x8e, 0xe0, 0x35, 0x90, 0xe6, 0x81, 0x3a, 0x26, 0x4c,
    0x3c, 0x28, 0x52, 0xbb, 0x91, 0xc3, 0x00, 0xcb, 0x88, 0xd0, 0x65, 0x8b, 0x1b, 0x53, 0x2e, 0xa3,
    0x71, 0x64, 0x48, 0x97, 0xa2, 0x0d, 0xf9, 0x4e, 0x38, 0x19, 0xef, 0x46, 0xa9, 0xde, 0xac, 0xd8,
    0xa8, 0xfa, 0x76, 0x3f, 0xe3, 0x9c, 0x34, 0x3f, 0xf9, 0xdc, 0xbb, 0xc7, 0xc7, 0x0b, 0x4f, 0x1d,
    0x8a, 0x51, 0xe0, 0x4b, 0xcd, 0xb4, 0x59, 0x31, 0xc8, 0x9f, 0x7e, 0xc9, 0xd9, 0x78, 0x73, 0x64,
    0xea, 0xc5, 0xac, 0x83, 0x34, 0xd3, 0xeb, 0xc3, 0xc5, 0x81, 0xa0, 0xff, 0xfa, 0x13, 0x63, 0xeb,
    0x17, 0x0d, 0xdd, 0x51, 0xb7, 0xf0, 0xda, 0x49, 0xd3, 0x16, 0x55, 0x26, 0x29, 0xd4, 0x68, 0x9e,
    0x2b, 0x16, 0xbe, 0x58, 0x7d, 0x47, 0xa1, 0xfc, 0x8f, 0xf8, 0xb8, 0xd1, 0x7a, 0xd0, 0x31, 0xce,
    0x45, 0xcb, 0x3a, 0x8f, 0x95, 0x16, 0x04, 0x28, 0xaf, 0xd7, 0xfb, 0xca, 0xbb, 0x4b, 0x40, 0x7e,
];

const XXH_PRIME32_1: u64 = 2654435761;
const XXH_PRIME32_2: u64 = 2246822519;
const XXH_PRIME32_3: u64 = 3266489917;
const XXH_PRIME64_1: u64 = 11400714785074694791;
const XXH_PRIME64_2: u64 = 14029467366897019727;
const XXH_PRIME64_3: u64 = 1609587929392839161;
const XXH_PRIME64_4: u64 = 9650029242287828579;
const XXH_PRIME64_5: u64 = 2870177450012600261;
const XXH_STRIPE: usize = 64;
const XXH_BLOCK: usize = 1024;

#[inline(always)]
fn xxh_read32(b: &[u8], o: usize) -> u64 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) as u64
}

#[inline(always)]
fn xxh_read64(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

#[inline(always)]
fn xxh_key64(o: usize) -> u64 {
    xxh_read64(&XXH3_SECRET, o)
}

#[inline(always)]
fn xxh_mul_fold64(x: u64, y: u64) -> u64 {
    let p = (x as u128).wrapping_mul(y as u128);
    (p >> 64) as u64 ^ p as u64
}

#[inline(always)]
fn xxh3_avalanche(mut x: u64) -> u64 {
    x ^= x >> 37;
    x = x.wrapping_mul(0x165667919e3779f9);
    x ^ (x >> 32)
}

#[inline(always)]
fn xxh64_avalanche_small(mut x: u64) -> u64 {
    x = x.wrapping_mul(XXH_PRIME64_2);
    x ^= x >> 29;
    x = x.wrapping_mul(XXH_PRIME64_3);
    x ^ (x >> 32)
}

/// One 32-byte round of the 17..240 byte paths: `lo`/`hi` mix `a` and `b`
/// (two 16-byte halves) with the secret at `ka` and `kb`.
#[inline(always)]
fn xxh3_mix32(acc: &mut (u64, u64), p: &[u8], a: usize, b: usize, ka: usize, kb: usize) {
    let (a0, a1) = (xxh_read64(p, a), xxh_read64(p, a + 8));
    let (b0, b1) = (xxh_read64(p, b), xxh_read64(p, b + 8));
    acc.0 = acc
        .0
        .wrapping_add(xxh_mul_fold64(a0 ^ xxh_key64(ka), a1 ^ xxh_key64(ka + 8)));
    acc.0 ^= b0.wrapping_add(b1);
    acc.1 = acc
        .1
        .wrapping_add(xxh_mul_fold64(b0 ^ xxh_key64(kb), b1 ^ xxh_key64(kb + 8)));
    acc.1 ^= a0.wrapping_add(a1);
}

/// XXH3 accumulate over one 64-byte stripe at `p[o..]` with the secret at `k`.
#[inline(always)]
fn xxh3_accumulate_stripe(accs: &mut [u64; 8], p: &[u8], o: usize, k: usize) {
    // One bounds check for the stripe instead of one per word.
    let stripe: &[u8; XXH_STRIPE] = p[o..o + XXH_STRIPE].try_into().unwrap();
    let key: &[u8; XXH_STRIPE] = XXH3_SECRET[k..k + XXH_STRIPE].try_into().unwrap();
    for i in 0..8 {
        let dv = u64::from_le_bytes(stripe[8 * i..8 * i + 8].try_into().unwrap());
        let dk = dv ^ u64::from_le_bytes(key[8 * i..8 * i + 8].try_into().unwrap());
        accs[i ^ 1] = accs[i ^ 1].wrapping_add(dv);
        accs[i] = accs[i].wrapping_add((dk & 0xffff_ffff).wrapping_mul(dk >> 32));
    }
}

#[inline(always)]
fn xxh3_scramble(accs: &mut [u64; 8]) {
    for (i, acc) in accs.iter_mut().enumerate() {
        *acc ^= *acc >> 47;
        *acc ^= xxh_key64(128 + 8 * i);
        *acc = acc.wrapping_mul(XXH_PRIME32_1);
    }
}

/// The 4..=8 byte path of `xxh3_hash128`, from the first and last 4 bytes
/// (little endian, as `u64`) and the length `l`. Returns `(hi, lo)`.
#[inline(always)]
fn xxh3_hash128_4to8(first: u64, last: u64, l: u64) -> (u64, u64) {
    let bitflip = xxh_key64(16) ^ xxh_key64(24);
    let input_64 = first + (last << 32);
    let keyed = input_64 ^ bitflip;
    let r = (keyed as u128).wrapping_mul(XXH_PRIME64_1.wrapping_add(l << 2) as u128);
    let mut r_hi = (r >> 64) as u64;
    let mut r_lo = r as u64;
    r_hi = r_hi.wrapping_add(r_lo << 1);
    r_lo ^= r_hi >> 3;
    r_lo ^= r_lo >> 35;
    r_lo = r_lo.wrapping_mul(0x9fb21c651e98df25);
    r_lo ^= r_lo >> 28;
    (xxh3_avalanche(r_hi), r_lo)
}

/// The 9..=16 byte path of `xxh3_hash128`, from the first and last 8 bytes
/// (little endian) and the length `l`. Returns `(hi, lo)`.
#[inline(always)]
fn xxh3_hash128_9to16(input_lo: u64, input_hi: u64, l: u64) -> (u64, u64) {
    let bitflipl = xxh_key64(32) ^ xxh_key64(40);
    let bitfliph = xxh_key64(48) ^ xxh_key64(56);
    let mut input_hi = input_hi;
    let m = ((input_lo ^ input_hi ^ bitflipl) as u128).wrapping_mul(XXH_PRIME64_1 as u128);
    let mut m_h = (m >> 64) as u64;
    let mut m_l = m as u64;
    m_l = m_l.wrapping_add((l - 1) << 54);
    input_hi ^= bitfliph;
    m_h = m_h.wrapping_add(
        input_hi.wrapping_add((input_hi & 0xffff_ffff).wrapping_mul(XXH_PRIME32_2 - 1)),
    );
    m_l ^= m_h.swap_bytes();
    let r = (m_l as u128).wrapping_mul(XXH_PRIME64_2 as u128);
    let r_hi = ((r >> 64) as u64).wrapping_add(m_h.wrapping_mul(XXH_PRIME64_2));
    (xxh3_avalanche(r_hi), xxh3_avalanche(r as u64))
}

/// `xxh3_hash128` of a short key built in a stack array, with no
/// `KeyBuilder`. `N` is 9..=16, so the length dispatch is gone and the two
/// 8-byte reads fold into register moves.
#[inline(always)]
fn short_key_hash<const N: usize>(p: &[u8; N]) -> CacheHashKey {
    const { assert!(N > 8 && N <= 16) };
    let (hi, lo) = xxh3_hash128_9to16(xxh_read64(p, 0), xxh_read64(p, N - 8), N as u64);
    CacheHashKey { hi, lo }
}

/// Go `keyBuilder{}; writeType(t); writeAlias(nil); hash()`, computed in
/// registers. The key bytes are `t` (4 bytes LE) and then `0`, so the last
/// 4 bytes are `t >> 8`. Same value as the `KeyBuilder` path.
#[inline]
pub fn type_key_no_alias(t: TypeId) -> CacheHashKey {
    let (hi, lo) = xxh3_hash128_4to8(t.0 as u64, (t.0 >> 8) as u64, 5);
    CacheHashKey { hi, lo }
}

/// Go `zeebo/xxh3.Hash128` (seed 0). Returns `(hi, lo)`.
fn xxh3_hash128(p: &[u8]) -> (u64, u64) {
    let l = p.len();
    let lu = l as u64;
    if l <= 16 {
        let (lo, hi);
        if l > 8 {
            return xxh3_hash128_9to16(xxh_read64(p, 0), xxh_read64(p, l - 8), lu);
        } else if l > 3 {
            return xxh3_hash128_4to8(xxh_read32(p, 0), xxh_read32(p, l - 4), lu);
        } else if l == 3 {
            let c12 = p[0] as u64 | (p[1] as u64) << 8;
            lo = (c12 << 16) + p[2] as u64 + (3 << 8);
        } else if l == 2 {
            let c12 = p[0] as u64 | (p[1] as u64) << 8;
            lo = (c12 * ((1 << 24) + 1) >> 8) + (2 << 8);
        } else if l == 1 {
            lo = (p[0] as u64) * ((1 << 24) + (1 << 16) + 1) + (1 << 8);
        } else {
            return (0x99aa06d3014798d8, 0x6001c324468d497f);
        }
        hi = (lo as u32).swap_bytes().rotate_left(13) as u64;
        let lo = lo ^ (xxh_read32(&XXH3_SECRET, 0) ^ xxh_read32(&XXH3_SECRET, 4));
        let hi = hi ^ (xxh_read32(&XXH3_SECRET, 8) ^ xxh_read32(&XXH3_SECRET, 12));
        return (xxh64_avalanche_small(hi), xxh64_avalanche_small(lo));
    }
    if l <= 240 {
        // acc.0 = hi, acc.1 = lo
        let mut acc = (0u64, lu.wrapping_mul(XXH_PRIME64_1));
        if l <= 128 {
            if l > 32 {
                if l > 64 {
                    if l > 96 {
                        xxh3_mix32(&mut acc, p, l - 64, 48, 112, 96);
                    }
                    xxh3_mix32(&mut acc, p, l - 48, 32, 80, 64);
                }
                xxh3_mix32(&mut acc, p, l - 32, 16, 48, 32);
            }
            xxh3_mix32(&mut acc, p, l - 16, 0, 16, 0);
        } else {
            for i in 0..4 {
                xxh3_mix32(&mut acc, p, 32 * i + 16, 32 * i, 32 * i + 16, 32 * i);
            }
            acc.0 = xxh3_avalanche(acc.0);
            acc.1 = xxh3_avalanche(acc.1);
            let top = l & !31;
            let mut i = 128;
            while i < top {
                xxh3_mix32(&mut acc, p, i + 16, i, i - 109, i - 125);
                i += 32;
            }
            // last 32 bytes: hi mixes the first half, lo the second.
            xxh3_mix32(&mut acc, p, l - 32, l - 16, 119, 103);
        }
        let (hi, lo) = acc;
        let new_hi = lo
            .wrapping_mul(XXH_PRIME64_1)
            .wrapping_add(hi.wrapping_mul(XXH_PRIME64_4))
            .wrapping_add(lu.wrapping_mul(XXH_PRIME64_2));
        let new_lo = hi.wrapping_add(lo);
        return (
            xxh3_avalanche(new_hi).wrapping_neg(),
            xxh3_avalanche(new_lo),
        );
    }
    // Long input: stripes of 64 bytes, blocks of 1024 bytes.
    let mut accs: [u64; 8] = [
        XXH_PRIME32_3,
        XXH_PRIME64_1,
        XXH_PRIME64_2,
        XXH_PRIME64_3,
        XXH_PRIME64_4,
        XXH_PRIME32_2,
        XXH_PRIME64_5,
        XXH_PRIME32_1,
    ];
    let mut o = 0;
    let mut rest = l;
    while rest > XXH_BLOCK {
        for s in 0..XXH_BLOCK / XXH_STRIPE {
            xxh3_accumulate_stripe(&mut accs, p, o + s * XXH_STRIPE, 8 * s);
        }
        xxh3_scramble(&mut accs);
        o += XXH_BLOCK;
        rest -= XXH_BLOCK;
    }
    let stripes = (rest - 1) / XXH_STRIPE;
    for s in 0..stripes {
        xxh3_accumulate_stripe(&mut accs, p, o + s * XXH_STRIPE, 8 * s);
    }
    xxh3_accumulate_stripe(&mut accs, p, l - XXH_STRIPE, 121);
    let mut lo = lu.wrapping_mul(XXH_PRIME64_1);
    let mut hi = !lu.wrapping_mul(XXH_PRIME64_2);
    for i in 0..4 {
        let (a, b) = (accs[2 * i], accs[2 * i + 1]);
        lo = lo.wrapping_add(xxh_mul_fold64(
            a ^ xxh_key64(11 + 16 * i),
            b ^ xxh_key64(19 + 16 * i),
        ));
        hi = hi.wrapping_add(xxh_mul_fold64(
            a ^ xxh_key64(117 + 16 * i),
            b ^ xxh_key64(125 + 16 * i),
        ));
    }
    (xxh3_avalanche(hi), xxh3_avalanche(lo))
}

// Go: checker/checker.go:17792 keyBuilder
// PORT: Go hashes with `xxh3.Hash128`. The crate has no xxh3 dependency and
// the contract forbids new ones, so `xxh3_hash128` in this file is a hand
// port of `zeebo/xxh3` `Hash128` (seed 0). A Go nil `overflowBuffer` is an
// empty one.
#[derive(Clone)]
pub struct KeyBuilder {
    pub inline_length: usize,
    pub overflow_buffer: Vec<u8>,
    pub inline_buffer: [u8; KEY_BUILDER_INLINE_BUFFER_LEN],
}

/// Go `len(keyBuilder.inlineBuffer)`.
const KEY_BUILDER_INLINE_BUFFER_LEN: usize = 192;

impl Default for KeyBuilder {
    #[inline]
    fn default() -> Self {
        KeyBuilder {
            inline_length: 0,
            overflow_buffer: Vec::new(),
            inline_buffer: [0; KEY_BUILDER_INLINE_BUFFER_LEN],
        }
    }
}

impl std::fmt::Debug for KeyBuilder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeyBuilder")
            .field("overflow_buffer", &self.overflow_buffer)
            .field("inline_buffer", &&self.inline_buffer[..self.inline_length])
            .finish()
    }
}

impl KeyBuilder {
    // Go: checker/checker.go:17798 keyBuilder.hash
    pub fn hash(&self) -> CacheHashKey {
        let (hi, lo) = if self.overflow_buffer.is_empty() {
            xxh3_hash128(&self.inline_buffer[..self.inline_length])
        } else {
            let mut bytes = self.overflow_buffer.clone();
            bytes.extend_from_slice(&self.inline_buffer[..self.inline_length]);
            xxh3_hash128(&bytes)
        };
        CacheHashKey { hi, lo }
    }

    // Go: checker/checker.go:17807 keyBuilder.spill
    // spill moves the buffered bytes onto the end of overflowBuffer, so the key's byte
    // stream stays overflowBuffer followed by inlineBuffer.
    #[cold]
    #[inline(never)]
    fn spill(&mut self) {
        self.overflow_buffer
            .extend_from_slice(&self.inline_buffer[..self.inline_length]);
        self.inline_length = 0;
    }

    // Go: checker/checker.go:17818 keyBuilder.writeByte
    #[inline]
    pub fn write_byte(&mut self, c: u8) {
        if self.inline_length == self.inline_buffer.len() {
            self.spill();
        }
        self.inline_buffer[self.inline_length] = c;
        self.inline_length += 1;
    }

    // Go: checker/checker.go:17826 keyBuilder.writeString
    pub fn write_string(&mut self, s: &str) {
        if self.inline_length + s.len() > self.inline_buffer.len() {
            self.spill();
            if s.len() > self.inline_buffer.len() {
                self.overflow_buffer.extend_from_slice(s.as_bytes());
                return;
            }
        }
        self.inline_buffer[self.inline_length..self.inline_length + s.len()]
            .copy_from_slice(s.as_bytes());
        self.inline_length += s.len();
    }

    // Go: checker/checker.go:17837 keyBuilder.writeUint32
    #[inline]
    pub fn write_uint32(&mut self, v: u32) {
        if self.inline_length + 4 > self.inline_buffer.len() {
            self.spill();
        }
        self.inline_buffer[self.inline_length..self.inline_length + 4]
            .copy_from_slice(&v.to_le_bytes());
        self.inline_length += 4;
    }

    // Go: checker/checker.go:17845 keyBuilder.writeUint64
    #[inline]
    pub fn write_uint64(&mut self, v: u64) {
        if self.inline_length + 8 > self.inline_buffer.len() {
            self.spill();
        }
        self.inline_buffer[self.inline_length..self.inline_length + 8]
            .copy_from_slice(&v.to_le_bytes());
        self.inline_length += 8;
    }

    // Go: checker/checker.go:17853 keyBuilder.writeInt
    pub fn write_int(&mut self, value: i32) {
        self.write_uint64(value as i64 as u64);
    }

    // Go: checker/checker.go:17857 keyBuilder.writeSymbol
    // PORT: `ast.GetSymbolId` takes the symbol arena per the contract.
    pub fn write_symbol(&mut self, symbols: &SymbolArena, s: SymbolId) {
        self.write_uint64(get_symbol_id(symbols, s));
    }

    // Go: checker/checker.go:17861 keyBuilder.writeType
    // PORT: Go writes `t.id`; the handle value is the type id.
    #[inline]
    pub fn write_type(&mut self, t: TypeId) {
        self.write_uint32(t.0);
    }

    // Go: checker/checker.go:17865 keyBuilder.writeTypes
    // PERF: when the whole list fits in the inline buffer, it is written with
    // one room test. The bytes are the same as `write_int(len)` and then
    // `write_type` for each type.
    #[inline]
    pub fn write_types(&mut self, types: &[TypeId]) {
        let len = self.inline_length;
        let size = 8 + 4 * types.len();
        let room = self
            .inline_buffer
            .get_mut(len..)
            .and_then(|rest| rest.get_mut(..size));
        let Some(dst) = room else {
            self.write_int(types.len() as i32);
            for &t in types {
                self.write_type(t);
            }
            return;
        };
        let (head, tail) = dst.split_at_mut(8);
        head.copy_from_slice(&(types.len() as i32 as i64 as u64).to_le_bytes());
        for (d, &t) in tail.chunks_exact_mut(4).zip(types) {
            d.copy_from_slice(&t.0.to_le_bytes());
        }
        self.inline_length = len + size;
    }

    // Go: checker/checker.go:17873 keyBuilder.writeAlias
    pub fn write_alias(&mut self, symbols: &SymbolArena, alias: Option<&TypeAlias>) {
        if let Some(alias) = alias {
            self.write_byte(1);
            self.write_symbol(symbols, alias.symbol);
            self.write_types(&alias.type_arguments);
        } else {
            self.write_byte(0);
        }
    }

    // Go: checker/checker.go:17883 keyBuilder.writeGenericTypeReferences
    // PORT: Go reaches the checker through `t.checker`; it is passed in.
    pub fn write_generic_type_references(
        &mut self,
        c: &mut Checker,
        source: TypeId,
        target: TypeId,
        ignore_constraints: bool,
    ) -> bool {
        let mut constrained = false;
        let mut type_parameters: Vec<TypeId> = Vec::new();
        self.write_type_reference_for_key(
            c,
            source,
            0,
            ignore_constraints,
            &mut type_parameters,
            &mut constrained,
        );
        self.write_byte(b',');
        self.write_type_reference_for_key(
            c,
            target,
            0,
            ignore_constraints,
            &mut type_parameters,
            &mut constrained,
        );
        constrained
    }

    // PORT: the recursive `writeTypeReference` closure inside Go
    // `keyBuilder.writeGenericTypeReferences`, with its captured variables
    // passed explicitly.
    fn write_type_reference_for_key(
        &mut self,
        c: &mut Checker,
        ref_: TypeId,
        depth: i32,
        ignore_constraints: bool,
        type_parameters: &mut Vec<TypeId>,
        constrained: &mut bool,
    ) {
        let ref_target = c.ty(ref_).target();
        self.write_type(ref_target);
        // PORT: read in place by index; the resolved list does not change.
        let count = c.ty(ref_).as_type_reference().resolved_type_arguments.len();
        for i in 0..count {
            let t = c.ty(ref_).as_type_reference().resolved_type_arguments[i];
            if c.ty(t).flags.intersects(TypeFlags::TYPE_PARAMETER) {
                if ignore_constraints || c.get_constraint_of_type_parameter(t).is_nil() {
                    let index = match type_parameters.iter().position(|&p| p == t) {
                        Some(index) => index,
                        None => {
                            let index = type_parameters.len();
                            type_parameters.push(t);
                            index
                        }
                    };
                    self.write_byte(b'=');
                    self.write_int(index as i32);
                    continue;
                }
                *constrained = true;
            } else if depth < 4 && c.is_type_reference_with_generic_arguments(t) {
                self.write_byte(b'<');
                self.write_type_reference_for_key(
                    c,
                    t,
                    depth + 1,
                    ignore_constraints,
                    type_parameters,
                    constrained,
                );
                self.write_byte(b'>');
                continue;
            }
            self.write_byte(b'-');
            self.write_type(t);
        }
    }

    // Go: checker/checker.go:17918 keyBuilder.writeNodeId
    // PORT: Go `ast.NodeId` is a `uint64` (`get_node_id` returns `u64`).
    pub fn write_node_id(&mut self, id: u64) {
        self.write_uint64(id);
    }

    // Go: checker/checker.go:17922 keyBuilder.writeNode
    pub fn write_node(&mut self, ast: &Ast, node: Node) {
        if node.is_some() {
            self.write_node_id(get_node_id(ast, node));
        }
    }
}

/// Size of the `ShortKey` buffer. A type list and an alias with 4 types each
/// and a flag byte take 58 bytes.
const SHORT_KEY_CAP: usize = 64;

/// Byte length of Go `keyBuilder.writeTypes` for `n` types: the count as 8
/// bytes and then 4 bytes for each type.
#[inline(always)]
const fn type_list_key_len(n: usize) -> usize {
    8 + 4 * n
}

/// Byte length of Go `keyBuilder.writeAlias`: 1 for a nil alias, else the
/// tag byte, the 8-byte symbol id and the type list.
#[inline(always)]
fn alias_key_len(alias: Option<(SymbolId, &[TypeId])>) -> usize {
    match alias {
        Some((_, types)) => 9 + type_list_key_len(types.len()),
        None => 1,
    }
}

/// PERF: a cache key built in a 64-byte stack array, for the hot
/// `getTypeInstantiationKey`, `getConditionalTypeKey` and
/// `getIntersectionKey`. A `KeyBuilder` zero-fills 192 bytes and owns an
/// overflow vector, and its type list copy loop becomes a `memcpy` call.
/// Here the fill is 64 bytes (safe code must initialize the array; this is
/// a few vector stores and no call), and lists of up to 4 types are
/// fixed-size stores. The caller tests the room for the whole key once and
/// uses the `KeyBuilder` path for a longer key, so the bounds checks of the
/// stores never fail. The bytes and their order are the `KeyBuilder` bytes,
/// so the xxh3 hash is the same.
struct ShortKey {
    len: usize,
    buf: [u8; SHORT_KEY_CAP],
}

impl ShortKey {
    #[inline(always)]
    fn new() -> Self {
        ShortKey {
            len: 0,
            buf: [0; SHORT_KEY_CAP],
        }
    }

    /// Fixed-size store of `bytes` after the bytes written so far.
    #[inline(always)]
    fn put<const N: usize>(&mut self, bytes: [u8; N]) {
        let len = self.len;
        self.buf[len..len + N].copy_from_slice(&bytes);
        self.len = len + N;
    }

    /// Same bytes as `KeyBuilder::write_types`. Up to 4 types are fixed-size
    /// stores (two types are one 8-byte store); a longer list uses the slice
    /// copy.
    #[inline(always)]
    fn write_types(&mut self, types: &[TypeId]) {
        // `a` then `b`, 4 little-endian bytes each.
        let pair = |a: TypeId, b: TypeId| (u64::from(a.0) | (u64::from(b.0) << 32)).to_le_bytes();
        self.put((types.len() as i32 as i64 as u64).to_le_bytes());
        match *types {
            [] => {}
            [a] => self.put(a.0.to_le_bytes()),
            [a, b] => self.put(pair(a, b)),
            [a, b, c] => {
                self.put(pair(a, b));
                self.put(c.0.to_le_bytes());
            }
            [a, b, c, d] => {
                self.put(pair(a, b));
                self.put(pair(c, d));
            }
            _ => {
                let len = self.len;
                let end = len + 4 * types.len();
                for (d, &t) in self.buf[len..end].chunks_exact_mut(4).zip(types) {
                    d.copy_from_slice(&t.0.to_le_bytes());
                }
                self.len = end;
            }
        }
    }

    /// Same bytes as `KeyBuilder::write_alias`, with the alias given as its
    /// symbol and type arguments.
    #[inline(always)]
    fn write_alias(&mut self, symbols: &SymbolArena, alias: Option<(SymbolId, &[TypeId])>) {
        if let Some((symbol, types)) = alias {
            self.put([1]);
            self.put(get_symbol_id(symbols, symbol).to_le_bytes());
            self.write_types(types);
        } else {
            self.put([0]);
        }
    }

    #[inline(always)]
    fn hash(&self) -> CacheHashKey {
        let (hi, lo) = xxh3_hash128(&self.buf[..self.len]);
        CacheHashKey { hi, lo }
    }
}

// PORT: the Go `get*Key` functions below are package functions. The ones
// that only use type ids (and alias symbols) are free functions; functions
// that write aliases take the symbol arena because `ast.GetSymbolId` does.
// Each also has a `Checker` method with the same name and Go parameters
// (supplying `&self.symbols`), so callers can use either form.

// Go: checker/checker.go:17928 getTypeListKey
// PERF: a list of 1 or 2 types is a 12 or 16 byte key (the count as 8 bytes,
// then 4 bytes for each type). It is built in a stack array and hashed with
// no `KeyBuilder`. Same bytes, so the same key.
pub fn get_type_list_key(types: &[TypeId]) -> CacheHashKey {
    let key = match *types {
        [t] => {
            let mut p = [0u8; 12];
            p[..8].copy_from_slice(&1u64.to_le_bytes());
            p[8..].copy_from_slice(&t.0.to_le_bytes());
            short_key_hash(&p)
        }
        [t0, t1] => {
            let mut p = [0u8; 16];
            p[..8].copy_from_slice(&2u64.to_le_bytes());
            p[8..12].copy_from_slice(&t0.0.to_le_bytes());
            p[12..].copy_from_slice(&t1.0.to_le_bytes());
            short_key_hash(&p)
        }
        _ => return type_list_key_with_builder(types),
    };
    debug_assert_eq!(key, type_list_key_with_builder(types));
    key
}

/// Go `getTypeListKey` through `keyBuilder`.
fn type_list_key_with_builder(types: &[TypeId]) -> CacheHashKey {
    let mut b = KeyBuilder::default();
    b.write_types(types);
    b.hash()
}

// Go: checker/checker.go:17934 getAliasKey
pub fn get_alias_key(symbols: &SymbolArena, alias: Option<&TypeAlias>) -> CacheHashKey {
    let mut b = KeyBuilder::default();
    b.write_alias(symbols, alias);
    b.hash()
}

// Go: checker/checker.go:17964 getIntersectionKey
// PERF: built in a `ShortKey` when the whole key fits in it, else through
// `keyBuilder`. Same bytes, so the same key.
pub fn get_intersection_key(
    symbols: &SymbolArena,
    types: &[TypeId],
    flags: IntersectionFlags,
    alias: Option<&TypeAlias>,
) -> CacheHashKey {
    let alias_parts = alias.map(|a| (a.symbol, a.type_arguments.as_slice()));
    let reduce = !flags.intersects(IntersectionFlags::NO_CONSTRAINT_REDUCTION);
    let tail_len = if reduce {
        alias_key_len(alias_parts)
    } else {
        1
    };
    if type_list_key_len(types.len()) + tail_len > SHORT_KEY_CAP {
        return intersection_key_with_builder(symbols, types, flags, alias);
    }
    let mut b = ShortKey::new();
    b.write_types(types);
    if reduce {
        b.write_alias(symbols, alias_parts);
    } else {
        b.put([b'*']);
    }
    let key = b.hash();
    debug_assert_eq!(
        key,
        intersection_key_with_builder(symbols, types, flags, alias)
    );
    key
}

/// Go `getIntersectionKey` through `keyBuilder`.
fn intersection_key_with_builder(
    symbols: &SymbolArena,
    types: &[TypeId],
    flags: IntersectionFlags,
    alias: Option<&TypeAlias>,
) -> CacheHashKey {
    let mut b = KeyBuilder::default();
    b.write_types(types);
    if !flags.intersects(IntersectionFlags::NO_CONSTRAINT_REDUCTION) {
        b.write_alias(symbols, alias);
    } else {
        b.write_byte(b'*');
    }
    b.hash()
}

// Go: checker/checker.go:17975 getTupleKey
pub fn get_tuple_key(
    ast: &Ast,
    element_infos: &[TupleElementInfo],
    readonly: bool,
) -> CacheHashKey {
    let mut b = KeyBuilder::default();
    for e in element_infos {
        if e.flags.intersects(ElementFlags::REQUIRED) {
            b.write_byte(b'#');
        } else if e.flags.intersects(ElementFlags::OPTIONAL) {
            b.write_byte(b'?');
        } else if e.flags.intersects(ElementFlags::REST) {
            b.write_byte(b'.');
        } else {
            b.write_byte(b'*');
        }
        if e.labeled_declaration.is_some() {
            b.write_node(ast, e.labeled_declaration);
        }
    }
    if readonly {
        b.write_byte(b'!');
    }
    b.hash()
}

// Go: checker/checker.go:17998 getTypeAliasInstantiationKey
pub fn get_type_alias_instantiation_key(
    symbols: &SymbolArena,
    type_arguments: &[TypeId],
    alias: Option<&TypeAlias>,
) -> CacheHashKey {
    get_type_instantiation_key(symbols, type_arguments, alias, false)
}

// Go: checker/checker.go:18002 getTypeInstantiationKey
pub fn get_type_instantiation_key(
    symbols: &SymbolArena,
    type_arguments: &[TypeId],
    alias: Option<&TypeAlias>,
    single_signature: bool,
) -> CacheHashKey {
    type_instantiation_key_parts(
        symbols,
        type_arguments,
        alias.map(|a| (a.symbol, a.type_arguments.as_slice())),
        single_signature,
    )
}

/// Go `getTypeInstantiationKey` and `getConditionalTypeKey`, which have the
/// same body: `writeTypes(typeArguments)`, `writeAlias(alias)` and then
/// `'!'` when `flag`. The alias is given as its symbol and type arguments,
/// so a caller can hash an alias that it has not built yet.
/// PERF: built in a `ShortKey` when the whole key fits in it, else through
/// `keyBuilder`. Same bytes, so the same key.
pub fn type_instantiation_key_parts(
    symbols: &SymbolArena,
    type_arguments: &[TypeId],
    alias: Option<(SymbolId, &[TypeId])>,
    flag: bool,
) -> CacheHashKey {
    let len = type_list_key_len(type_arguments.len()) + alias_key_len(alias) + usize::from(flag);
    if len > SHORT_KEY_CAP {
        return type_instantiation_key_with_builder(symbols, type_arguments, alias, flag);
    }
    let mut b = ShortKey::new();
    b.write_types(type_arguments);
    b.write_alias(symbols, alias);
    if flag {
        b.put([b'!']);
    }
    let key = b.hash();
    debug_assert_eq!(
        key,
        type_instantiation_key_with_builder(symbols, type_arguments, alias, flag)
    );
    key
}

/// `type_instantiation_key_parts` through `keyBuilder`.
fn type_instantiation_key_with_builder(
    symbols: &SymbolArena,
    type_arguments: &[TypeId],
    alias: Option<(SymbolId, &[TypeId])>,
    flag: bool,
) -> CacheHashKey {
    let mut b = KeyBuilder::default();
    b.write_types(type_arguments);
    // Go `b.writeAlias(alias)`, from the alias parts.
    if let Some((symbol, alias_type_arguments)) = alias {
        b.write_byte(1);
        b.write_symbol(symbols, symbol);
        b.write_types(alias_type_arguments);
    } else {
        b.write_byte(0);
    }
    if flag {
        b.write_byte(b'!');
    }
    b.hash()
}

// Go: checker/checker.go:18012 getIndexedAccessKey
pub fn get_indexed_access_key(
    symbols: &SymbolArena,
    object_type: TypeId,
    index_type: TypeId,
    access_flags: AccessFlags,
    alias: Option<&TypeAlias>,
) -> CacheHashKey {
    let mut b = KeyBuilder::default();
    b.write_type(object_type);
    b.write_type(index_type);
    b.write_uint32(access_flags.0);
    b.write_alias(symbols, alias);
    b.hash()
}

// Go: checker/checker.go:18021 getTemplateTypeKey
pub fn get_template_type_key(texts: &[String], types: &[TypeId]) -> CacheHashKey {
    let mut b = KeyBuilder::default();
    b.write_types(types);
    b.write_byte(b'|');
    for s in texts {
        b.write_int(s.len() as i32);
    }
    b.write_byte(b'|');
    for s in texts {
        b.write_string(s);
    }
    b.hash()
}

// Go: checker/checker.go:18035 getConditionalTypeKey
pub fn get_conditional_type_key(
    symbols: &SymbolArena,
    type_arguments: &[TypeId],
    alias: Option<&TypeAlias>,
    for_constraint: bool,
) -> CacheHashKey {
    type_instantiation_key_parts(
        symbols,
        type_arguments,
        alias.map(|a| (a.symbol, a.type_arguments.as_slice())),
        for_constraint,
    )
}

// Go: checker/checker.go:18063 getNodeListKey
pub fn get_node_list_key(ast: &Ast, nodes: &[Node]) -> CacheHashKey {
    let mut b = KeyBuilder::default();
    b.write_int(nodes.len() as i32);
    for &n in nodes {
        b.write_node(ast, n);
    }
    b.hash()
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:17928 getTypeListKey
    pub fn get_type_list_key(&self, types: &[TypeId]) -> CacheHashKey {
        // PORT: (`checker::work`, D-2112).
        self.spend(types.len());
        get_type_list_key(types)
    }

    // Go: checker/checker.go:17934 getAliasKey
    pub fn get_alias_key(&self, alias: Option<&TypeAlias>) -> CacheHashKey {
        get_alias_key(&self.symbols, alias)
    }

    // Go: checker/checker.go:17940 getUnionKey
    pub fn get_union_key(
        &self,
        types: &[TypeId],
        origin: TypeId,
        alias: Option<&TypeAlias>,
    ) -> CacheHashKey {
        // PORT: (`checker::work`, D-2112).
        self.spend(types.len().saturating_mul(2));
        let mut b = KeyBuilder::default();
        if origin.is_nil() {
            b.write_types(types);
        } else {
            let origin_flags = self.ty(origin).flags;
            if origin_flags.intersects(TypeFlags::UNION) {
                b.write_byte(b'|');
                b.write_types(self.ty(origin).types());
            } else if origin_flags.intersects(TypeFlags::INTERSECTION) {
                b.write_byte(b'&');
                b.write_types(self.ty(origin).types());
            } else if origin_flags.intersects(TypeFlags::INDEX) {
                // origin type id alone is insufficient, as `keyof x` may resolve to multiple WIP values while `x` is still resolving
                b.write_byte(b'#');
                b.write_type(origin);
                b.write_byte(b'|');
                b.write_types(types);
            } else {
                panic!("Unhandled case in getUnionKey");
            }
        }
        b.write_alias(&self.symbols, alias);
        b.hash()
    }

    // Go: checker/checker.go:17964 getIntersectionKey
    pub fn get_intersection_key(
        &self,
        types: &[TypeId],
        flags: IntersectionFlags,
        alias: Option<&TypeAlias>,
    ) -> CacheHashKey {
        // PORT: (`checker::work`, D-2112).
        self.spend(types.len());
        get_intersection_key(&self.symbols, types, flags, alias)
    }

    // Go: checker/checker.go:17975 getTupleKey
    pub fn get_tuple_key(
        &self,
        element_infos: &[TupleElementInfo],
        readonly: bool,
    ) -> CacheHashKey {
        get_tuple_key(self.ast, element_infos, readonly)
    }

    // Go: checker/checker.go:17998 getTypeAliasInstantiationKey
    pub fn get_type_alias_instantiation_key(
        &self,
        type_arguments: &[TypeId],
        alias: Option<&TypeAlias>,
    ) -> CacheHashKey {
        get_type_alias_instantiation_key(&self.symbols, type_arguments, alias)
    }

    // Go: checker/checker.go:18002 getTypeInstantiationKey
    pub fn get_type_instantiation_key(
        &self,
        type_arguments: &[TypeId],
        alias: Option<&TypeAlias>,
        single_signature: bool,
    ) -> CacheHashKey {
        get_type_instantiation_key(&self.symbols, type_arguments, alias, single_signature)
    }

    // Go: checker/checker.go:18012 getIndexedAccessKey
    pub fn get_indexed_access_key(
        &self,
        object_type: TypeId,
        index_type: TypeId,
        access_flags: AccessFlags,
        alias: Option<&TypeAlias>,
    ) -> CacheHashKey {
        get_indexed_access_key(&self.symbols, object_type, index_type, access_flags, alias)
    }

    // Go: checker/checker.go:18021 getTemplateTypeKey
    pub fn get_template_type_key(&self, texts: &[String], types: &[TypeId]) -> CacheHashKey {
        get_template_type_key(texts, types)
    }

    // Go: checker/checker.go:18035 getConditionalTypeKey
    pub fn get_conditional_type_key(
        &self,
        type_arguments: &[TypeId],
        alias: Option<&TypeAlias>,
        for_constraint: bool,
    ) -> CacheHashKey {
        get_conditional_type_key(&self.symbols, type_arguments, alias, for_constraint)
    }

    // Go: checker/checker.go:18045 getRelationKey
    // PORT: perf. A plain key is returned as its key bytes, not hashed (see
    // `RelationKey`).
    #[inline]
    pub fn get_relation_key(
        &mut self,
        source: TypeId,
        target: TypeId,
        intersection_state: IntersectionState,
        is_identity: bool,
        ignore_constraints: bool,
    ) -> (RelationKey, bool) {
        let (mut source, mut target) = (source, target);
        if is_identity && source > target {
            std::mem::swap(&mut source, &mut target);
        }
        if self.is_type_reference_with_generic_arguments(source)
            && self.is_type_reference_with_generic_arguments(target)
        {
            return self.generic_relation_key(
                source,
                target,
                intersection_state,
                ignore_constraints,
            );
        }
        (
            RelationKey::Plain(PlainRelationKey {
                source: source.0,
                target: target.0,
                intersection_state: intersection_state.0,
            }),
            false,
        )
    }

    /// The generic branch of Go `getRelationKey`, out of line.
    #[inline(never)]
    fn generic_relation_key(
        &mut self,
        source: TypeId,
        target: TypeId,
        intersection_state: IntersectionState,
        ignore_constraints: bool,
    ) -> (RelationKey, bool) {
        let mut b = KeyBuilder::default();
        b.write_byte(b'g');
        let constrained = b.write_generic_type_references(self, source, target, ignore_constraints);
        b.write_uint32(intersection_state.0);
        (RelationKey::Generic(b.hash()), constrained)
    }

    // Go: checker/checker.go:18063 getNodeListKey
    pub fn get_node_list_key(&self, nodes: &[Node]) -> CacheHashKey {
        get_node_list_key(self.ast, nodes)
    }

    // Go: checker/checker.go:18072 isTypeReferenceWithGenericArguments
    pub fn is_type_reference_with_generic_arguments(&mut self, t: TypeId) -> bool {
        if !self.is_non_deferred_type_reference(t) {
            return false;
        }
        // PORT: a resolved list is read in place instead of copied. It does
        // not change once set.
        let (count, memo) = {
            let d = self.ty(t).as_type_reference();
            (d.resolved_type_arguments.len(), d.generic_arguments_memo)
        };
        if count == 0 {
            let type_arguments = self.get_type_arguments(t);
            for t in type_arguments {
                if self.ty(t).flags.intersects(TypeFlags::TYPE_PARAMETER)
                    || self.is_type_reference_with_generic_arguments(t)
                {
                    return true;
                }
            }
            return false;
        }
        // PORT: memo, no Go counterpart. A non-deferred reference keeps its
        // non-empty resolved list for good, and the result depends only on
        // that list, so the walk runs once per type. Relation keys ask this
        // on every comparison.
        if memo != GenericArgumentsMemo::Unknown {
            debug_assert_eq!(
                memo == GenericArgumentsMemo::True,
                self.type_arguments_have_generic_arguments(t, count)
            );
            return memo == GenericArgumentsMemo::True;
        }
        let result = self.type_arguments_have_generic_arguments(t, count);
        let memo = if result {
            GenericArgumentsMemo::True
        } else {
            GenericArgumentsMemo::False
        };
        self.ty_mut(t)
            .as_type_reference_mut()
            .generic_arguments_memo = memo;
        result
    }

    /// The walk of `is_type_reference_with_generic_arguments` over the
    /// first `count` resolved type arguments of `t`.
    fn type_arguments_have_generic_arguments(&mut self, t: TypeId, count: usize) -> bool {
        for i in 0..count {
            let a = self.ty(t).as_type_reference().resolved_type_arguments[i];
            if self.ty(a).flags.intersects(TypeFlags::TYPE_PARAMETER)
                || self.is_type_reference_with_generic_arguments(a)
            {
                return true;
            }
        }
        false
    }

    // Go: checker/checker.go:18078 isNonDeferredTypeReference
    pub fn is_non_deferred_type_reference(&self, t: TypeId) -> bool {
        self.ty(t).object_flags.intersects(ObjectFlags::REFERENCE)
            && self.ty(t).as_type_reference().node.is_nil()
    }

    // Return true if type parameter originates in an unconstrained declaration in a type parameter list
    // Go: checker/checker.go:18083 isUnconstrainedTypeParameter
    pub fn is_unconstrained_type_parameter(&self, tp: TypeId) -> bool {
        let mut target = self.ty(tp).target();
        if target.is_nil() {
            target = tp;
        }
        let target_symbol = self.ty(target).symbol;
        if target_symbol.is_nil() {
            return false;
        }
        for &d in &self.sym(target_symbol).declarations {
            if is_type_parameter_declaration(self.ast, d)
                && (d.constraint(self.ast).is_some()
                    || is_mapped_type_node(self.ast, d.parent(self.ast))
                    || is_infer_type_node(self.ast, d.parent(self.ast)))
            {
                return false;
            }
        }
        true
    }

    // Go: checker/checker.go:18099 isNullOrUndefined
    pub fn is_null_or_undefined(&mut self, node: Node) -> bool {
        let expr = skip_parentheses(self.ast, node);
        match expr.kind(self.ast) {
            SyntaxKind::NullKeyword => true,
            SyntaxKind::Identifier => self.get_resolved_symbol(expr) == self.undefined_symbol,
            _ => false,
        }
    }
}

#[cfg(test)]
mod key_hash_tests {
    use super::*;

    /// `xxh3_hash128` matches the xxhash-rust `xxh3_128` for every length
    /// path, and `type_key_no_alias` matches the `KeyBuilder` key.
    #[test]
    fn xxh3_and_type_key_match_reference() {
        let mut x = 0x2545_f491_4f6c_dd1du64;
        let mut next = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let bytes: Vec<u8> = (0..4096).map(|_| next() as u8).collect();
        for l in 0..bytes.len() {
            let p = &bytes[..l];
            let want = xxhash_rust::xxh3::xxh3_128(p);
            assert_eq!(
                xxh3_hash128(p),
                ((want >> 64) as u64, want as u64),
                "len {l}"
            );
        }
        for _ in 0..100_000 {
            let t = TypeId(next() as u32);
            let mut b = KeyBuilder::default();
            b.write_type(t);
            // `write_alias(None)` writes this byte.
            b.write_byte(0);
            assert_eq!(type_key_no_alias(t), b.hash());
        }
    }

    /// `KeyBuilder` hashes the bytes it was given, in order, for keys that
    /// stay inline and keys that spill past the inline buffer. The short
    /// `get_type_list_key` paths hash the same bytes as the builder.
    /// The test keeps its accepted name from before tsgo#4784 renamed
    /// `KeyHasher` to `KeyBuilder`.
    #[test]
    fn key_hasher_and_short_keys_match_bytes() {
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        for _ in 0..2_000 {
            let mut b = KeyBuilder::default();
            let mut want = Vec::new();
            let writes = next() % 200;
            for _ in 0..writes {
                let v = next();
                match v % 5 {
                    0 => {
                        b.write_byte(v as u8);
                        want.push(v as u8);
                    }
                    1 => {
                        b.write_uint32(v as u32);
                        want.extend((v as u32).to_le_bytes());
                    }
                    2 => {
                        b.write_uint64(v);
                        want.extend(v.to_le_bytes());
                    }
                    3 => {
                        // Short strings, and now and then one longer than the
                        // inline buffer (Go writes it straight to the overflow).
                        let n = if (v >> 52) % 16 == 0 {
                            200 + (v >> 40) as usize % 100
                        } else {
                            (v >> 60) as usize % 9
                        };
                        let s: String = (0..n)
                            .map(|i| (b'a' + ((v >> (i % 60)) % 26) as u8) as char)
                            .collect();
                        b.write_string(&s);
                        want.extend_from_slice(s.as_bytes());
                    }
                    _ => {
                        let types: Vec<TypeId> =
                            (0..(v >> 56) % 80).map(|_| TypeId(next() as u32)).collect();
                        b.write_types(&types);
                        want.extend((types.len() as u64).to_le_bytes());
                        for t in &types {
                            want.extend(t.0.to_le_bytes());
                        }
                    }
                }
            }
            let (hi, lo) = xxh3_hash128(&want);
            assert_eq!(b.hash(), CacheHashKey { hi, lo }, "len {}", want.len());
        }
        for _ in 0..100_000 {
            let (t0, t1) = (TypeId(next() as u32), TypeId(next() as u32));
            assert_eq!(get_type_list_key(&[t0]), type_list_key_with_builder(&[t0]));
            assert_eq!(
                get_type_list_key(&[t0, t1]),
                type_list_key_with_builder(&[t0, t1])
            );
        }
    }
}
