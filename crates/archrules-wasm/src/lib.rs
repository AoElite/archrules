//! The core of archrules as a WebAssembly module, for bindings in other languages.
//!
//! The module speaks the JSON requests of [`archrules_core::wire`] through four functions, and
//! needs no imports and no generated glue:
//!
//! 1. `archrules_alloc(len)` reserves `len` bytes and returns their address. The caller writes
//!    the request there, as UTF-8.
//! 2. `archrules_call(address, len)` answers the request and frees its bytes. It returns 0 for
//!    an answer and 1 for a request that is not valid.
//! 3. `archrules_answer()` and `archrules_answer_len()` give the address and the length of the
//!    text: the answer, or the reason that the request is not valid. The text stays until the
//!    next call.
//!
//! The module keeps one [`Session`], so a fact set that is loaded once serves many rules.
//! `xtask` builds it with `cargo xtask wasm`.

use std::alloc::{alloc, dealloc, handle_alloc_error, Layout};
use std::cell::RefCell;
use std::ptr::NonNull;

use archrules_core::wire::Session;

thread_local! {
    static SESSION: RefCell<Session> = RefCell::new(Session::new());
    static ANSWER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// Frees a request buffer from [`archrules_alloc`] when dropped, even if handling panics.
struct RequestBuffer {
    ptr: *mut u8,
    len: usize,
}

impl RequestBuffer {
    fn as_slice(&self) -> &[u8] {
        if self.len == 0 {
            &[]
        } else {
            // SAFETY: `self.ptr` was allocated for `self.len` bytes by `archrules_alloc` and
            // initialized by the caller before calling `archrules_call`.
            unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
        }
    }
}

impl Drop for RequestBuffer {
    fn drop(&mut self) {
        if self.len > 0 {
            let layout = Layout::array::<u8>(self.len).expect("valid byte layout");
            // SAFETY: `self.ptr` was allocated with the same layout in `archrules_alloc`.
            unsafe { dealloc(self.ptr, layout) };
        }
    }
}

/// Reserves `len` bytes for a request without zero-filling them. [`archrules_call`] frees them.
#[no_mangle]
pub extern "C" fn archrules_alloc(len: usize) -> *mut u8 {
    if len == 0 {
        return NonNull::<u8>::dangling().as_ptr();
    }
    let layout = Layout::array::<u8>(len).expect("valid byte layout");
    // SAFETY: `len > 0`, so `layout.size() > 0`.
    let ptr = unsafe { alloc(layout) };
    if ptr.is_null() {
        handle_alloc_error(layout);
    }
    ptr
}

/// Answers the request of `len` bytes at `address` and frees the bytes. Returns 0 for an
/// answer and 1 for a request that is not valid.
///
/// # Safety
///
/// `address` and `len` must come from one call of [`archrules_alloc`], all `len` bytes must
/// have been initialized by the caller, and the bytes must not be used after this call.
#[no_mangle]
pub unsafe extern "C" fn archrules_call(address: *mut u8, len: usize) -> u32 {
    let buffer = RequestBuffer { ptr: address, len };
    let (status, text) = match std::str::from_utf8(buffer.as_slice()) {
        Ok(request) => match SESSION.with(|session| session.borrow_mut().call(request)) {
            Ok(answer) => (0, answer),
            Err(reason) => (1, reason),
        },
        Err(_) => (1, "the request is not UTF-8".to_owned()),
    };
    drop(buffer);
    ANSWER.with(|answer| *answer.borrow_mut() = text.into_bytes());
    status
}

/// The address of the text of the last call.
#[no_mangle]
pub extern "C" fn archrules_answer() -> *const u8 {
    ANSWER.with(|answer| answer.borrow().as_ptr())
}

/// The length in bytes of the text of the last call.
#[no_mangle]
pub extern "C" fn archrules_answer_len() -> usize {
    ANSWER.with(|answer| answer.borrow().len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(request: &str) -> (u32, String) {
        let address = archrules_alloc(request.len());
        // SAFETY: the bytes were just reserved with this length.
        unsafe {
            std::ptr::copy_nonoverlapping(request.as_ptr(), address, request.len());
        }
        // SAFETY: the address and the length come from `archrules_alloc`.
        let status = unsafe { archrules_call(address, request.len()) };
        // SAFETY: the answer stays until the next call.
        let answer = unsafe {
            std::slice::from_raw_parts(archrules_answer(), archrules_answer_len()).to_vec()
        };
        (status, String::from_utf8(answer).unwrap())
    }

    #[test]
    fn requests_and_answers() {
        assert_eq!(
            call(r#"{"op": "version"}"#),
            (0, r#"{"version":2}"#.to_owned())
        );
        assert_eq!(
            call(r#"{"op": "fly"}"#),
            (1, "unknown request `fly`".to_owned())
        );
        assert_eq!(
            call(""),
            (1, "invalid JSON at byte 0: the text ends".to_owned())
        );
    }
}

/// Run with `cargo kani --workspace`: see docs/development.md.
#[cfg(kani)]
mod proofs {
    use super::*;

    /// A request of any length that a layout can have on WebAssembly, whose addresses have 32
    /// bits: each byte that the caller writes is read again, no access is outside the buffer,
    /// and the layout that frees it is the one that reserved it. The solver chooses the one
    /// byte that is looked at, so this holds for all. Kani does not report a buffer that is
    /// never freed.
    #[kani::proof]
    fn a_request_is_read_as_written() {
        let len: usize = kani::any_where(|len| *len <= i32::MAX as usize);
        let buffer = RequestBuffer {
            ptr: archrules_alloc(len),
            len,
        };
        assert!(buffer.as_slice().len() == len);
        let at: usize = kani::any();
        if at < len {
            let byte: u8 = kani::any();
            // SAFETY: `at` is inside the `len` bytes that were just reserved.
            unsafe { buffer.ptr.add(at).write(byte) };
            assert!(buffer.as_slice()[at] == byte);
        }
    }
}
