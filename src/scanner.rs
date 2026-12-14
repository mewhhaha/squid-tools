//! One Wtime instance per process. Only the short pattern packet is copied
//! into Wasm. Bind an immutable block for exactly one Squid invocation.
use std::{ffi::c_void, io, ptr::null_mut};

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

pub struct Scanner {
    handle: Handle,
    packet: Vec<u8>,
}

impl Drop for Scanner {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { wtime_aot_drop(self.handle) };
        }
    }
}

impl Scanner {
    pub fn new(words: &[&str]) -> io::Result<Self> {
        let mut packet = vec![0; 4];
        for word in words {
            packet.push(word.len() as u8);
            packet.extend_from_slice(word.as_bytes());
        }
        let len = (packet.len() - 4) as u32;
        packet[..4].copy_from_slice(&len.to_le_bytes());
        let mut trap = 0;
        let handle = unsafe { wtime_aot_new(null_mut(), None, 0, &mut trap) };
        if handle.is_null() {
            return Err(io::Error::other(format!(
                "Squid initialization trap {trap}"
            )));
        }
        Ok(Self { handle, packet })
    }

    fn call(&mut self, name: &str, arg: u64) -> io::Result<usize> {
        let (mut value, mut trap) = (0, 0);
        let rc = unsafe {
            wtime_aot_call_export(
                self.handle,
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
        unsafe { wtime_aot_mem_data(self.handle, &mut base, &mut size) };
        if base.is_null() || offset > size || len > size - offset {
            return Err(io::Error::other("invalid guest memory range"));
        }
        // No subsequent call can move guest memory until this borrow ends.
        Ok(unsafe { std::slice::from_raw_parts_mut(base.add(offset), len) })
    }

    pub fn scan(&mut self, input: &[u8], hits: &mut Vec<usize>) -> io::Result<()> {
        if input.len() > i32::MAX as usize {
            return Err(io::Error::other("line exceeds 2 GiB"));
        }
        let len = self.packet.len();
        let ptr = self.call("squid:allocate", len.next_multiple_of(4) as u64)?;
        let packet = std::mem::take(&mut self.packet);
        self.memory(ptr, len)?.copy_from_slice(&packet);
        self.packet = packet;
        if unsafe { wtime_aot_bind_ro_memory(self.handle, 1, input.as_ptr(), input.len()) } != 0 {
            return Err(io::Error::other("cannot bind search input"));
        }
        let result = self.call("search", ((input.len() as u64) << 32) | ptr as u64);
        if unsafe { wtime_aot_unbind_ro_memory(self.handle, 1) } != 0 {
            unsafe { wtime_aot_drop(self.handle) };
            self.handle = null_mut();
            return Err(io::Error::other("cannot release search input"));
        }
        let at = result?;
        let n = u32::from_le_bytes(self.memory(at, 4)?.try_into().unwrap()) as usize;
        for chunk in self.memory(at + 4, 4 * n)?.chunks_exact(4) {
            hits.push(u32::from_le_bytes(chunk.try_into().unwrap()) as usize);
        }
        self.call("squid:finish_invocation", 0)?;
        self.call("squid:reset", 0)?;
        hits.sort_unstable();
        hits.dedup();
        Ok(())
    }
}
