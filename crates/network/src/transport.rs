//! Persistent, cancellation-safe framing. Each half has one owner. Raw read-ahead
//! stays raw until consumed, so encryption can start at an exact packet boundary.
use flate2::{Compression, Decompress, FlushDecompress, Status, write::ZlibEncoder};
use openssl::symm::{Cipher, Crypter, Mode};
use smolmc_protocol_777::{decode_varint, encode_varint};
use std::{
    io,
    ops::Deref,
    sync::{
        Arc,
        atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed},
    },
    time::Instant,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    sync::{OwnedSemaphorePermit, Semaphore},
};

pub const LOGIN_LIMIT: usize = 1024;
/// The vanilla inbound frame cap: netty `Varint21FrameDecoder` (21-bit
/// varint length, `Connection.java:517` createFrameDecoder for remote
/// connections) accepts frames up to 2^21 − 1 = 2,097,151 bytes. The cap
/// is enforced pre- AND post-decompression (`frame exceeds phase budget` /
/// `compressed packet exceeds budget` both compare against this limit), so
/// one constant mirrors vanilla at both points while the phase-budget
/// structure (LOGIN_LIMIT → CONTROL_LIMIT on entering the play phase) stays.
pub const CONTROL_LIMIT: usize = (1 << 21) - 1;
pub const OUTPUT_LIMIT: usize = 256 * 1024;
const READ_AHEAD: usize = 4096;
const MAX_RATIO: usize = 128;
pub const BATCH_PACKETS: usize = 64;
pub const BATCH_BYTES: usize = 16 * 1024;

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

const INBOUND_WORK_PER_SECOND: u32 = 8 * 1024 * 1024;
const CONNECTION_WORK_PER_SECOND: usize = 128 * 1024;
struct BudgetState {
    bytes: Arc<Semaphore>,
    capacity: usize,
    peak: AtomicUsize,
    epoch: Instant,
    traffic: AtomicU64,
    /// Per-second inbound work ceiling; [`INBOUND_WORK_PER_SECOND`] unless
    /// [`ByteBudget::set_inbound_work_per_second`] raised it.
    work: AtomicU32,
}
#[derive(Clone)]
pub struct ByteBudget(Arc<BudgetState>);
impl ByteBudget {
    pub fn new(bytes: usize) -> Self {
        Self(Arc::new(BudgetState {
            bytes: Arc::new(Semaphore::new(bytes)),
            capacity: bytes,
            peak: AtomicUsize::new(0),
            epoch: Instant::now(),
            traffic: AtomicU64::new(u64::from(INBOUND_WORK_PER_SECOND)),
            work: AtomicU32::new(INBOUND_WORK_PER_SECOND),
        }))
    }
    pub fn available(&self) -> usize {
        self.0.bytes.available_permits()
    }
    /// Raises this budget instance's per-second inbound work ceiling. The
    /// production default is [`INBOUND_WORK_PER_SECOND`]; a test harness
    /// client that legitimately receives an uncompressed 26.3 chunk resend
    /// (49 chunks ≈ 8.4 MB in one sub-second window on an idle machine)
    /// needs headroom above the default while keeping the unbounded-flood
    /// guard.
    pub fn set_inbound_work_per_second(&self, bytes: u32) {
        debug_assert!(bytes > 0 && bytes <= 64 * 1024 * 1024);
        let epoch = (self.0.epoch.elapsed().as_secs().min(u32::MAX as u64) as u32) as u64;
        self.0.work.store(bytes, Relaxed);
        self.0
            .traffic
            .store((epoch << 32) | u64::from(bytes), Relaxed);
    }
    pub fn peak_reserved(&self) -> usize {
        self.0.peak.load(Relaxed)
    }
    fn claim(&self, bytes: usize) -> io::Result<OwnedSemaphorePermit> {
        let bytes = u32::try_from(bytes).map_err(|_| invalid("byte budget overflow"))?;
        let permit = Arc::clone(&self.0.bytes)
            .try_acquire_many_owned(bytes)
            .map_err(|_| {
                io::Error::new(
                    io::ErrorKind::OutOfMemory,
                    "connection byte budget exhausted",
                )
            })?;
        self.0
            .peak
            .fetch_max(self.0.capacity - self.available(), Relaxed);
        Ok(permit)
    }
    /// Bound aggregate decrypt/decompression work without a mutex or a periodic
    /// task. Charged for wire bodies and additionally for decompressed output.
    fn charge_inbound(&self, bytes: usize) -> io::Result<()> {
        let epoch = (self.0.epoch.elapsed().as_secs().min(u32::MAX as u64) as u32) as u64;
        let mut old = self.0.traffic.load(Relaxed);
        loop {
            let remaining = if old >> 32 == epoch {
                old as u32
            } else {
                self.0.work.load(Relaxed)
            };
            if bytes > remaining as usize {
                return Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "global inbound work budget exceeded",
                ));
            }
            let new = (epoch << 32) | u64::from(remaining - bytes as u32);
            match self
                .0
                .traffic
                .compare_exchange_weak(old, new, Relaxed, Relaxed)
            {
                Ok(_) => return Ok(()),
                Err(actual) => old = actual,
            }
        }
    }
}

/// The allocation lease travels with the packet, including across async calls.
pub struct Packet {
    bytes: Vec<u8>,
    _lease: OwnedSemaphorePermit,
}
impl Deref for Packet {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.bytes
    }
}

/// FIPS-197 AES S-box (public-domain table; the mode semantics below are the
/// documented AES-128-CFB8 construction, verified bit-identical against the
/// OpenSSL `aes_128_cfb8` reference by `stream_cipher_matches_openssl_cfb8`).
/// Private and aarch64-gated: consumed only by the key expansion below, not
/// part of the public API and absent on other architectures.
#[cfg(all(target_arch = "aarch64", target_endian = "little"))]
const SBOX: [u8; 256] = [
    0x63, 0x7c, 0x77, 0x7b, 0xf2, 0x6b, 0x6f, 0xc5, 0x30, 0x01, 0x67, 0x2b, 0xfe, 0xd7, 0xab, 0x76,
    0xca, 0x82, 0xc9, 0x7d, 0xfa, 0x59, 0x47, 0xf0, 0xad, 0xd4, 0xa2, 0xaf, 0x9c, 0xa4, 0x72, 0xc0,
    0xb7, 0xfd, 0x93, 0x26, 0x36, 0x3f, 0xf7, 0xcc, 0x34, 0xa5, 0xe5, 0xf1, 0x71, 0xd8, 0x31, 0x15,
    0x04, 0xc7, 0x23, 0xc3, 0x18, 0x96, 0x05, 0x9a, 0x07, 0x12, 0x80, 0xe2, 0xeb, 0x27, 0xb2, 0x75,
    0x09, 0x83, 0x2c, 0x1a, 0x1b, 0x6e, 0x5a, 0xa0, 0x52, 0x3b, 0xd6, 0xb3, 0x29, 0xe3, 0x2f, 0x84,
    0x53, 0xd1, 0x00, 0xed, 0x20, 0xfc, 0xb1, 0x5b, 0x6a, 0xcb, 0xbe, 0x39, 0x4a, 0x4c, 0x58, 0xcf,
    0xd0, 0xef, 0xaa, 0xfb, 0x43, 0x4d, 0x33, 0x85, 0x45, 0xf9, 0x02, 0x7f, 0x50, 0x3c, 0x9f, 0xa8,
    0x51, 0xa3, 0x40, 0x8f, 0x92, 0x9d, 0x38, 0xf5, 0xbc, 0xb6, 0xda, 0x21, 0x10, 0xff, 0xf3, 0xd2,
    0xcd, 0x0c, 0x13, 0xec, 0x5f, 0x97, 0x44, 0x17, 0xc4, 0xa7, 0x7e, 0x3d, 0x64, 0x5d, 0x19, 0x73,
    0x60, 0x81, 0x4f, 0xdc, 0x22, 0x2a, 0x90, 0x88, 0x46, 0xee, 0xb8, 0x14, 0xde, 0x5e, 0x0b, 0xdb,
    0xe0, 0x32, 0x3a, 0x0a, 0x49, 0x06, 0x24, 0x5c, 0xc2, 0xd3, 0xac, 0x62, 0x91, 0x95, 0xe4, 0x79,
    0xe7, 0xc8, 0x37, 0x6d, 0x8d, 0xd5, 0x4e, 0xa9, 0x6c, 0x56, 0xf4, 0xea, 0x65, 0x7a, 0xae, 0x08,
    0xba, 0x78, 0x25, 0x2e, 0x1c, 0xa6, 0xb4, 0xc6, 0xe8, 0xdd, 0x74, 0x1f, 0x4b, 0xbd, 0x8b, 0x8a,
    0x70, 0x3e, 0xb5, 0x66, 0x48, 0x03, 0xf6, 0x0e, 0x61, 0x35, 0x57, 0xb9, 0x86, 0xc1, 0x1d, 0x9e,
    0xe1, 0xf8, 0x98, 0x11, 0x69, 0xd9, 0x8e, 0x94, 0x9b, 0x1e, 0x87, 0xe9, 0xce, 0x55, 0x28, 0xdf,
    0x8c, 0xa1, 0x89, 0x0d, 0xbf, 0xe6, 0x42, 0x68, 0x41, 0x99, 0x2d, 0x0f, 0xb0, 0x54, 0xbb, 0x16,
];

/// FIPS-197 AES-128 key expansion: 44 words grouped into 11 round-key blocks.
/// Gated to the little-endian aarch64 targets that consume it, so the symbol is
/// not dead code (and does not trip `-D warnings`) on other architectures.
#[cfg(all(target_arch = "aarch64", target_endian = "little"))]
fn expand_aes128(key: &[u8; 16]) -> [u32; 44] {
    let mut w = [0u32; 44];
    for i in 0..4 {
        w[i] = u32::from_be_bytes(key[4 * i..4 * i + 4].try_into().unwrap());
    }
    let mut rcon = 0x01u32;
    for i in 4..44 {
        let mut t = w[i - 1];
        if i % 4 == 0 {
            t = ((SBOX[((t >> 16) & 0xff) as usize] as u32) << 24)
                | ((SBOX[((t >> 8) & 0xff) as usize] as u32) << 16)
                | ((SBOX[(t & 0xff) as usize] as u32) << 8)
                | (SBOX[(t >> 24) as usize] as u32);
            t ^= rcon << 24;
            // Rcon doubles in GF(2^8) mod 0x11B.
            rcon = if rcon & 0x80 == 0 {
                rcon << 1
            } else {
                (rcon << 1) ^ 0x1b
            };
        }
        w[i] = w[i - 4] ^ t;
    }
    w
}

/// One AES-128 block encryption, in place. `rk` is the expanded key schedule
/// from [`expand_aes128`]. ARMv8 crypto intrinsics (stable `aarch64_neon_crypto`
/// since 1.72). Empirically established on this toolchain (uniform- and
/// non-uniform-vector probes, byte-exact against an independent Python model):
/// `vaeseq_u8(x, k)` computes `SubBytes(ShiftRows(x ⊕ k))` — AddRoundKey
/// FIRST, then ShiftRows, then SubBytes; it does NOT include MixColumns.
/// `vaesmcq_u8` is plain MixColumns. The bit-identical-to-OpenSSL/FIPS-197 C.1
/// chain (matching `aesv8-armx.pl` `gen_block`) is therefore:
/// `s = pt; 9× { s = AESMC(AESE(s, rk[r])) }; s = AESE(s, rk[9]); s ⊕= rk[10]`.
/// Pinned by `aes128_matches_fips197_kat` and the OpenSSL-equivalence fuzz.
#[cfg(all(target_arch = "aarch64", target_endian = "little"))]
type Vec16 = core::arch::aarch64::uint8x16_t;
/// Load the 11 AES-128 round keys as byte-order-corrected NEON vectors.
/// Round-key words are big-endian u32 values (FIPS-197) stored little-endian in
/// memory, so `vld1q_u8` reads each word's bytes reversed; `vrev32q_u8` restores
/// the natural AES byte order the AESE/AESMC state lanes expect (the state
/// itself is loaded from natural bytes, so only the key schedule is reversed).
/// Shared by the production CFB8 path and the FIPS-197 KAT so the KAT pins the
/// exact key-ordering the shipped chain uses. Baseline NEON only (no `aes`
/// target feature needed for load/byte-reverse).
#[cfg(all(target_arch = "aarch64", target_endian = "little"))]
#[inline]
fn aes128_round_keys(rk: &[u32; 44]) -> [Vec16; 11] {
    use core::arch::aarch64::*;
    let base = rk.as_ptr().cast::<u8>();
    // SAFETY: `rk` is a 44-word (176-byte) schedule; `base.add(16 * r)` for
    // `r in 0..=10` stays in bounds. `vld1q_u8`/`vrev32q_u8` are pure register
    // intrinsics.
    std::array::from_fn(|r| unsafe { vrev32q_u8(vld1q_u8(base.add(16 * r))) })
}
/// One AES-128 block encryption of state `s` under the 11 precomputed round-key
/// vectors. This is the single source of truth for the block chain, shared by
/// the production [`cfb8_fast`] path and `aes128_matches_fips197_kat`, so the
/// KAT pins the shipped chain rather than a mirror. `vaeseq_u8(x, k)` computes
/// `SubBytes(ShiftRows(x ⊕ k))` (AddRoundKey first; no MixColumns); `vaesmcq_u8`
/// is MixColumns. Chain (matching OpenSSL `aesv8-armx.pl` `gen_block`):
/// `9× { s = AESMC(AESE(s, rk[r])) }; s = AESE(s, rk[9]); s ⊕= rk[10]`.
#[cfg(all(target_arch = "aarch64", target_endian = "little"))]
#[target_feature(enable = "aes")]
#[inline]
unsafe fn aes128_encrypt_block(s: Vec16, rk: &[Vec16; 11]) -> Vec16 {
    // SAFETY: callers carry the matching `#[target_feature(enable = "aes")]`
    // (`cfb8_fast`, the KAT). Under that target feature the `aes` intrinsics
    // below have their safety requirement satisfied without an inner `unsafe`
    // block (edition 2024); all operations are pure register intrinsics.
    // Constant indices into the loop-invariant round-key array let LLVM keep all
    // 11 keys register-resident across the caller's per-byte CFB loop (no loop,
    // no reload), matching the hand-unrolled schedule exactly.
    use core::arch::aarch64::*;
    let mut blk = s;
    // Rounds 1..9: AESE (ARK+SR+SB) then AESMC (MixColumns), keys rk[0..8].
    blk = vaeseq_u8(blk, rk[0]);
    blk = vaesmcq_u8(blk);
    blk = vaeseq_u8(blk, rk[1]);
    blk = vaesmcq_u8(blk);
    blk = vaeseq_u8(blk, rk[2]);
    blk = vaesmcq_u8(blk);
    blk = vaeseq_u8(blk, rk[3]);
    blk = vaesmcq_u8(blk);
    blk = vaeseq_u8(blk, rk[4]);
    blk = vaesmcq_u8(blk);
    blk = vaeseq_u8(blk, rk[5]);
    blk = vaesmcq_u8(blk);
    blk = vaeseq_u8(blk, rk[6]);
    blk = vaesmcq_u8(blk);
    blk = vaeseq_u8(blk, rk[7]);
    blk = vaesmcq_u8(blk);
    blk = vaeseq_u8(blk, rk[8]);
    blk = vaesmcq_u8(blk);
    // Round 10: AESE with rk[9], no MixColumns, then final AddRoundKey rk[10].
    blk = vaeseq_u8(blk, rk[9]);
    veorq_u8(blk, rk[10])
}

/// AES-128-CFB8 with the 16-byte feedback register carried across calls.
/// Encryption feeds the OUTPUT byte back (standard CFB); decryption feeds the
/// INPUT byte back (the received ciphertext), matching OpenSSL `aes_128_cfb8`
/// in both modes — verified bit-identical by the fuzz test below.
#[cfg(all(target_arch = "aarch64", target_endian = "little"))]
#[target_feature(enable = "aes")]
unsafe fn cfb8_fast(
    input: &[u8],
    output: &mut [u8],
    register: &mut [u8; 16],
    rk: &[u32; 44],
    encrypt: bool,
) {
    // SAFETY: the caller (`StreamCipher::apply`) only reaches this path when the
    // ARMv8 `aes` feature was detected at runtime and this function is declared
    // with the matching `#[target_feature(enable = "aes")]`. `rk` is a
    // 44-word (176-byte) schedule; `output` is guaranteed at least `input.len()`
    // bytes by the caller's `debug_assert!` and the frame-size preconditions at
    // every call site, so the `get_unchecked_mut` write is in bounds. All
    // operations are pure register NEON/crypto intrinsics plus that write.
    unsafe {
        use core::arch::aarch64::*;
        // Load the byte-order-corrected round keys ONCE, hoisted out of the
        // per-byte loop. CFB8 is inherently serial (one AES block per plaintext
        // byte); keeping the schedule register-resident avoids reloading and
        // re-reversing 11 words every byte. The block chain below is the shared
        // [`aes128_encrypt_block`] that the FIPS-197 KAT pins.
        let keys = aes128_round_keys(rk);
        let mut k = vld1q_u8(register.as_ptr());
        for (i, &b) in input.iter().enumerate() {
            let blk = aes128_encrypt_block(k, &keys);
            let o = b ^ vgetq_lane_u8(blk, 0);
            *output.get_unchecked_mut(i) = o;
            let fb = if encrypt { o } else { b };
            // register = register[1..16] ++ fb
            k = vextq_u8(k, vdupq_n_u8(fb), 1);
        }
        vst1q_u8(register.as_mut_ptr(), k);
    }
}

struct StreamCipher {
    // `register` and `encrypt` exist solely for the ARMv8 fast path
    // (`cfb8_fast`, reached only from the aarch64-only arm of `apply`), so
    // they are cfg-gated exactly like `keys`; on other architectures they
    // would be write-only dead fields.
    #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
    register: [u8; 16],
    #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
    keys: Option<[u32; 44]>,
    #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
    encrypt: bool,
    crypter: Crypter,
}
impl StreamCipher {
    fn new(key: &[u8; 16], mode: Mode) -> io::Result<Self> {
        let mut cipher = Crypter::new(Cipher::aes_128_cfb8(), mode, key, Some(key))
            .map_err(|_| invalid("cannot initialize stream cipher"))?;
        cipher.pad(false);
        Ok(Self {
            #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
            register: *key,
            #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
            keys: std::arch::is_aarch64_feature_detected!("aes").then(|| expand_aes128(key)),
            #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
            encrypt: matches!(mode, Mode::Encrypt),
            crypter: cipher,
        })
    }
    /// OpenSSL-only construction for the equivalence fuzz (test builds only).
    #[cfg(test)]
    fn openssl_only(key: &[u8; 16], mode: Mode) -> Self {
        let mut cipher = Crypter::new(Cipher::aes_128_cfb8(), mode, key, Some(key)).unwrap();
        cipher.pad(false);
        Self {
            #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
            register: *key,
            #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
            keys: None,
            #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
            encrypt: matches!(mode, Mode::Encrypt),
            crypter: cipher,
        }
    }
    fn apply(&mut self, input: &[u8], output: &mut [u8]) -> io::Result<usize> {
        debug_assert!(output.len() >= input.len());
        #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
        if let Some(rk) = self.keys.as_ref() {
            // SAFETY: `keys` is `Some` only when the ARMv8 `aes` feature was
            // detected at runtime, and `cfb8_fast` is declared with the
            // matching `target_feature`. `rk` is borrowed (not copied) so the
            // 176-byte key schedule is not cloned on every call.
            unsafe {
                cfb8_fast(input, output, &mut self.register, rk, self.encrypt);
            };
            return Ok(input.len());
        }
        let used = self
            .crypter
            .update(input, output)
            .map_err(|_| invalid("stream cipher error"))?;
        if used != input.len() {
            return Err(invalid("unexpected cipher output size"));
        }
        Ok(used)
    }
}

pub struct Inbound<R> {
    io: R,
    raw: Box<[u8; READ_AHEAD]>,
    start: usize,
    end: usize,
    prefix: [u8; 3],
    prefix_used: usize,
    body: Option<Packet>,
    received: usize,
    expected: usize,
    cipher: Option<StreamCipher>,
    compression: Option<usize>,
    limit: usize,
    ratio_limit: usize,
    budget: ByteBudget,
    work_window: Instant,
    work_bytes: usize,
    work_limit: usize,
}

impl<R: AsyncRead + Unpin> Inbound<R> {
    pub fn new(io: R, budget: ByteBudget) -> Self {
        Self {
            io,
            raw: Box::new([0; READ_AHEAD]),
            start: 0,
            end: 0,
            prefix: [0; 3],
            prefix_used: 0,
            body: None,
            received: 0,
            expected: 0,
            cipher: None,
            compression: None,
            limit: LOGIN_LIMIT,
            ratio_limit: MAX_RATIO,
            budget,
            work_window: Instant::now(),
            work_bytes: 0,
            work_limit: CONNECTION_WORK_PER_SECOND,
        }
    }
    pub fn set_limit(&mut self, limit: usize) -> io::Result<()> {
        if self.body.is_some() || self.prefix_used != 0 || !(1..=CONTROL_LIMIT).contains(&limit) {
            return Err(invalid("invalid frame limit transition"));
        }
        self.limit = limit;
        Ok(())
    }
    /// Client-side receiver for bounded server chunk packets. Server sessions never
    /// select this policy: their set_limit remains capped at CONTROL_LIMIT and 128x.
    /// Exact-stream, byte reservations and work budgets remain enforced.
    pub fn receive_server_packets(&mut self) -> io::Result<()> {
        if self.body.is_some() || self.prefix_used != 0 {
            return Err(invalid("invalid client receive transition"));
        }
        self.limit = OUTPUT_LIMIT;
        self.ratio_limit = 1024;
        Ok(())
    }
    /// Receiver policy for trusted library users (e.g. client-side test probes
    /// receive terrain). Deployed server sessions retain the 128 KiB/s default.
    /// The ceiling is 64 MiB/s: a harness client must be able to receive an
    /// uncompressed 26.3 chunk resend (~8.4 MB for 49 chunks) inside one work
    /// window even on an idle machine.
    pub fn set_work_limit(&mut self, bytes: usize) -> io::Result<()> {
        if bytes == 0 || bytes > 64 * 1024 * 1024 {
            return Err(invalid("invalid connection work limit"));
        }
        self.work_limit = bytes;
        Ok(())
    }
    pub fn enable_encryption(&mut self, key: &[u8; 16]) -> io::Result<()> {
        if self.cipher.is_some() || self.body.is_some() || self.prefix_used != 0 {
            return Err(invalid("invalid encryption transition"));
        }
        self.cipher = Some(StreamCipher::new(key, Mode::Decrypt)?);
        Ok(())
    }
    pub fn enable_compression(&mut self, threshold: usize) -> io::Result<()> {
        if self.compression.is_some() || self.body.is_some() || self.prefix_used != 0 {
            return Err(invalid("invalid compression transition"));
        }
        self.compression = Some(threshold);
        Ok(())
    }
    async fn fill(&mut self) -> io::Result<()> {
        if self.start == self.end {
            let count = self.io.read(&mut self.raw[..]).await?;
            if count == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            self.start = 0;
            self.end = count;
        }
        Ok(())
    }
    fn charge_work(&mut self, bytes: usize) -> io::Result<()> {
        if self.work_window.elapsed().as_secs() >= 1 {
            self.work_window = Instant::now();
            self.work_bytes = 0;
        }
        if bytes > self.work_limit.saturating_sub(self.work_bytes) {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "connection inbound work budget exceeded",
            ));
        }
        self.work_bytes += bytes;
        self.budget.charge_inbound(bytes)
    }
    /// Safe to cancel and resume: prefix, partial body and cipher positions are
    /// committed inside this object, never in a discarded read_exact future.
    pub async fn read_packet(&mut self) -> io::Result<Packet> {
        while self.body.is_none() {
            self.fill().await?;
            let raw = self.raw[self.start];
            let mut byte = raw;
            if let Some(cipher) = &mut self.cipher {
                let mut clear = [0; 17];
                cipher.apply(&[raw], &mut clear)?;
                byte = clear[0];
            }
            self.start += 1;
            if self.prefix_used == 3 {
                return Err(invalid("frame prefix exceeds 21 bits"));
            }
            self.prefix[self.prefix_used] = byte;
            self.prefix_used += 1;
            if byte & 0x80 != 0 {
                if self.prefix_used == 3 {
                    return Err(invalid("frame prefix exceeds 21 bits"));
                }
                continue;
            }
            let (length, _) = decode_varint(&self.prefix[..self.prefix_used])
                .map_err(|_| invalid("bad frame length"))?;
            if length <= 0 || length as usize > self.limit {
                return Err(invalid("frame exceeds phase budget"));
            }
            let length = length as usize;
            self.charge_work(length)?;
            let lease = self.budget.claim(length + 16)?;
            self.body = Some(Packet {
                bytes: vec![0; length + 16],
                _lease: lease,
            });
            self.expected = length;
            self.received = 0;
        }
        let mut work_since_yield = 0;
        while self.received < self.expected {
            self.fill().await?;
            let count = (self.end - self.start).min(self.expected - self.received);
            let input = &self.raw[self.start..self.start + count];
            let body = &mut self.body.as_mut().expect("body initialized").bytes;
            if let Some(cipher) = &mut self.cipher {
                cipher.apply(input, &mut body[self.received..self.received + count + 16])?;
            } else {
                body[self.received..self.received + count].copy_from_slice(input);
            }
            self.start += count;
            self.received += count;
            work_since_yield += count;
            if work_since_yield >= 8192 {
                work_since_yield = 0;
                tokio::task::yield_now().await;
            }
        }
        let mut packet = self.body.take().expect("complete packet");
        packet.bytes.truncate(self.expected);
        self.prefix_used = 0;
        self.received = 0;
        self.expected = 0;
        let Some(threshold) = self.compression else {
            return Ok(packet);
        };
        let (decoded, used) =
            decode_varint(&packet).map_err(|_| invalid("bad compression length"))?;
        if decoded == 0 {
            if packet.len() - used >= threshold {
                return Err(invalid("uncompressed packet above threshold"));
            }
            packet.bytes.drain(..used);
            return Ok(packet);
        }
        let decoded =
            usize::try_from(decoded).map_err(|_| invalid("negative decompressed size"))?;
        let compressed = &packet[used..];
        if decoded < threshold
            || decoded > self.limit
            || decoded > compressed.len().saturating_mul(self.ratio_limit)
        {
            return Err(invalid("compressed packet exceeds budget"));
        }
        let lease = self.budget.claim(decoded + 1)?;
        self.charge_work(decoded)?;
        let mut output = vec![0; decoded + 1]; // one extra byte detects a false declared length
        let mut decoder = Decompress::new(true);
        let status = decoder
            .decompress(compressed, &mut output, FlushDecompress::Finish)
            .map_err(|_| invalid("invalid zlib stream"))?;
        if status != Status::StreamEnd
            || decoder.total_out() as usize != decoded
            || decoder.total_in() as usize != compressed.len()
        {
            return Err(invalid("zlib length mismatch or trailing bytes"));
        }
        output.truncate(decoded);
        Ok(Packet {
            bytes: output,
            _lease: lease,
        })
    }
}

pub struct Outbound<W> {
    io: W,
    pending: Option<Packet>,
    cursor: usize,
    cipher: Option<StreamCipher>,
    compression: Option<usize>,
    budget: ByteBudget,
}

impl<W: AsyncWrite + Unpin> Outbound<W> {
    pub fn new(io: W, budget: ByteBudget) -> Self {
        Self {
            io,
            pending: None,
            cursor: 0,
            cipher: None,
            compression: None,
            budget,
        }
    }
    pub fn enable_encryption(&mut self, key: &[u8; 16]) -> io::Result<()> {
        if self.pending.is_some() || self.cipher.is_some() {
            return Err(invalid("invalid write encryption transition"));
        }
        self.cipher = Some(StreamCipher::new(key, Mode::Encrypt)?);
        Ok(())
    }
    pub fn enable_compression(&mut self, threshold: usize) -> io::Result<()> {
        if self.pending.is_some() || self.compression.is_some() {
            return Err(invalid("invalid write compression transition"));
        }
        self.compression = Some(threshold);
        Ok(())
    }
    /// Exactly one bounded pending frame. Re-queueing a partially written frame
    /// is rejected; flush resumes its saved cursor without re-encrypting bytes.
    pub fn queue(&mut self, payload: &[u8]) -> io::Result<()> {
        use std::io::Write;
        if self.pending.is_some() {
            return Err(invalid("write already pending"));
        }
        if payload.is_empty() || payload.len() > OUTPUT_LIMIT {
            return Err(invalid("outbound packet exceeds budget"));
        }
        // Reserve scratch + framed + encrypted worst-case space before allocation.
        let lease = self.budget.claim(payload.len() * 3 + 256)?;
        let mut inner = Vec::new();
        if let Some(threshold) = self.compression {
            if payload.len() >= threshold {
                encode_varint(payload.len() as i32, &mut inner);
                let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
                encoder.write_all(payload)?;
                inner.extend_from_slice(&encoder.finish()?);
            } else {
                inner.push(0);
                inner.extend_from_slice(payload);
            }
        } else {
            inner.extend_from_slice(payload);
        }
        let mut framed = Vec::with_capacity(inner.len() + 3);
        encode_varint(inner.len() as i32, &mut framed);
        framed.extend_from_slice(&inner);
        if let Some(cipher) = &mut self.cipher {
            let mut encrypted = vec![0; framed.len() + 16];
            let used = cipher.apply(&framed, &mut encrypted)?;
            encrypted.truncate(used);
            framed = encrypted;
        }
        self.pending = Some(Packet {
            bytes: framed,
            _lease: lease,
        });
        self.cursor = 0;
        Ok(())
    }
    /// Independent Minecraft frames in one bounded pending write. Compression is
    /// still per packet; the connection's cipher advances once over the same byte
    /// stream. A cancelled flush resumes its cursor without framing/encrypting twice.
    pub fn queue_batch(&mut self, packets: &[Vec<u8>]) -> io::Result<()> {
        use std::io::Write;
        if self.pending.is_some() {
            return Err(invalid("write already pending"));
        }
        if packets.is_empty() || packets.len() > BATCH_PACKETS {
            return Err(invalid("invalid packet batch count"));
        }
        let mut total = 0usize;
        for packet in packets {
            if packet.is_empty() || packet.len() > BATCH_BYTES {
                return Err(invalid("invalid batched packet size"));
            }
            total = total
                .checked_add(packet.len())
                .ok_or_else(|| invalid("batch size overflow"))?;
        }
        if total > BATCH_BYTES {
            return Err(invalid("packet batch exceeds byte bound"));
        }
        let lease = self.budget.claim(total * 3 + packets.len() * 256)?;
        let mut framed = Vec::with_capacity(total + packets.len() * 6);
        for packet in packets {
            if let Some(threshold) = self.compression {
                if packet.len() >= threshold {
                    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
                    encoder.write_all(packet)?;
                    let compressed = encoder.finish()?;
                    let header = (32 - (packet.len() as u32).leading_zeros()).div_ceil(7) as usize;
                    encode_varint((header + compressed.len()) as i32, &mut framed);
                    encode_varint(packet.len() as i32, &mut framed);
                    framed.extend_from_slice(&compressed);
                } else {
                    encode_varint((packet.len() + 1) as i32, &mut framed);
                    framed.push(0);
                    framed.extend_from_slice(packet);
                }
            } else {
                encode_varint(packet.len() as i32, &mut framed);
                framed.extend_from_slice(packet);
            }
        }
        if let Some(cipher) = &mut self.cipher {
            let mut encrypted = vec![0; framed.len() + 16];
            let used = cipher.apply(&framed, &mut encrypted)?;
            encrypted.truncate(used);
            framed = encrypted;
        }
        self.pending = Some(Packet {
            bytes: framed,
            _lease: lease,
        });
        self.cursor = 0;
        Ok(())
    }
    pub async fn send_batch(&mut self, packets: &[Vec<u8>]) -> io::Result<()> {
        self.queue_batch(packets)?;
        self.flush().await
    }
    pub async fn flush(&mut self) -> io::Result<()> {
        if let Some(packet) = &self.pending {
            while self.cursor < packet.len() {
                let written = self.io.write(&packet[self.cursor..]).await?;
                if written == 0 {
                    return Err(io::ErrorKind::WriteZero.into());
                }
                self.cursor += written;
            }
        }
        self.pending = None;
        self.cursor = 0;
        Ok(())
    }
    pub async fn send(&mut self, packet: &[u8]) -> io::Result<()> {
        self.queue(packet)?;
        self.flush().await
    }
    pub async fn shutdown(&mut self) -> io::Result<()> {
        self.flush().await?;
        self.io.shutdown().await
    }
}

pub type TcpInbound = Inbound<tokio::net::tcp::OwnedReadHalf>;
impl TcpInbound {
    /// The remote address of the underlying socket.
    pub fn peer_addr(&self) -> io::Result<std::net::SocketAddr> {
        self.io.peer_addr()
    }
}
pub type TcpOutbound = Outbound<tokio::net::tcp::OwnedWriteHalf>;
pub struct Connection {
    pub inbound: TcpInbound,
    pub outbound: TcpOutbound,
    /// The view distance from the client's last configuration-phase
    /// `ClientInformation` (`ServerPlayer.requestedViewDistance`, 2 until
    /// one arrives).
    pub requested_view_distance: i8,
}
impl Connection {
    pub fn new(socket: tokio::net::TcpStream, budget: ByteBudget) -> Self {
        let (read, write) = socket.into_split();
        Self {
            inbound: Inbound::new(read, budget.clone()),
            outbound: Outbound::new(write, budget),
            requested_view_distance: 2,
        }
    }
    pub fn enable_encryption(&mut self, key: &[u8; 16]) -> io::Result<()> {
        self.inbound.enable_encryption(key)?;
        self.outbound.enable_encryption(key)
    }
    pub fn enable_compression(&mut self, threshold: usize) -> io::Result<()> {
        self.inbound.enable_compression(threshold)?;
        self.outbound.enable_compression(threshold)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tokio::{io::duplex, time::timeout};

    /// FIPS-197 C.1 AES-128 known-answer vector, run through the SAME
    /// [`aes128_round_keys`] + [`aes128_encrypt_block`] helpers the production
    /// [`cfb8_fast`] path uses, so this KAT pins the shipped chain and key
    /// ordering rather than a mirror. Skipped (not SIGILL) where the ARMv8
    /// crypto extension is absent.
    #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
    #[test]
    fn aes128_matches_fips197_kat() {
        if !std::arch::is_aarch64_feature_detected!("aes") {
            eprintln!("skipping FIPS-197 KAT: ARMv8 aes extension not available");
            return;
        }
        let key: [u8; 16] = [
            0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d,
            0x0e, 0x0f,
        ];
        let sched = expand_aes128(&key);
        let mut block: [u8; 16] = [
            0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd,
            0xee, 0xff,
        ];
        unsafe {
            let keys = aes128_round_keys(&sched);
            let state = core::arch::aarch64::vld1q_u8(block.as_ptr());
            let out = aes128_encrypt_block(state, &keys);
            core::arch::aarch64::vst1q_u8(block.as_mut_ptr(), out);
        }
        assert_eq!(
            block,
            [
                0x69, 0xc4, 0xe0, 0xd8, 0x6a, 0x7b, 0x04, 0x30, 0xd8, 0xcd, 0xb7, 0x80, 0x70, 0xb4,
                0xc5, 0x5a
            ],
            "AES-128 block encryption diverged from FIPS-197 C.1"
        );
    }

    /// Bit-equivalence of the ARMv8 fast path against the OpenSSL
    /// `aes_128_cfb8` reference (the wire standard): random keys, random
    /// lengths, both modes, single-call and split-chunk continuity, and a
    /// cross-mode round trip. Deterministic PRNG, no flake.
    #[test]
    fn stream_cipher_matches_openssl_cfb8() {
        let mut seed = 0x5dee_ce66_d1b3_2717u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 32) as u8
        };
        for case in 0..2_000 {
            let key: [u8; 16] = core::array::from_fn(|_| next());
            // Length schedule: mostly small/medium for broad coverage, plus a
            // few production-magnitude sizes (>= BATCH_BYTES) so register carry
            // over long streams is pinned, not just sub-300-byte cases.
            let n = match case {
                1_990 => 1_024,
                1_991 => 16 * 1_024, // BATCH_BYTES
                1_992 => 64 * 1_024,
                _ => (case % 300) as usize,
            };
            let input: Vec<u8> = (0..n).map(|_| next()).collect();
            for (mode, mname) in [(Mode::Encrypt, "enc"), (Mode::Decrypt, "dec")] {
                let mut fast = StreamCipher::new(&key, mode).unwrap();
                // On aarch64 with the crypto extension present the fast path MUST
                // be active, or this equivalence check would compare OpenSSL
                // against OpenSSL (vacuous). This makes the claim non-vacuous on
                // every host that can actually run it.
                #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
                if std::arch::is_aarch64_feature_detected!("aes") {
                    assert!(
                        fast.keys.is_some(),
                        "case {case} mode {mname}: ARMv8 aes detected but fast path inactive"
                    );
                }
                let mut reference = StreamCipher::openssl_only(&key, mode);
                let mut a = vec![0u8; n + 16];
                let mut b = vec![0u8; n + 16];
                let ua = fast.apply(&input, &mut a).unwrap();
                let ub = reference.apply(&input, &mut b).unwrap();
                assert_eq!(ua, ub, "case {case} mode {mname}: used length");
                assert_eq!(&a[..ua], &b[..ub], "case {case} mode {mname}: single call");
                // Split-chunk continuity: the register must carry across calls
                // exactly like one call over the concatenation.
                if n > 1 {
                    let mut fast2 = StreamCipher::new(&key, mode).unwrap();
                    let mut c = vec![0u8; n + 16];
                    let mut off = 0;
                    while off < n {
                        let end = (off + 1 + n / 3).min(n);
                        let u = fast2.apply(&input[off..end], &mut c[off..]).unwrap();
                        assert_eq!(u, end - off);
                        off = end;
                    }
                    assert_eq!(&c[..n], &b[..n], "case {case} mode {mname}: split chunks");
                }
            }
        }
        // Cross-mode round trip: fast-encrypt then reference-decrypt.
        let key = [7u8; 16];
        let input: Vec<u8> = (0..512u32).map(|i| (i * 31) as u8).collect();
        let mut enc = StreamCipher::new(&key, Mode::Encrypt).unwrap();
        let mut cipher = vec![0u8; input.len()];
        enc.apply(&input, &mut cipher).unwrap();
        let mut dec = StreamCipher::openssl_only(&key, Mode::Decrypt);
        let mut plain = vec![0u8; input.len()];
        dec.apply(&cipher, &mut plain).unwrap();
        assert_eq!(plain, input, "fast encrypt / openssl decrypt round trip");
    }

    #[tokio::test]
    async fn one_peer_cannot_spend_the_global_inbound_allowance() {
        let budget = ByteBudget::new(1024 * 1024);
        let (mut attacker, stream) = duplex(256 * 1024);
        let mut inbound = Inbound::new(stream, budget.clone());
        inbound.set_limit(CONTROL_LIMIT).unwrap();
        // Probe frames at the historical 64 KiB size: two consume exactly the
        // 128 KiB/s connection work allowance, the third must be refused.
        // (CONTROL_LIMIT itself is the 2^21−1 vanilla frame cap; a single
        // frame at that size would exceed the per-second work budget by
        // design, which is a different assertion.)
        const PROBE: usize = 64 * 1024;
        let mut frame = Vec::new();
        encode_varint(PROBE as i32, &mut frame);
        frame.extend_from_slice(&vec![42; PROBE]);
        for _ in 0..3 {
            attacker.write_all(&frame).await.unwrap();
        }
        drop(inbound.read_packet().await.unwrap());
        drop(inbound.read_packet().await.unwrap());
        assert_eq!(
            inbound.read_packet().await.err().unwrap().kind(),
            io::ErrorKind::WouldBlock
        );
        assert_eq!(
            budget.0.traffic.load(Relaxed) as u32,
            INBOUND_WORK_PER_SECOND - CONNECTION_WORK_PER_SECOND as u32
        );
        let (mut healthy, stream) = duplex(64);
        let mut other = Inbound::new(stream, budget.clone());
        healthy.write_all(&[1, 0]).await.unwrap();
        assert_eq!(&*other.read_packet().await.unwrap(), &[0]);
        inbound.work_window = Instant::now() - std::time::Duration::from_secs(1);
        inbound.charge_work(1).unwrap(); // allowance renews without a worker/timer
        drop(inbound);
        drop(other);
        assert_eq!(budget.available(), 1024 * 1024);
    }

    #[tokio::test]
    async fn partial_header_and_body_survive_cancellation() {
        for split in [1, 2, 7, 2900] {
            let budget = ByteBudget::new(1024 * 1024);
            let (mut sender, receiver) = duplex(4096);
            let mut input = Inbound::new(receiver, budget.clone());
            input.set_limit(CONTROL_LIMIT).unwrap();
            let body = vec![42; 3000];
            let bytes = smolmc_protocol_777::frame(&body).unwrap();
            sender.write_all(&bytes[..split]).await.unwrap();
            assert!(
                timeout(Duration::from_millis(2), input.read_packet())
                    .await
                    .is_err()
            );
            sender.write_all(&bytes[split..]).await.unwrap();
            let packet = input.read_packet().await.unwrap();
            assert_eq!(&*packet, &body);
            drop(packet);
            drop(input);
            assert_eq!(budget.available(), 1024 * 1024);
        }
    }

    #[tokio::test]
    async fn partial_write_survives_cancellation_without_reencoding() {
        let budget = ByteBudget::new(1024 * 1024);
        let (sender, mut receiver) = duplex(1);
        let mut output = Outbound::new(sender, budget.clone());
        let payload = vec![17; 300];
        output.queue(&payload).unwrap();
        assert!(
            timeout(Duration::from_millis(2), output.flush())
                .await
                .is_err()
        );
        assert!(output.queue(&payload).is_err());
        let expected = smolmc_protocol_777::frame(&payload).unwrap();
        let count = expected.len();
        let task = tokio::spawn(async move {
            let mut got = vec![0; count];
            receiver.read_exact(&mut got).await.unwrap();
            got
        });
        output.flush().await.unwrap();
        assert_eq!(task.await.unwrap(), expected);
        assert_eq!(budget.available(), 1024 * 1024);
    }

    #[tokio::test]
    async fn encrypted_read_ahead_starts_at_exact_boundary() {
        let budget = ByteBudget::new(1024 * 1024);
        let (mut sender, receiver) = duplex(4096);
        let key = [13; 16];
        let next = smolmc_protocol_777::frame(&[1, 2, 3, 4]).unwrap();
        let encrypted =
            openssl::symm::encrypt(Cipher::aes_128_cfb8(), &key, Some(&key), &next).unwrap();
        sender
            .write_all(&[vec![1, 0], encrypted].concat())
            .await
            .unwrap();
        let mut input = Inbound::new(receiver, budget);
        assert_eq!(&*input.read_packet().await.unwrap(), &[0]);
        input.enable_encryption(&key).unwrap();
        assert_eq!(&*input.read_packet().await.unwrap(), &[1, 2, 3, 4]);
    }

    #[tokio::test]
    async fn compression_encryption_and_budget_cleanup() {
        let budget = ByteBudget::new(1024 * 1024);
        let (sender, receiver) = duplex(4096);
        let mut output = Outbound::new(sender, budget.clone());
        let mut input = Inbound::new(receiver, budget.clone());
        let key = [19; 16];
        output.enable_encryption(&key).unwrap();
        input.enable_encryption(&key).unwrap();
        output.enable_compression(256).unwrap();
        input.enable_compression(256).unwrap();
        for size in [1, 255, 256, 1000] {
            let payload: Vec<_> = (0..size).map(|i| (i % 251) as u8).collect();
            output.send(&payload).await.unwrap();
            assert_eq!(&*input.read_packet().await.unwrap(), &payload);
        }
        assert_eq!(budget.available(), 1024 * 1024);
    }

    #[tokio::test]
    async fn batched_ciphertext_matches_individual_framing_and_cipher_continuation() {
        for compression in [None, Some(256)] {
            let budget = ByteBudget::new(1024 * 1024);
            let mut single = Outbound::new(tokio::io::sink(), budget.clone());
            let mut batch = Outbound::new(tokio::io::sink(), budget.clone());
            for out in [&mut single, &mut batch] {
                out.enable_encryption(&[23; 16]).unwrap();
                if let Some(threshold) = compression {
                    out.enable_compression(threshold).unwrap();
                }
            }
            let packets: Vec<Vec<u8>> = [1, 5, 255, 256, 1000]
                .into_iter()
                .map(|n| (0..n).map(|i| (i % 251) as u8).collect())
                .collect();
            let mut expected = Vec::new();
            for packet in &packets {
                single.queue(packet).unwrap();
                expected.extend_from_slice(&single.pending.as_ref().unwrap().bytes);
                single.flush().await.unwrap();
            }
            batch.queue_batch(&packets).unwrap();
            assert_eq!(batch.pending.as_ref().unwrap().bytes, expected);
            batch.flush().await.unwrap();
            single.queue(&[1, 2, 3]).unwrap();
            batch.queue(&[1, 2, 3]).unwrap();
            assert_eq!(
                single.pending.as_ref().unwrap().bytes,
                batch.pending.as_ref().unwrap().bytes
            );
            single.flush().await.unwrap();
            batch.flush().await.unwrap();
            assert_eq!(budget.available(), 1024 * 1024);
        }
    }
    #[tokio::test]
    async fn cancelled_batch_resumes_cursor_and_rejects_invalid_or_overlapping_work() {
        let budget = ByteBudget::new(1024 * 1024);
        let (sender, receiver) = duplex(11);
        let mut out = Outbound::new(sender, budget.clone());
        let mut input = Inbound::new(receiver, budget.clone());
        out.enable_encryption(&[17; 16]).unwrap();
        input.enable_encryption(&[17; 16]).unwrap();
        out.enable_compression(256).unwrap();
        input.enable_compression(256).unwrap();
        for packets in [
            vec![],
            vec![vec![]],
            vec![vec![1]; BATCH_PACKETS + 1],
            vec![vec![1; BATCH_BYTES + 1]],
            vec![vec![1; BATCH_BYTES], vec![2]],
        ] {
            assert!(out.queue_batch(&packets).is_err());
            assert_eq!(budget.available(), 1024 * 1024);
        }
        let packets: Vec<_> = (0..64u8).map(|n| vec![0x10, n]).collect();
        out.queue_batch(&packets).unwrap();
        assert!(out.queue_batch(&packets).is_err());
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(5), out.flush())
                .await
                .is_err()
        );
        let (written, ()) = tokio::join!(out.flush(), async {
            for packet in &packets {
                assert_eq!(&*input.read_packet().await.unwrap(), packet.as_slice());
            }
        });
        written.unwrap();
        assert_eq!(budget.available(), 1024 * 1024);
    }
    #[tokio::test]
    async fn oversized_frame_rejected_before_body_allocation() {
        let budget = ByteBudget::new(100);
        let (mut sender, receiver) = duplex(16);
        sender.write_all(&[0x81, 8]).await.unwrap(); // 1025, over login cap
        let mut input = Inbound::new(receiver, budget.clone());
        assert_eq!(
            input.read_packet().await.err().unwrap().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(budget.available(), 100);
    }

    #[tokio::test]
    async fn malformed_compression_and_decompression_bombs_are_bounded() {
        use std::io::Write;
        let payload = vec![0; 1024];
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(&payload).unwrap();
        let compressed = encoder.finish().unwrap();
        let mut cases = vec![
            vec![0, 1, 2, 3],
            vec![0x80; 5],
            vec![0xff, 0xff, 0xff, 0xff, 0x0f],
            vec![0x80, 8, 1, 2, 3],
        ];
        for length in [1023, 1025, 65537] {
            let mut frame = Vec::new();
            encode_varint(length, &mut frame);
            frame.extend_from_slice(&compressed);
            cases.push(frame);
        }
        let mut trailing = Vec::new();
        encode_varint(1024, &mut trailing);
        trailing.extend_from_slice(&compressed);
        trailing.push(0);
        cases.push(trailing);
        for body in cases {
            let budget = ByteBudget::new(1024 * 1024);
            let (mut sender, receiver) = duplex(4096);
            let mut input = Inbound::new(receiver, budget.clone());
            input.enable_compression(1).unwrap();
            let frame = smolmc_protocol_777::frame(&body).unwrap();
            sender.write_all(&frame).await.unwrap();
            assert!(input.read_packet().await.is_err());
            drop(input);
            assert_eq!(budget.available(), 1024 * 1024);
        }
    }

    #[tokio::test]
    async fn pending_allocations_and_global_work_are_bounded() {
        let budget = ByteBudget::new(50);
        let (mut sender, receiver) = duplex(32);
        sender.write_all(&[100]).await.unwrap();
        let mut input = Inbound::new(receiver, budget.clone());
        assert_eq!(
            input.read_packet().await.err().unwrap().kind(),
            io::ErrorKind::OutOfMemory
        );
        assert_eq!(budget.available(), 50);
        let budget = ByteBudget::new(100);
        budget
            .charge_inbound(INBOUND_WORK_PER_SECOND as usize)
            .unwrap();
        assert_eq!(
            budget.charge_inbound(1).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
    }
}
