//! One persistent Wtime instance per thread. Only the short pattern packet is
//! copied into Wasm. Bind an immutable block for exactly one Squid invocation.
use std::{cell::RefCell, ffi::c_void, io, ptr::null_mut};

type Handle = *mut c_void;
type Callback = unsafe extern "C" fn(Handle, Handle, u32, u64, u64, *mut u64) -> i32;
unsafe extern "C" {
    fn wtime_aot_new(user: Handle, cb: Option<Callback>, limit: u64, trap: *mut u8) -> Handle;
    fn wtime_aot_drop(handle: Handle);
    fn wtime_aot_call_export(
        handle: Handle,
        name: *const u8,
        len: usize,
        arg: u64,
        result: *mut u64,
        trap: *mut u8,
    ) -> i32;
    fn wtime_aot_mem_data(handle: Handle, base: *mut *mut u8, len: *mut usize);
    fn wtime_aot_bind_ro_memory(handle: Handle, index: u32, data: *const u8, len: usize) -> i32;
    fn wtime_aot_unbind_ro_memory(handle: Handle, index: u32) -> i32;
}

struct Guest(Handle);

impl Drop for Guest {
    fn drop(&mut self) {
        unsafe { wtime_aot_drop(self.0) };
    }
}

impl Guest {
    fn new() -> io::Result<Self> {
        let mut trap = 0;
        let handle = unsafe { wtime_aot_new(null_mut(), None, 0, &mut trap) };
        if handle.is_null() {
            return Err(io::Error::other(format!(
                "Squid initialization trap {trap}"
            )));
        }
        Ok(Self(handle))
    }

    fn call(&mut self, name: &str, arg: u64) -> io::Result<usize> {
        let (mut value, mut trap) = (0, 0);
        let rc = unsafe {
            wtime_aot_call_export(
                self.0,
                name.as_ptr(),
                name.len(),
                arg,
                &mut value,
                &mut trap,
            )
        };
        if rc != 0 {
            return Err(io::Error::other(format!(
                "Squid {name} failed ({rc}, trap {trap})"
            )));
        }
        Ok(value as usize)
    }

    fn memory(&mut self, offset: usize, len: usize) -> io::Result<&mut [u8]> {
        let (mut base, mut size) = (null_mut(), 0);
        unsafe { wtime_aot_mem_data(self.0, &mut base, &mut size) };
        if base.is_null() || offset > size || len > size - offset {
            return Err(io::Error::other("invalid guest memory range"));
        }
        // No subsequent call can move guest memory until this borrow ends.
        Ok(unsafe { std::slice::from_raw_parts_mut(base.add(offset), len) })
    }
}

thread_local! {
    static GUEST: RefCell<Option<Guest>> = const { RefCell::new(None) };
}

pub fn drop_guest() {
    GUEST.take();
}

#[derive(Clone)]
pub struct Scanner {
    packet: Vec<u8>,
    sorted: bool,
}

impl Scanner {
    pub fn new(words: &[&str]) -> Self {
        let mut packet = vec![0; 4];
        for word in words {
            packet.push(word.len() as u8);
            packet.extend_from_slice(word.as_bytes());
        }
        let len = (packet.len() - 4) as u32;
        packet[..4].copy_from_slice(&len.to_le_bytes());
        Self {
            packet,
            sorted: words.len() == 1,
        }
    }

    pub fn scan(&self, input: &[u8], hits: &mut Vec<usize>) -> io::Result<()> {
        if input.len() > i32::MAX as usize {
            return Err(io::Error::other("line exceeds 2 GiB"));
        }
        // Put back only a fully reset guest. Any early error drops the
        // instance so a later command cannot inherit a failed invocation.
        let mut guest = match GUEST.take() {
            Some(guest) => guest,
            None => Guest::new()?,
        };
        let len = self.packet.len();
        let ptr = guest.call("squid:allocate", len.next_multiple_of(4) as u64)?;
        guest.memory(ptr, len)?.copy_from_slice(&self.packet);
        if unsafe { wtime_aot_bind_ro_memory(guest.0, 1, input.as_ptr(), input.len()) } != 0 {
            return Err(io::Error::other("cannot bind search input"));
        }
        let result = guest.call("search", ((input.len() as u64) << 32) | ptr as u64);
        if unsafe { wtime_aot_unbind_ro_memory(guest.0, 1) } != 0 {
            return Err(io::Error::other("cannot release search input"));
        }
        let at = result?;
        let n = u32::from_le_bytes(guest.memory(at, 4)?.try_into().unwrap()) as usize;
        hits.reserve(n);
        for chunk in guest.memory(at + 4, 4 * n)?.chunks_exact(4) {
            hits.push(u32::from_le_bytes(chunk.try_into().unwrap()) as usize);
        }
        guest.call("squid:finish_invocation", 0)?;
        guest.call("squid:reset", 0)?;
        GUEST.set(Some(guest));
        if !self.sorted {
            hits.sort_unstable();
            hits.dedup();
        }
        Ok(())
    }
}
