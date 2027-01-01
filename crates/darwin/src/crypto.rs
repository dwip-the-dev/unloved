//! Darwin CommonCrypto (`CC_SHA256`, `CC_SHA512`, `CCHmac`, `CCRandomGenerateBytes`).

use std::ffi::{c_int, c_void};
use std::ptr;

pub const K_CC_SUCCESS: c_int = 0;
pub const K_CC_PARAM_ERROR: c_int = -4300;
pub const K_CC_UNIMPLEMENTED: c_int = -4305;

pub const CC_SHA256_DIGEST_LENGTH: usize = 32;
pub const CC_SHA256_BLOCK_BYTES: usize = 64;

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// Darwin `CC_SHA256_CTX` ABI layout (count[2] = 16, hash[8] = 32, wbuf[16] = 64 => 112 bytes).
#[repr(C)]
pub struct DarwinSha256Ctx {
    pub count: [u32; 2],
    pub hash: [u32; 8],
    pub wbuf: [u32; 16],
}

fn sha256_compress(state: &mut [u32; 8], block: &[u8; 64]) {
    let mut w = [0u32; 64];
    for i in 0..16 {
        w[i] = u32::from_be_bytes([
            block[i * 4],
            block[i * 4 + 1],
            block[i * 4 + 2],
            block[i * 4 + 3],
        ]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }

    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let temp1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(SHA256_K[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let temp2 = s0.wrapping_add(maj);
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(temp1);
        d = c;
        c = b;
        b = a;
        a = temp1.wrapping_add(temp2);
    }

    state[0] = state[0].wrapping_add(a);
    state[1] = state[1].wrapping_add(b);
    state[2] = state[2].wrapping_add(c);
    state[3] = state[3].wrapping_add(d);
    state[4] = state[4].wrapping_add(e);
    state[5] = state[5].wrapping_add(f);
    state[6] = state[6].wrapping_add(g);
    state[7] = state[7].wrapping_add(h);
}

#[inline]
fn ctx_bit_len(ctx: &DarwinSha256Ctx) -> u64 {
    (u64::from(ctx.count[1]) << 32) | u64::from(ctx.count[0])
}

#[inline]
fn set_ctx_bit_len(ctx: &mut DarwinSha256Ctx, bits: u64) {
    ctx.count[0] = (bits & 0xffff_ffff) as u32;
    ctx.count[1] = (bits >> 32) as u32;
}

/// # Safety
/// `ctx` must point to a writable [`DarwinSha256Ctx`].
pub unsafe extern "C" fn cc_sha256_init(ctx: *mut DarwinSha256Ctx) -> c_int {
    if ctx.is_null() {
        return 0;
    }
    // SAFETY: Caller passes writable `DarwinSha256Ctx`.
    let c = unsafe { &mut *ctx };
    c.count = [0, 0];
    c.hash = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    c.wbuf = [0; 16];
    1
}

/// # Safety
/// `ctx` must be initialized and `data` readable for `len` bytes.
pub unsafe extern "C" fn cc_sha256_update(
    ctx: *mut DarwinSha256Ctx,
    data: *const c_void,
    len: u32,
) -> c_int {
    if ctx.is_null() || (len > 0 && data.is_null()) {
        return 0;
    }
    if len == 0 {
        return 1;
    }
    // SAFETY: Caller provides valid `ctx` and `len` readable bytes at `data`.
    let c = unsafe { &mut *ctx };
    let input = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), len as usize) };

    let cur_bits = ctx_bit_len(c);
    let mut buffered = ((cur_bits / 8) % 64) as usize;
    set_ctx_bit_len(c, cur_bits.wrapping_add((len as u64) * 8));

    let buf_bytes = unsafe { std::slice::from_raw_parts_mut(c.wbuf.as_mut_ptr().cast::<u8>(), 64) };
    let mut offset = 0usize;
    if buffered > 0 {
        let take = (64 - buffered).min(input.len());
        buf_bytes[buffered..buffered + take].copy_from_slice(&input[..take]);
        buffered += take;
        offset += take;
        if buffered == 64 {
            let block: [u8; 64] = buf_bytes.try_into().unwrap();
            sha256_compress(&mut c.hash, &block);
        }
    }
    while offset + 64 <= input.len() {
        let block: [u8; 64] = input[offset..offset + 64].try_into().unwrap();
        sha256_compress(&mut c.hash, &block);
        offset += 64;
    }
    let rem = input.len() - offset;
    if rem > 0 {
        buf_bytes[..rem].copy_from_slice(&input[offset..]);
    }
    1
}

/// # Safety
/// `md` must be writable for 32 bytes and `ctx` valid.
pub unsafe extern "C" fn cc_sha256_final(md: *mut u8, ctx: *mut DarwinSha256Ctx) -> c_int {
    if md.is_null() || ctx.is_null() {
        return 0;
    }
    // SAFETY: Valid pointers per C API contract.
    let c = unsafe { &mut *ctx };
    let total_bits = ctx_bit_len(c);
    let buffered = ((total_bits / 8) % 64) as usize;
    let buf_bytes = unsafe { std::slice::from_raw_parts_mut(c.wbuf.as_mut_ptr().cast::<u8>(), 64) };

    buf_bytes[buffered] = 0x80;
    if buffered < 56 {
        buf_bytes[buffered + 1..56].fill(0);
    } else {
        buf_bytes[buffered + 1..64].fill(0);
        let block: [u8; 64] = buf_bytes.try_into().unwrap();
        sha256_compress(&mut c.hash, &block);
        buf_bytes[..56].fill(0);
    }
    buf_bytes[56..64].copy_from_slice(&total_bits.to_be_bytes());
    let final_block: [u8; 64] = buf_bytes.try_into().unwrap();
    sha256_compress(&mut c.hash, &final_block);

    for (i, word) in c.hash.iter().enumerate() {
        // SAFETY: `md` has at least 32 writable bytes.
        unsafe { ptr::copy_nonoverlapping(word.to_be_bytes().as_ptr(), md.add(i * 4), 4) };
    }
    1
}

/// # Safety
/// `data` must be readable for `len` bytes and `md` writable for 32 bytes.
pub unsafe extern "C" fn cc_sha256(data: *const c_void, len: u32, md: *mut u8) -> *mut u8 {
    if md.is_null() {
        return ptr::null_mut();
    }
    let mut ctx = DarwinSha256Ctx {
        count: [0, 0],
        hash: [0; 8],
        wbuf: [0; 16],
    };
    // SAFETY: Local stack struct and caller `data`/`md`.
    unsafe {
        cc_sha256_init(&raw mut ctx);
        cc_sha256_update(&raw mut ctx, data, len);
        cc_sha256_final(md, &raw mut ctx);
    }
    md
}

/// Computes `CC_SHA256` directly over a Rust byte slice.
#[must_use]
pub fn sha256_bytes(bytes: &[u8]) -> [u8; CC_SHA256_DIGEST_LENGTH] {
    let mut out = [0u8; CC_SHA256_DIGEST_LENGTH];
    // SAFETY: Valid slice and output buffer.
    unsafe {
        cc_sha256(bytes.as_ptr().cast(), bytes.len() as u32, out.as_mut_ptr());
    }
    out
}

pub const CC_SHA1_DIGEST_LENGTH: usize = 20;
pub const CC_SHA1_BLOCK_BYTES: usize = 64;

/// Darwin `CC_SHA1_CTX` ABI layout (96 bytes: `h0..h4`, `Nl`, `Nh`, `data[16]`, `num`).
#[repr(C)]
pub struct DarwinSha1Ctx {
    pub h: [u32; 5],
    pub nl: u32,
    pub nh: u32,
    pub data: [u32; 16],
    pub num: u32,
}

fn sha1_compress(state: &mut [u32; 5], block: &[u8; 64]) {
    let mut w = [0u32; 80];
    for i in 0..16 {
        w[i] = u32::from_be_bytes([
            block[i * 4],
            block[i * 4 + 1],
            block[i * 4 + 2],
            block[i * 4 + 3],
        ]);
    }
    for i in 16..80 {
        w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
    }
    let [mut a, mut b, mut c, mut d, mut e] = *state;
    for (i, &wi) in w.iter().enumerate() {
        let (f, k) = match i {
            0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999u32),
            20..=39 => (b ^ c ^ d, 0x6ED9_EBA1u32),
            40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDCu32),
            _ => (b ^ c ^ d, 0xCA62_C1D6u32),
        };
        let temp = a
            .rotate_left(5)
            .wrapping_add(f)
            .wrapping_add(e)
            .wrapping_add(k)
            .wrapping_add(wi);
        e = d;
        d = c;
        c = b.rotate_left(30);
        b = a;
        a = temp;
    }
    state[0] = state[0].wrapping_add(a);
    state[1] = state[1].wrapping_add(b);
    state[2] = state[2].wrapping_add(c);
    state[3] = state[3].wrapping_add(d);
    state[4] = state[4].wrapping_add(e);
}

#[inline]
fn sha1_bit_len(ctx: &DarwinSha1Ctx) -> u64 {
    (u64::from(ctx.nh) << 32) | u64::from(ctx.nl)
}

#[inline]
fn set_sha1_bit_len(ctx: &mut DarwinSha1Ctx, bits: u64) {
    ctx.nl = (bits & 0xffff_ffff) as u32;
    ctx.nh = (bits >> 32) as u32;
}

/// # Safety
/// `ctx` must point to a writable [`DarwinSha1Ctx`].
pub unsafe extern "C" fn cc_sha1_init(ctx: *mut DarwinSha1Ctx) -> c_int {
    if ctx.is_null() {
        return 0;
    }
    let c = unsafe { &mut *ctx };
    c.h = [
        0x6745_2301,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
    ];
    c.nl = 0;
    c.nh = 0;
    c.data = [0; 16];
    c.num = 0;
    1
}

/// # Safety
/// `ctx` must be valid and `data` readable for `len` bytes when `len > 0`.
pub unsafe extern "C" fn cc_sha1_update(
    ctx: *mut DarwinSha1Ctx,
    data: *const c_void,
    len: u32,
) -> c_int {
    if ctx.is_null() || (len > 0 && data.is_null()) {
        return 0;
    }
    if len == 0 {
        return 1;
    }
    let c = unsafe { &mut *ctx };
    let input = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), len as usize) };
    let prev_bits = sha1_bit_len(c);
    let mut buf_used = ((prev_bits / 8) as usize) % CC_SHA1_BLOCK_BYTES;
    set_sha1_bit_len(c, prev_bits.wrapping_add((len as u64) * 8));

    let buf_ptr = c.data.as_mut_ptr().cast::<u8>();
    let buf = unsafe { std::slice::from_raw_parts_mut(buf_ptr, CC_SHA1_BLOCK_BYTES) };
    let mut off = 0usize;
    while off < input.len() {
        let take = (CC_SHA1_BLOCK_BYTES - buf_used).min(input.len() - off);
        buf[buf_used..buf_used + take].copy_from_slice(&input[off..off + take]);
        buf_used += take;
        off += take;
        if buf_used == CC_SHA1_BLOCK_BYTES {
            let mut block = [0u8; CC_SHA1_BLOCK_BYTES];
            block.copy_from_slice(buf);
            sha1_compress(&mut c.h, &block);
            buf_used = 0;
        }
    }
    c.num = buf_used as u32;
    1
}

/// # Safety
/// `ctx` must be valid and `md` writable for 20 bytes.
pub unsafe extern "C" fn cc_sha1_final(md: *mut u8, ctx: *mut DarwinSha1Ctx) -> c_int {
    if md.is_null() || ctx.is_null() {
        return 0;
    }
    let c = unsafe { &mut *ctx };
    let total_bits = sha1_bit_len(c);
    let mut buf_used = ((total_bits / 8) as usize) % CC_SHA1_BLOCK_BYTES;
    let buf_ptr = c.data.as_mut_ptr().cast::<u8>();
    let buf = unsafe { std::slice::from_raw_parts_mut(buf_ptr, CC_SHA1_BLOCK_BYTES) };
    buf[buf_used] = 0x80;
    buf_used += 1;
    if buf_used > 56 {
        buf[buf_used..].fill(0);
        let mut block = [0u8; CC_SHA1_BLOCK_BYTES];
        block.copy_from_slice(buf);
        sha1_compress(&mut c.h, &block);
        buf[..56].fill(0);
    } else {
        buf[buf_used..56].fill(0);
    }
    buf[56..64].copy_from_slice(&total_bits.to_be_bytes());
    let mut block = [0u8; CC_SHA1_BLOCK_BYTES];
    block.copy_from_slice(buf);
    sha1_compress(&mut c.h, &block);
    let out = unsafe { std::slice::from_raw_parts_mut(md, CC_SHA1_DIGEST_LENGTH) };
    for (i, word) in c.h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    1
}

/// Darwin `CCHmac`.
///
/// # Safety
/// Input key/data slices must be valid for their declared byte lengths and `mac_out` writable.
pub unsafe extern "C" fn cc_hmac(
    algorithm: u32,
    key: *const c_void,
    key_len: usize,
    data: *const c_void,
    data_len: usize,
    mac_out: *mut c_void,
) {
    // Darwin `CCHmacAlgorithm`: kCCHmacAlgSHA256 = 2.
    const K_CCHMAC_ALG_SHA256: u32 = 2;
    if algorithm != K_CCHMAC_ALG_SHA256 || mac_out.is_null() {
        return;
    }
    let key_bytes = if key_len > 0 && !key.is_null() {
        unsafe { std::slice::from_raw_parts(key.cast::<u8>(), key_len) }
    } else {
        &[]
    };
    let data_bytes = if data_len > 0 && !data.is_null() {
        unsafe { std::slice::from_raw_parts(data.cast::<u8>(), data_len) }
    } else {
        &[]
    };

    let mut k_pad = [0u8; CC_SHA256_BLOCK_BYTES];
    if key_bytes.len() > CC_SHA256_BLOCK_BYTES {
        let hashed = sha256_bytes(key_bytes);
        k_pad[..CC_SHA256_DIGEST_LENGTH].copy_from_slice(&hashed);
    } else {
        k_pad[..key_bytes.len()].copy_from_slice(key_bytes);
    }

    let mut i_key = [0u8; CC_SHA256_BLOCK_BYTES];
    let mut o_key = [0u8; CC_SHA256_BLOCK_BYTES];
    for i in 0..CC_SHA256_BLOCK_BYTES {
        i_key[i] = k_pad[i] ^ 0x36;
        o_key[i] = k_pad[i] ^ 0x5c;
    }

    let mut ctx = DarwinSha256Ctx {
        count: [0, 0],
        hash: [0; 8],
        wbuf: [0; 16],
    };
    let mut inner_hash = [0u8; CC_SHA256_DIGEST_LENGTH];
    // SAFETY: Stack buffers and caller slice.
    unsafe {
        cc_sha256_init(&raw mut ctx);
        cc_sha256_update(
            &raw mut ctx,
            i_key.as_ptr().cast(),
            CC_SHA256_BLOCK_BYTES as u32,
        );
        cc_sha256_update(
            &raw mut ctx,
            data_bytes.as_ptr().cast(),
            data_bytes.len() as u32,
        );
        cc_sha256_final(inner_hash.as_mut_ptr(), &raw mut ctx);

        cc_sha256_init(&raw mut ctx);
        cc_sha256_update(
            &raw mut ctx,
            o_key.as_ptr().cast(),
            CC_SHA256_BLOCK_BYTES as u32,
        );
        cc_sha256_update(
            &raw mut ctx,
            inner_hash.as_ptr().cast(),
            CC_SHA256_DIGEST_LENGTH as u32,
        );
        cc_sha256_final(mac_out.cast(), &raw mut ctx);
    }
}

/// Darwin `CCRandomGenerateBytes`.
///
/// # Safety
/// `bytes` must be writable for `count` bytes.
pub unsafe extern "C" fn cc_random_generate_bytes(bytes: *mut c_void, count: usize) -> c_int {
    if count == 0 {
        return K_CC_SUCCESS;
    }
    if bytes.is_null() {
        return K_CC_PARAM_ERROR;
    }
    let mut filled = 0usize;
    while filled < count {
        // SAFETY: `getrandom` fills caller buffer directly.
        let rc =
            unsafe { libc::getrandom(bytes.cast::<u8>().add(filled).cast(), count - filled, 0) };
        if rc < 0 {
            if std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
                continue;
            }
            return K_CC_UNIMPLEMENTED;
        }
        filled += rc as usize;
    }
    K_CC_SUCCESS
}
