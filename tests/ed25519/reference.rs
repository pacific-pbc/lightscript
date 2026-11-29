//! A third Ed25519 for tests/ed25519.rs, written from RFC 8032 (sections
//! 5.1.1 to 5.1.7) and FIPS 180-4: slow, variable time, and for tests only.
//! It signs, and gives two verdicts on a triple: the strict one that
//! `ed25519.verify` must give on both targets (docs/ed25519.md,
//! "Verification"), and the cofactored one that upstream Monocypher gives.
//! The differential test builds its mixed-order keys and signatures with
//! it. tests/ed25519.rs checks it on RFC 8032's vectors first.
#![allow(dead_code)]

use std::sync::OnceLock;

// ---------------------------------------------------------------------
// SHA-512 (FIPS 180-4, section 6.4).

const K: [u64; 80] = [
    0x428a2f98d728ae22,
    0x7137449123ef65cd,
    0xb5c0fbcfec4d3b2f,
    0xe9b5dba58189dbbc,
    0x3956c25bf348b538,
    0x59f111f1b605d019,
    0x923f82a4af194f9b,
    0xab1c5ed5da6d8118,
    0xd807aa98a3030242,
    0x12835b0145706fbe,
    0x243185be4ee4b28c,
    0x550c7dc3d5ffb4e2,
    0x72be5d74f27b896f,
    0x80deb1fe3b1696b1,
    0x9bdc06a725c71235,
    0xc19bf174cf692694,
    0xe49b69c19ef14ad2,
    0xefbe4786384f25e3,
    0x0fc19dc68b8cd5b5,
    0x240ca1cc77ac9c65,
    0x2de92c6f592b0275,
    0x4a7484aa6ea6e483,
    0x5cb0a9dcbd41fbd4,
    0x76f988da831153b5,
    0x983e5152ee66dfab,
    0xa831c66d2db43210,
    0xb00327c898fb213f,
    0xbf597fc7beef0ee4,
    0xc6e00bf33da88fc2,
    0xd5a79147930aa725,
    0x06ca6351e003826f,
    0x142929670a0e6e70,
    0x27b70a8546d22ffc,
    0x2e1b21385c26c926,
    0x4d2c6dfc5ac42aed,
    0x53380d139d95b3df,
    0x650a73548baf63de,
    0x766a0abb3c77b2a8,
    0x81c2c92e47edaee6,
    0x92722c851482353b,
    0xa2bfe8a14cf10364,
    0xa81a664bbc423001,
    0xc24b8b70d0f89791,
    0xc76c51a30654be30,
    0xd192e819d6ef5218,
    0xd69906245565a910,
    0xf40e35855771202a,
    0x106aa07032bbd1b8,
    0x19a4c116b8d2d0c8,
    0x1e376c085141ab53,
    0x2748774cdf8eeb99,
    0x34b0bcb5e19b48a8,
    0x391c0cb3c5c95a63,
    0x4ed8aa4ae3418acb,
    0x5b9cca4f7763e373,
    0x682e6ff3d6b2b8a3,
    0x748f82ee5defb2fc,
    0x78a5636f43172f60,
    0x84c87814a1f0ab72,
    0x8cc702081a6439ec,
    0x90befffa23631e28,
    0xa4506cebde82bde9,
    0xbef9a3f7b2c67915,
    0xc67178f2e372532b,
    0xca273eceea26619c,
    0xd186b8c721c0c207,
    0xeada7dd6cde0eb1e,
    0xf57d4f7fee6ed178,
    0x06f067aa72176fba,
    0x0a637dc5a2c898a6,
    0x113f9804bef90dae,
    0x1b710b35131c471b,
    0x28db77f523047d84,
    0x32caab7b40c72493,
    0x3c9ebe0a15c9bebc,
    0x431d67c49c100d4c,
    0x4cc5d4becb3e42b6,
    0x597f299cfc657e2a,
    0x5fcb6fab3ad6faec,
    0x6c44198c4a475817,
];

pub fn sha512(data: &[u8]) -> [u8; 64] {
    let mut h: [u64; 8] = [
        0x6a09e667f3bcc908,
        0xbb67ae8584caa73b,
        0x3c6ef372fe94f82b,
        0xa54ff53a5f1d36f1,
        0x510e527fade682d1,
        0x9b05688c2b3e6c1f,
        0x1f83d9abfb41bd6b,
        0x5be0cd19137e2179,
    ];
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 128 != 112 {
        padded.push(0);
    }
    padded.extend_from_slice(&((data.len() as u128) * 8).to_be_bytes());
    for block in padded.chunks(128) {
        let mut w = [0u64; 80];
        for t in 0..16 {
            w[t] = u64::from_be_bytes(block[8 * t..8 * t + 8].try_into().unwrap());
        }
        for t in 16..80 {
            let s0 = w[t - 15].rotate_right(1) ^ w[t - 15].rotate_right(8) ^ (w[t - 15] >> 7);
            let s1 = w[t - 2].rotate_right(19) ^ w[t - 2].rotate_right(61) ^ (w[t - 2] >> 6);
            w[t] = w[t - 16].wrapping_add(s0).wrapping_add(w[t - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for t in 0..80 {
            let s1 = e.rotate_right(14) ^ e.rotate_right(18) ^ e.rotate_right(41);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[t]).wrapping_add(w[t]);
            let s0 = a.rotate_right(28) ^ a.rotate_right(34) ^ a.rotate_right(39);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, value) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(value);
        }
    }
    let mut out = [0u8; 64];
    for (i, word) in h.iter().enumerate() {
        out[8 * i..8 * i + 8].copy_from_slice(&word.to_be_bytes());
    }
    out
}

// ---------------------------------------------------------------------
// The field of p = 2^255 - 19, in five limbs of 51 bits.

const MASK: u64 = (1 << 51) - 1;

#[derive(Clone, Copy, Debug)]
pub struct Fe([u64; 5]);

fn carry(mut l: [u64; 5]) -> [u64; 5] {
    for i in 0..4 {
        l[i + 1] += l[i] >> 51;
        l[i] &= MASK;
    }
    l[0] += 19 * (l[4] >> 51);
    l[4] &= MASK;
    l
}

impl Fe {
    const ZERO: Fe = Fe([0; 5]);
    const ONE: Fe = Fe([1, 0, 0, 0, 0]);

    fn small(n: u64) -> Fe {
        Fe([n, 0, 0, 0, 0])
    }

    /// The low 255 bits of `b`, little-endian; bit 255 is left out.
    fn from_bytes(b: &[u8; 32]) -> Fe {
        let load = |i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap());
        Fe([
            load(0) & MASK,
            (load(6) >> 3) & MASK,
            (load(12) >> 6) & MASK,
            (load(19) >> 1) & MASK,
            (load(24) >> 12) & MASK,
        ])
    }

    /// The canonical encoding, the value reduced below p.
    fn to_bytes(self) -> [u8; 32] {
        let mut l = carry(carry(self.0));
        let mut q = (l[0] + 19) >> 51;
        for limb in &l[1..] {
            q = (limb + q) >> 51;
        }
        l[0] += 19 * q;
        for i in 0..4 {
            l[i + 1] += l[i] >> 51;
            l[i] &= MASK;
        }
        l[4] &= MASK;
        let words =
            [l[0] | l[1] << 51, l[1] >> 13 | l[2] << 38, l[2] >> 26 | l[3] << 25, l[3] >> 39 | l[4] << 12];
        let mut out = [0u8; 32];
        for (i, word) in words.iter().enumerate() {
            out[8 * i..8 * i + 8].copy_from_slice(&word.to_le_bytes());
        }
        out
    }

    fn add(self, o: Fe) -> Fe {
        let (a, b) = (carry(self.0), carry(o.0));
        Fe(carry([a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3], a[4] + b[4]]))
    }

    /// `self - o`, as `self + 2p - o`.
    fn sub(self, o: Fe) -> Fe {
        let (a, b) = (carry(self.0), carry(o.0));
        let two_p = [(MASK - 18) * 2, MASK * 2, MASK * 2, MASK * 2, MASK * 2];
        Fe(carry([
            a[0] + two_p[0] - b[0],
            a[1] + two_p[1] - b[1],
            a[2] + two_p[2] - b[2],
            a[3] + two_p[3] - b[3],
            a[4] + two_p[4] - b[4],
        ]))
    }

    fn neg(self) -> Fe {
        Fe::ZERO.sub(self)
    }

    fn mul(self, o: Fe) -> Fe {
        let (a, b) = (carry(self.0), carry(o.0));
        let m = |x: u64, y: u64| (x as u128) * (y as u128);
        let (b1, b2, b3, b4) = (b[1] * 19, b[2] * 19, b[3] * 19, b[4] * 19);
        let c0 = m(a[0], b[0]) + m(a[4], b1) + m(a[3], b2) + m(a[2], b3) + m(a[1], b4);
        let c1 = m(a[1], b[0]) + m(a[0], b[1]) + m(a[4], b2) + m(a[3], b3) + m(a[2], b4);
        let c2 = m(a[2], b[0]) + m(a[1], b[1]) + m(a[0], b[2]) + m(a[4], b3) + m(a[3], b4);
        let c3 = m(a[3], b[0]) + m(a[2], b[1]) + m(a[1], b[2]) + m(a[0], b[3]) + m(a[4], b4);
        let c4 = m(a[4], b[0]) + m(a[3], b[1]) + m(a[2], b[2]) + m(a[1], b[3]) + m(a[0], b[4]);
        let c1 = c1 + (c0 >> 51);
        let c2 = c2 + (c1 >> 51);
        let c3 = c3 + (c2 >> 51);
        let c4 = c4 + (c3 >> 51);
        let top = (c4 >> 51) as u64;
        Fe(carry([
            (c0 as u64 & MASK) + 19 * top,
            c1 as u64 & MASK,
            c2 as u64 & MASK,
            c3 as u64 & MASK,
            c4 as u64 & MASK,
        ]))
    }

    /// `self` to the power of the little-endian `exponent`.
    fn pow(self, exponent: &[u8; 32]) -> Fe {
        let mut out = Fe::ONE;
        for bit in (0..256).rev() {
            out = out.mul(out);
            if exponent[bit / 8] >> (bit % 8) & 1 == 1 {
                out = out.mul(self);
            }
        }
        out
    }

    fn invert(self) -> Fe {
        // p - 2
        let mut e = [0xff; 32];
        e[0] = 0xeb;
        e[31] = 0x7f;
        self.pow(&e)
    }

    fn equals(self, o: Fe) -> bool {
        self.to_bytes() == o.to_bytes()
    }

    fn is_negative(self) -> bool {
        self.to_bytes()[0] & 1 == 1
    }
}

/// d = -121665 / 121666 (RFC 8032, section 5.1).
fn d() -> Fe {
    static D: OnceLock<Fe> = OnceLock::new();
    *D.get_or_init(|| Fe::small(121665).neg().mul(Fe::small(121666).invert()))
}

/// sqrt(-1) = 2^((p - 1) / 4) (RFC 8032, section 5.1.3).
fn sqrt_minus_one() -> Fe {
    static ROOT: OnceLock<Fe> = OnceLock::new();
    *ROOT.get_or_init(|| {
        let mut e = [0xff; 32];
        e[0] = 0xfb;
        e[31] = 0x1f;
        Fe::small(2).pow(&e)
    })
}

// ---------------------------------------------------------------------
// Points, in extended coordinates (X, Y, Z, T): x = X/Z, y = Y/Z, xy = T/Z.

#[derive(Clone, Copy, Debug)]
pub struct Point {
    x: Fe,
    y: Fe,
    z: Fe,
    t: Fe,
}

impl Point {
    pub fn identity() -> Point {
        Point { x: Fe::ZERO, y: Fe::ONE, z: Fe::ONE, t: Fe::ZERO }
    }

    /// RFC 8032, section 5.1.4: complete on this curve, so it doubles too.
    pub fn add(self, o: Point) -> Point {
        let a = self.y.sub(self.x).mul(o.y.sub(o.x));
        let b = self.y.add(self.x).mul(o.y.add(o.x));
        let c = self.t.mul(Fe::small(2)).mul(d()).mul(o.t);
        let dd = self.z.mul(Fe::small(2)).mul(o.z);
        let (e, f, g, h) = (b.sub(a), dd.sub(c), dd.add(c), b.add(a));
        Point { x: e.mul(f), y: g.mul(h), t: e.mul(h), z: f.mul(g) }
    }

    pub fn neg(self) -> Point {
        Point { x: self.x.neg(), y: self.y, z: self.z, t: self.t.neg() }
    }

    /// `[n]self`, for a little-endian `n` of 32 bytes.
    pub fn times(self, n: &[u8; 32]) -> Point {
        let mut out = Point::identity();
        for bit in (0..256).rev() {
            out = out.add(out);
            if n[bit / 8] >> (bit % 8) & 1 == 1 {
                out = out.add(self);
            }
        }
        out
    }

    /// RFC 8032, section 5.1.2.
    pub fn encode(self) -> [u8; 32] {
        let zi = self.z.invert();
        let (x, y) = (self.x.mul(zi), self.y.mul(zi));
        let mut out = y.to_bytes();
        out[31] |= (x.is_negative() as u8) << 7;
        out
    }

    /// RFC 8032, section 5.1.3, which refuses y >= p.
    pub fn decode(b: &[u8; 32]) -> Option<Point> {
        let mut bytes = *b;
        let sign = bytes[31] >> 7;
        bytes[31] &= 0x7f;
        if !below(&bytes, &FIELD_PRIME) {
            return None;
        }
        let y = Fe::from_bytes(&bytes);
        let yy = y.mul(y);
        let u = yy.sub(Fe::ONE);
        let v = d().mul(yy).add(Fe::ONE);
        let v3 = v.mul(v).mul(v);
        let v7 = v3.mul(v3).mul(v);
        // (p - 5) / 8
        let mut e = [0xff; 32];
        e[0] = 0xfd;
        e[31] = 0x0f;
        let mut x = u.mul(v3).mul(u.mul(v7).pow(&e));
        let vxx = v.mul(x).mul(x);
        if vxx.equals(u.neg()) {
            x = x.mul(sqrt_minus_one());
        } else if !vxx.equals(u) {
            return None;
        }
        if x.equals(Fe::ZERO) && sign == 1 {
            return None;
        }
        if x.is_negative() != (sign == 1) {
            x = x.neg();
        }
        Some(Point { x, y, z: Fe::ONE, t: x.mul(y) })
    }

    pub fn equals(self, o: Point) -> bool {
        self.encode() == o.encode()
    }
}

/// The base point: y = 4/5, x even (RFC 8032, section 5.1).
pub fn base() -> Point {
    static BASE: OnceLock<Point> = OnceLock::new();
    *BASE.get_or_init(|| Point::decode(&Fe::small(4).mul(Fe::small(5).invert()).to_bytes()).unwrap())
}

/// The eight points of order dividing 8: `[i]T` for a point T of order 8,
/// libsodium's encoding `26e8958f...` (its small-order list).
pub fn torsion() -> Vec<Point> {
    let t =
        Point::decode(&bytes32("26e8958fc2b227b045c3f489f2ef98f0d5dfac05d3c63339b13802886d53fc05")).unwrap();
    let mut out = vec![Point::identity()];
    for i in 1..8 {
        out.push(out[i - 1].add(t));
    }
    out
}

// ---------------------------------------------------------------------
// Scalars, and the strict checks' constants.

/// p, little-endian.
pub const FIELD_PRIME: [u8; 32] = [
    0xed, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x7f,
];

/// L = 2^252 + 27742317777372353535851937790883648493, little-endian.
pub const GROUP_ORDER: [u8; 32] = [
    0xed, 0xd3, 0xf5, 0x5c, 0x1a, 0x63, 0x12, 0x58, 0xd6, 0x9c, 0xf7, 0xa2, 0xde, 0xf9, 0xde, 0x14, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x10,
];

/// libsodium's seven small-order encodings (`ed25519_ref10.c`,
/// `ge25519_has_small_order`), compared with the sign bit cleared.
pub const SMALL_ORDER: [&str; 7] = [
    "0000000000000000000000000000000000000000000000000000000000000000",
    "0100000000000000000000000000000000000000000000000000000000000000",
    "26e8958fc2b227b045c3f489f2ef98f0d5dfac05d3c63339b13802886d53fc05",
    "c7176a703d4dd84fba3c0b760d10670f2a2053fa2c39ccc64ec7fd7792ac037a",
    "ecffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
    "edffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
    "eeffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
];

/// Whether little-endian `a` < `b`.
pub fn below(a: &[u8; 32], b: &[u8; 32]) -> bool {
    for i in (0..32).rev() {
        if a[i] != b[i] {
            return a[i] < b[i];
        }
    }
    false
}

/// A little-endian number of any length, reduced mod L, bit by bit.
pub fn reduce(n: &[u8]) -> [u8; 32] {
    let l = limbs(&GROUP_ORDER);
    let mut r = [0u64; 4];
    for bit in (0..n.len() * 8).rev() {
        let mut top = 0;
        for limb in r.iter_mut() {
            let next = *limb >> 63;
            *limb = *limb << 1 | top;
            top = next;
        }
        r[0] |= (n[bit / 8] >> (bit % 8) & 1) as u64;
        if !limbs_below(&r, &l) {
            let mut borrow = 0;
            for (limb, sub) in r.iter_mut().zip(l) {
                let (a, b1) = limb.overflowing_sub(sub);
                let (a, b2) = a.overflowing_sub(borrow);
                *limb = a;
                borrow = (b1 || b2) as u64;
            }
        }
    }
    let mut out = [0u8; 32];
    for (i, limb) in r.iter().enumerate() {
        out[8 * i..8 * i + 8].copy_from_slice(&limb.to_le_bytes());
    }
    out
}

fn limbs(b: &[u8; 32]) -> [u64; 4] {
    let mut out = [0u64; 4];
    for (i, limb) in out.iter_mut().enumerate() {
        *limb = u64::from_le_bytes(b[8 * i..8 * i + 8].try_into().unwrap());
    }
    out
}

fn limbs_below(a: &[u64; 4], b: &[u64; 4]) -> bool {
    for i in (0..4).rev() {
        if a[i] != b[i] {
            return a[i] < b[i];
        }
    }
    false
}

/// (a * b + c) mod L, for little-endian 32-byte a, b and c.
pub fn mul_add(a: &[u8; 32], b: &[u8; 32], c: &[u8; 32]) -> [u8; 32] {
    let (a, b) = (limbs(a), limbs(b));
    let mut product = [0u64; 9];
    for i in 0..4 {
        let mut top: u128 = 0;
        for j in 0..4 {
            let sum = product[i + j] as u128 + (a[i] as u128) * (b[j] as u128) + top;
            product[i + j] = sum as u64;
            top = sum >> 64;
        }
        product[i + 4] = top as u64;
    }
    let mut top: u128 = 0;
    for (i, limb) in limbs(c).iter().enumerate() {
        let sum = product[i] as u128 + *limb as u128 + top;
        product[i] = sum as u64;
        top = sum >> 64;
    }
    let mut i = 4;
    while top != 0 {
        let sum = product[i] as u128 + top;
        product[i] = sum as u64;
        top = sum >> 64;
        i += 1;
    }
    let mut bytes = Vec::new();
    for limb in product {
        bytes.extend_from_slice(&limb.to_le_bytes());
    }
    reduce(&bytes)
}

// ---------------------------------------------------------------------
// Ed25519.

pub fn bytes32(hex: &str) -> [u8; 32] {
    from_hex(hex).try_into().unwrap()
}

pub fn from_hex(hex: &str) -> Vec<u8> {
    assert!(hex.len().is_multiple_of(2), "odd hex: {hex}");
    (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect()
}

pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The clamped secret scalar and the nonce prefix of a seed (section 5.1.5).
pub fn expand(seed: &[u8; 32]) -> ([u8; 32], [u8; 32]) {
    let h = sha512(seed);
    let mut a: [u8; 32] = h[..32].try_into().unwrap();
    a[0] &= 248;
    a[31] &= 127;
    a[31] |= 64;
    (a, h[32..].try_into().unwrap())
}

pub fn public_key(seed: &[u8; 32]) -> [u8; 32] {
    base().times(&expand(seed).0).encode()
}

/// k = SHA-512(R || A || M) mod L.
pub fn challenge(r: &[u8], a: &[u8], message: &[u8]) -> [u8; 32] {
    reduce(&sha512(&[r, a, message].concat()))
}

/// RFC 8032, section 5.1.6.
pub fn sign(seed: &[u8; 32], message: &[u8]) -> [u8; 64] {
    let (a, prefix) = expand(seed);
    let public = base().times(&a).encode();
    let r = reduce(&sha512(&[&prefix[..], message].concat()));
    let big_r = base().times(&r).encode();
    let s = mul_add(&challenge(&big_r, &public, message), &a, &r);
    [big_r, s].concat().try_into().unwrap()
}

/// The strict checks before the equation (docs/ed25519.md, "Verification",
/// items 1.1 to 1.4).
pub fn checks_pass(public: &[u8], signature: &[u8]) -> bool {
    if public.len() != 32 || signature.len() != 64 {
        return false;
    }
    let cleared = |b: &[u8]| {
        let mut c: [u8; 32] = b[..32].try_into().unwrap();
        c[31] &= 0x7f;
        c
    };
    let (a, r) = (cleared(public), cleared(&signature[..32]));
    if !below(&a, &FIELD_PRIME) || !below(&r, &FIELD_PRIME) {
        return false;
    }
    if SMALL_ORDER.contains(&to_hex(&a).as_str()) || SMALL_ORDER.contains(&to_hex(&r).as_str()) {
        return false;
    }
    below(&signature[32..].try_into().unwrap(), &GROUP_ORDER)
}

/// `ed25519.verify`'s verdict: the checks, then the cofactorless equation,
/// the encoding of [S]B - [k]A against the R bytes (item 1.5).
pub fn verify_strict(public: &[u8], message: &[u8], signature: &[u8]) -> bool {
    if !checks_pass(public, signature) {
        return false;
    }
    let Some(a) = Point::decode(&public.try_into().unwrap()) else {
        return false;
    };
    let k = challenge(&signature[..32], public, message);
    let s: [u8; 32] = signature[32..].try_into().unwrap();
    base().times(&s).add(a.times(&k).neg()).encode()[..] == signature[..32]
}

/// Upstream Monocypher's equation, cofactored: [8]([S]B - [k]A - R) is the
/// identity, for A and R on the curve and S < L. Unlike Monocypher, it
/// refuses y >= p; the tests ask it only of canonical encodings.
pub fn verify_cofactored(public: &[u8], message: &[u8], signature: &[u8]) -> bool {
    if public.len() != 32 || signature.len() != 64 {
        return false;
    }
    let s: [u8; 32] = signature[32..].try_into().unwrap();
    let (Some(a), Some(r)) =
        (Point::decode(&public.try_into().unwrap()), Point::decode(&signature[..32].try_into().unwrap()))
    else {
        return false;
    };
    if !below(&s, &GROUP_ORDER) {
        return false;
    }
    let k = challenge(&signature[..32], public, message);
    let mut eight = [0u8; 32];
    eight[0] = 8;
    base().times(&s).add(a.times(&k).neg()).add(r.neg()).times(&eight).equals(Point::identity())
}
