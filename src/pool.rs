//! Fork-safe persistent worker pool for resident zsh search modules.
//!
//! Each worker keeps its own Wtime guest and scan scratch buffers in
//! thread-local storage across calls. Between invocations every worker parks
//! in `Condvar::wait` with zero shared state held. After a shell `fork()`, the
//! child observes a different PID, leaks the defunct parent handle without
//! touching its mutex/threads, and runs single-threaded so subshells and
//! pipelines can never deadlock.
use std::cell::RefCell;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};

use crate::scanner;

pub const BLOCK_SIZE: usize = 128 * 1024;

pub struct Scratch {
    pub buf: Vec<u8>,
    pub hits: Vec<usize>,
}

impl Scratch {
    fn new() -> Self {
        Self {
            buf: vec![0; BLOCK_SIZE],
            hits: Vec::new(),
        }
    }
}

thread_local! {
    static SCRATCH: RefCell<Option<Scratch>> = const { RefCell::new(None) };
}

pub fn with_scratch<R>(initial_buf: usize, f: impl FnOnce(&mut Scratch) -> R) -> R {
    SCRATCH.with(|cell| {
        let mut slot = cell.borrow_mut();
        let scratch = slot.get_or_insert_with(|| Scratch {
            buf: vec![0; initial_buf.max(8192)],
            hits: Vec::new(),
        });
        if scratch.buf.len() < initial_buf {
            scratch.buf.resize(initial_buf, 0);
        } else if scratch.buf.len() > BLOCK_SIZE {
            scratch.buf.truncate(BLOCK_SIZE);
            scratch.buf.shrink_to(BLOCK_SIZE);
        }
        scratch.hits.clear();
        f(scratch)
    })
}

pub fn drop_scratch() {
    SCRATCH.set(None);
}

type ErasedJob = unsafe fn(*const (), usize, usize);

struct Job {
    func: ErasedJob,
    ctx: *const (),
    total: usize,
}

// SAFETY: `ctx` points to a `Sync` closure alive on the caller's stack for the
// entire duration of the job, which completes before `run_parallel` returns.
unsafe impl Send for Job {}

struct State {
    epoch: u64,
    shutdown: bool,
    active: usize,
    job: Option<Job>,
}

struct Shared {
    state: Mutex<State>,
    work_cv: Condvar,
    done_cv: Condvar,
}

struct Pool {
    pid: u32,
    size: usize,
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

thread_local! {
    static POOL: RefCell<Option<Pool>> = const { RefCell::new(None) };
}

fn worker_count() -> usize {
    thread::available_parallelism()
        .map_or(4, |n| n.get())
        .clamp(2, 8)
        - 1
}

impl Pool {
    fn new() -> Self {
        let size = worker_count();
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                epoch: 0,
                shutdown: false,
                active: 0,
                job: None,
            }),
            work_cv: Condvar::new(),
            done_cv: Condvar::new(),
        });
        let mut threads = Vec::with_capacity(size);
        for id in 1..=size {
            let shared = Arc::clone(&shared);
            threads.push(thread::spawn(move || {
                // Pre-warm scratch buffer on worker thread.
                SCRATCH.set(Some(Scratch::new()));
                let mut seen = 0u64;
                let mut guard = shared.state.lock().unwrap();
                loop {
                    while !guard.shutdown && guard.epoch == seen {
                        guard = shared.work_cv.wait(guard).unwrap();
                    }
                    if guard.shutdown {
                        drop(guard);
                        drop_scratch();
                        scanner::drop_guest();
                        return;
                    }
                    seen = guard.epoch;
                    let run = guard
                        .job
                        .as_ref()
                        .filter(|j| id < j.total)
                        .map(|j| (j.func, j.ctx, j.total));
                    drop(guard);
                    if let Some((func, ctx, total)) = run {
                        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
                            func(ctx, id, total);
                        }));
                    }
                    guard = shared.state.lock().unwrap();
                    guard.active -= 1;
                    if guard.active == 0 {
                        shared.done_cv.notify_one();
                    }
                }
            }));
        }
        Self {
            pid: std::process::id(),
            size,
            shared,
            threads,
        }
    }

    fn shutdown(mut self) {
        if self.pid != std::process::id() {
            // Forked child: parent worker threads do not exist here.
            std::mem::forget(self);
            return;
        }
        {
            let mut guard = self.shared.state.lock().unwrap();
            guard.shutdown = true;
            self.shared.work_cv.notify_all();
        }
        for handle in self.threads.drain(..) {
            let _ = handle.join();
        }
    }
}

pub fn max_threads() -> usize {
    worker_count() + 1
}

/// Drop the resident worker pool and main-thread scratch cleanly on unload.
pub fn drop_pool() {
    drop_scratch();
    if let Some(pool) = POOL.take() {
        pool.shutdown();
    }
}

/// Run `f(worker_id, actual_threads)` across up to `threads` participants
/// (`0` is the calling thread, `1..actual_threads` are workers).
pub fn run_parallel<F>(threads: usize, resident: bool, f: F)
where
    F: Fn(usize, usize) + Sync,
{
    let total = threads.clamp(1, max_threads());
    if total <= 1 {
        f(0, 1);
        return;
    }
    if !resident {
        thread::scope(|scope| {
            for id in 1..total {
                let f = &f;
                scope.spawn(move || {
                    f(id, total);
                    drop_scratch();
                    scanner::drop_guest();
                });
            }
            f(0, total);
        });
        return;
    }
    let pid = std::process::id();
    let shared = POOL.with(|slot| {
        let mut borrow = slot.borrow_mut();
        if let Some(pool) = borrow.as_ref() {
            if pool.pid != pid {
                if let Some(old) = borrow.take() {
                    std::mem::forget(old);
                }
                return None;
            }
            return Some((Arc::clone(&pool.shared), pool.size));
        }
        let pool = Pool::new();
        let res = (Arc::clone(&pool.shared), pool.size);
        *borrow = Some(pool);
        Some(res)
    });
    let Some((shared, pool_size)) = shared else {
        f(0, 1);
        return;
    };
    let actual = total.min(pool_size + 1);
    unsafe fn trampoline<F: Fn(usize, usize) + Sync>(ctx: *const (), id: usize, total: usize) {
        unsafe { (&*(ctx as *const F))(id, total) };
    }
    struct Guard<'a> {
        shared: &'a Shared,
    }
    impl Drop for Guard<'_> {
        fn drop(&mut self) {
            let mut guard = self.shared.state.lock().unwrap();
            while guard.active > 0 {
                guard = self.shared.done_cv.wait(guard).unwrap();
            }
            guard.job = None;
        }
    }
    {
        let mut guard = shared.state.lock().unwrap();
        guard.epoch += 1;
        guard.active = pool_size;
        guard.job = Some(Job {
            func: trampoline::<F>,
            ctx: (&f as *const F).cast(),
            total: actual,
        });
        shared.work_cv.notify_all();
    }
    let _guard = Guard { shared: &shared };
    f(0, actual);
}
