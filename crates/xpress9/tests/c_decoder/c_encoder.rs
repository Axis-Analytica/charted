//! Microsoft's encoder with all of its settings, which `ripbi-xpress9` compiles in but
//! doesn't expose.

use std::ffi::{c_int, c_uint, c_void};
use std::ptr::{null, null_mut};

use crate::{Block, header_word};

// Links the C code.
use ripbi_xpress9 as _;

/// `XPRESS9_STATUS`, of which only the first field matters here.
#[repr(C, align(8))]
struct Status {
    code: c_uint,
    rest: [u8; 1100],
}

/// `XPRESS9_ENCODER_PARAMS`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Settings {
    pub struct_size: c_uint,
    /// 0 for no limit. A limit below the window size makes the window smaller.
    pub max_stream_length: c_uint,
    /// How many recent offsets to use: 0, 2 or 4.
    pub recent_offsets: c_uint,
    /// 0 to 9.
    pub lookup_depth: c_uint,
    /// 16 to 22.
    pub window_log2: c_uint,
    /// 0 or 1.
    pub optimization: c_uint,
    /// 3 or 4.
    pub min_match: c_uint,
    /// 2 up to `min_match`; 3 at most fits the format.
    pub min_recent_match: c_uint,
}

impl Settings {
    /// What Analysis Services' chunks have.
    pub const USUAL: Settings = Settings {
        struct_size: size_of::<Settings>() as c_uint,
        max_stream_length: 0,
        recent_offsets: 4,
        lookup_depth: 9,
        window_log2: 22,
        optimization: 0,
        min_match: 4,
        min_recent_match: 2,
    };
}

type Alloc = extern "C" fn(*mut c_void, c_int) -> *mut c_void;
type Free = extern "C" fn(*mut c_void, *mut c_void);

#[allow(non_snake_case)]
unsafe extern "C" {
    fn malloc(size: usize) -> *mut c_void;
    fn free(memory: *mut c_void);
    fn Xpress9EncoderCreate(
        status: *mut Status,
        context: *mut c_void,
        alloc: Alloc,
        max_window_log2: c_uint,
        flags: c_uint,
    ) -> *mut c_void;
    fn Xpress9EncoderStartSession(
        status: *mut Status,
        encoder: *mut c_void,
        settings: *const Settings,
        force: c_uint,
    );
    fn Xpress9EncoderAttach(
        status: *mut Status,
        encoder: *mut c_void,
        data: *const u8,
        size: c_uint,
        flush: c_uint,
    );
    fn Xpress9EncoderCompress(
        status: *mut Status,
        encoder: *mut c_void,
        callback: *const c_void,
        context: *mut c_void,
    ) -> c_uint;
    fn Xpress9EncoderFetchCompressedData(
        status: *mut Status,
        encoder: *mut c_void,
        out: *mut u8,
        size: c_uint,
        written: *mut c_uint,
    ) -> c_uint;
    fn Xpress9EncoderDetach(
        status: *mut Status,
        encoder: *mut c_void,
        data: *const u8,
        size: c_uint,
    );
    fn Xpress9EncoderDestroy(
        status: *mut Status,
        encoder: *mut c_void,
        context: *mut c_void,
        free: Free,
    );
}

extern "C" fn alloc(_: *mut c_void, size: c_int) -> *mut c_void {
    // SAFETY: malloc takes any size.
    unsafe { malloc(size as usize) }
}

extern "C" fn release(_: *mut c_void, memory: *mut c_void) {
    // SAFETY: the encoder only releases what `alloc` gave it.
    unsafe { free(memory) }
}

pub struct Encoder {
    raw: *mut c_void,
    status: Status,
}

impl Encoder {
    pub fn new(settings: Settings) -> Encoder {
        let mut status = Status {
            code: 0,
            rest: [0; 1100],
        };
        // SAFETY: the types are those of xpress9.h, and all pointers are live.
        let raw = unsafe { Xpress9EncoderCreate(&mut status, null_mut(), alloc, 22, 0) };
        assert!(!raw.is_null());
        // SAFETY: as above.
        unsafe { Xpress9EncoderStartSession(&mut status, raw, &settings, 1) };
        assert_eq!(status.code, 0, "{settings:?}");
        Encoder { raw, status }
    }

    /// Compresses the next part of the stream, into one block or, when large, several.
    pub fn encode(&mut self, data: &[u8]) -> Vec<Block> {
        let mut blocks = Vec::new();
        let size = data.len() as c_uint;
        let status = &mut self.status;
        // SAFETY: `data` stays borrowed until it is detached, and each fetch is given the
        // real size of its buffer.
        unsafe {
            Xpress9EncoderAttach(status, self.raw, data.as_ptr(), size, 1);
            assert_eq!(status.code, 0);
            loop {
                let promised = Xpress9EncoderCompress(status, self.raw, null(), null_mut());
                assert_eq!(status.code, 0);
                if promised == 0 {
                    break;
                }
                let mut bytes = vec![0; promised as usize];
                let mut written = 0;
                let left = Xpress9EncoderFetchCompressedData(
                    status,
                    self.raw,
                    bytes.as_mut_ptr(),
                    promised,
                    &mut written,
                );
                assert_eq!((status.code, left, written), (0, 0, promised));
                let size = header_word(&bytes, 1) as usize;
                blocks.push(Block { bytes, size });
            }
            Xpress9EncoderDetach(status, self.raw, data.as_ptr(), size);
        }
        assert_eq!(self.status.code, 0);
        blocks
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: `raw` is from `Xpress9EncoderCreate` and is released once.
        unsafe { Xpress9EncoderDestroy(&mut self.status, self.raw, null_mut(), release) }
    }
}
