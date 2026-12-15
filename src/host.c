// Linux host for Squid ABI 8. Keep file descriptors and OS errors here.
// All byte selection, line boundaries and counters live in tools.sq.
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <limits.h>
#include <pthread.h>
#include <setjmp.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/sendfile.h>
#include <sys/stat.h>
#include <sys/sysmacros.h>
#include <unistd.h>

#if __BYTE_ORDER__ != __ORDER_LITTLE_ENDIAN__
#error "This host requires little-endian integers"
#endif

typedef struct Guest Guest;
typedef int32_t (*Callback)(void *, void *, uint32_t, uint64_t, uint64_t, uint64_t *);
extern Guest *wtime_aot_new(void *, Callback, uint64_t, uint8_t *);
extern void wtime_aot_drop(Guest *);
extern void wtime_aot_mem_data(Guest *, uint8_t **, size_t *);
extern int32_t wtime_aot_call_export(Guest *, const uint8_t *, size_t, uint64_t, uint64_t *,
                                     uint8_t *);

extern int32_t wtime_aot_bind_ro_memory(Guest *, uint32_t, const uint8_t *, size_t);
extern int32_t wtime_aot_unbind_ro_memory(Guest *, uint32_t);

enum { BLOCK = 131072, WINDOW = 8192 };
static Guest *guest;
static uint64_t state[4];
static uint8_t buf[BLOCK];

// Single-threaded entry. A failed syscall or trap must unwind only this
// invocation, including its open file and any temporary tail backing.
static jmp_buf abort_command;
static int opened;
static FILE *spool;
static uint8_t *snapshot;

// 125 is private to the shell adapter. Delegate only before consuming
// stdin or emitting anything. A standalone command execs the original.
enum { DELEGATE = 125 };
static int compatible;
static _Noreturn void delegate(void) { longjmp(abort_command, DELEGATE); }

static const char *ctype_locale(void) {
    const char *s = getenv("LC_ALL");
    if (!s || !*s)
        s = getenv("LC_CTYPE");
    if (!s || !*s)
        s = getenv("LANG");
    return s && *s ? s : "C";
}

static _Noreturn void fail(const char *what) {
    dprintf(STDERR_FILENO, "%s: %s\n", what, strerror(errno));
    longjmp(abort_command, 1);
}

static _Noreturn void usage(int status) {
    if (compatible)
        delegate();
    dprintf(status ? STDERR_FILENO : STDOUT_FILENO,
            "Usage: squid-tools COMMAND [OPTIONS] [FILE]\n"
            "  cat  [FILE ...]     concatenate files\n"
            "  wc   [-lwc]         count lines, words, bytes\n"
            "  head [-n COUNT]     first lines (default 10)\n"
            "  tail [-n COUNT]     last lines (default 10)\n"
            "  nl   [-ba]          number nonempty lines, or all lines\n"
            "  cut  -b/-c N[-M]    select a byte or inclusive range per line\n"
            "  sed  -n A[,B]p      print a line or inclusive line range\n"
            "With no file or with -, read standard input.\n");
    longjmp(abort_command, status ? status : 3);
}

static size_t read_block(int fd, uint8_t *dest, size_t len) {
    ssize_t n;
    do {
        n = read(fd, dest, len);
    } while (n < 0 && errno == EINTR);
    if (n < 0)
        fail("read");
    return n;
}

static void write_all(int fd, const uint8_t *data, size_t len) {
    while (len) {
        ssize_t n = write(fd, data, len);
        if (n < 0 && errno == EINTR)
            continue;
        if (n <= 0)
            fail("write");
        data += n;
        len -= n;
    }
}

static uint64_t call(const char *name, uint64_t arg) {
    uint8_t trap = 0;
    uint64_t result;
    if (wtime_aot_call_export(guest, (const uint8_t *)name, strlen(name), arg, &result, &trap)) {
        dprintf(STDERR_FILENO, "%s failed (trap %u)\n", name, trap);
        longjmp(abort_command, 1);
    }
    return result;
}

static uint8_t *memory(uint64_t offset, size_t length) {
    uint8_t *base;
    size_t size;
    wtime_aot_mem_data(guest, &base, &size);
    if (!base || offset > size || length > size - offset) {
        dprintf(STDERR_FILENO, "Invalid Squid memory range\n");
        longjmp(abort_command, 1);
    }
    return base + offset;
}

// A block transform is pure given the operation, four state words and
// the input bytes. Keep a bounded, positional set of recent transforms
// in the shell. Always reread the file, including after a same-size edit.
// This deliberately uses no inode/timestamp shortcut and never caches pipes.
#ifdef SQUID_MODULE
enum { SLOTS = (6 * 1024 * 1024) / (3 * BLOCK) };
struct Transform {
    const char *name;
    uint64_t before[4], after[4];
    size_t input_len, output_len;
    int passthrough;
    uint8_t input[BLOCK], output[2 * BLOCK];
};
static struct Transform *recent[SLOTS];
static size_t slot;

static void clear_transforms(void) {
    for (int i = 0; i < SLOTS; ++i) {
        free(recent[i]);
        recent[i] = NULL;
    }
}
#endif

// Fork-safe persistent worker pool for parallel large-file transforms
// (nl, cut, wc -l, and high-offset sed). Workers never call longjmp.
enum { MAX_CORE_THREADS = 8, CORE_PAR_MIN = 512 * 1024 };

struct CoreWorker {
    Guest *guest;
    uint8_t *buf;
    uint8_t *out;
    size_t out_len, out_cap;
    off_t start, end;
    uint64_t count, start_line;
    int has_delim, err;
};

static struct CoreWorker core_workers[MAX_CORE_THREADS];
static int par_fd;
static off_t par_size;
static uint64_t par_arg0, par_arg1;
static int par_njobs;

#ifdef SQUID_MODULE
static pthread_mutex_t core_mu;
static pthread_cond_t core_work_cv;
static pthread_cond_t core_done_cv;
static pid_t core_pid;
static int core_pool_ready, core_pool_shutdown, core_pool_active, core_pool_total;
static uint64_t core_pool_epoch;
static void (*core_pool_fn)(int);
static pthread_t core_threads[MAX_CORE_THREADS];

static void *core_worker_main(void *arg) {
    int id = (int)(intptr_t)arg;
    uint64_t seen = 0;
    pthread_mutex_lock(&core_mu);
    for (;;) {
        while (!core_pool_shutdown && core_pool_epoch == seen)
            pthread_cond_wait(&core_work_cv, &core_mu);
        if (core_pool_shutdown) {
            pthread_mutex_unlock(&core_mu);
            if (core_workers[id].guest)
                wtime_aot_drop(core_workers[id].guest);
            free(core_workers[id].buf);
            free(core_workers[id].out);
            memset(&core_workers[id], 0, sizeof core_workers[id]);
            return NULL;
        }
        seen = core_pool_epoch;
        void (*fn)(int) = id < par_njobs ? core_pool_fn : NULL;
        pthread_mutex_unlock(&core_mu);
        if (fn)
            fn(id);
        pthread_mutex_lock(&core_mu);
        if (--core_pool_active == 0)
            pthread_cond_signal(&core_done_cv);
    }
}

static void core_pool_drop(void) {
    free(core_workers[0].out);
    core_workers[0].out = NULL;
    core_workers[0].out_len = core_workers[0].out_cap = 0;
    if (!core_pool_ready)
        return;
    if (core_pid != getpid()) {
        // Forked child: parent threads do not exist here.
        core_pool_ready = 0;
        return;
    }
    pthread_mutex_lock(&core_mu);
    core_pool_shutdown = 1;
    pthread_cond_broadcast(&core_work_cv);
    pthread_mutex_unlock(&core_mu);
    for (int i = 1; i < core_pool_total; ++i)
        pthread_join(core_threads[i], NULL);
    pthread_mutex_destroy(&core_mu);
    pthread_cond_destroy(&core_work_cv);
    pthread_cond_destroy(&core_done_cv);
    core_pool_ready = 0;
    core_pool_shutdown = 0;
    core_pool_total = 0;
}

static int core_run_parallel(int want, void (*fn)(int)) {
    pid_t me = getpid();
    if (core_pool_ready && core_pid != me) {
        core_pool_ready = 0;
        return 0;
    }
    if (!core_pool_ready) {
        long ncpu = sysconf(_SC_NPROCESSORS_ONLN);
        int total = ncpu < 2 ? 1 : (ncpu > MAX_CORE_THREADS ? MAX_CORE_THREADS : (int)ncpu);
        if (total < 2)
            return 0;
        pthread_mutex_init(&core_mu, NULL);
        pthread_cond_init(&core_work_cv, NULL);
        pthread_cond_init(&core_done_cv, NULL);
        core_pool_shutdown = 0;
        core_pool_epoch = 0;
        core_pool_active = 0;
        core_pool_total = total;
        core_pid = me;
        for (int i = 1; i < total; ++i) {
            memset(&core_workers[i], 0, sizeof core_workers[i]);
            core_workers[i].buf = malloc(BLOCK);
            if (!core_workers[i].buf ||
                pthread_create(&core_threads[i], NULL, core_worker_main, (void *)(intptr_t)i)) {
                core_pool_total = i;
                core_pool_ready = 1;
                core_pool_drop();
                return 0;
            }
        }
        core_pool_ready = 1;
    }
    int njobs = want < core_pool_total ? want : core_pool_total;
    if (njobs < 2)
        return 0;
    core_workers[0].guest = guest;
    core_workers[0].buf = buf;
    pthread_mutex_lock(&core_mu);
    par_njobs = njobs;
    core_pool_fn = fn;
    core_pool_epoch++;
    core_pool_active = core_pool_total - 1;
    pthread_cond_broadcast(&core_work_cv);
    pthread_mutex_unlock(&core_mu);
    fn(0);
    pthread_mutex_lock(&core_mu);
    while (core_pool_active > 0)
        pthread_cond_wait(&core_done_cv, &core_mu);
    core_pool_fn = NULL;
    pthread_mutex_unlock(&core_mu);
    return njobs;
}
#else
struct CliJob {
    int id;
    void (*fn)(int);
};

static void *cli_worker_main(void *arg) {
    struct CliJob *job = arg;
    int id = job->id;
    job->fn(id);
    if (core_workers[id].guest) {
        wtime_aot_drop(core_workers[id].guest);
        core_workers[id].guest = NULL;
    }
    free(core_workers[id].buf);
    core_workers[id].buf = NULL;
    return NULL;
}

static void core_pool_drop(void) {
    for (int i = 0; i < MAX_CORE_THREADS; ++i) {
        free(core_workers[i].out);
        core_workers[i].out = NULL;
        core_workers[i].out_len = core_workers[i].out_cap = 0;
    }
}

static int core_run_parallel(int want, void (*fn)(int)) {
    long ncpu = sysconf(_SC_NPROCESSORS_ONLN);
    int total = ncpu < 2 ? 1 : (ncpu > MAX_CORE_THREADS ? MAX_CORE_THREADS : (int)ncpu);
    int njobs = want < total ? want : total;
    if (njobs < 2)
        return 0;
    par_njobs = njobs;
    core_workers[0].guest = guest;
    core_workers[0].buf = buf;
    pthread_t th[MAX_CORE_THREADS];
    struct CliJob jobs[MAX_CORE_THREADS];
    int spawned = 1;
    for (int i = 1; i < njobs; ++i) {
        core_workers[i].guest = NULL;
        core_workers[i].buf = malloc(BLOCK);
        jobs[i].id = i;
        jobs[i].fn = fn;
        if (!core_workers[i].buf || pthread_create(&th[i], NULL, cli_worker_main, &jobs[i])) {
            free(core_workers[i].buf);
            core_workers[i].buf = NULL;
            break;
        }
        spawned++;
    }
    if (spawned < njobs) {
        for (int i = 1; i < spawned; ++i)
            pthread_join(th[i], NULL);
        return 0;
    }
    fn(0);
    for (int i = 1; i < njobs; ++i)
        pthread_join(th[i], NULL);
    return njobs;
}
#endif

static Guest *worker_guest(int id) {
    if (id == 0)
        return guest;
    if (!core_workers[id].guest) {
        uint8_t trap = 0;
        core_workers[id].guest = wtime_aot_new(NULL, NULL, 0, &trap);
    }
    return core_workers[id].guest;
}

static int w_call(Guest *g, const char *name, uint64_t arg, uint64_t *res) {
    uint8_t trap = 0;
    return wtime_aot_call_export(g, (const uint8_t *)name, strlen(name), arg, res, &trap);
}

static uint8_t *w_mem(Guest *g, uint64_t off, size_t len) {
    uint8_t *base = NULL;
    size_t size = 0;
    wtime_aot_mem_data(g, &base, &size);
    if (!base || off > size || len > size - off)
        return NULL;
    return base + off;
}

static ssize_t w_pread(int fd, uint8_t *dst, size_t len, off_t off) {
    size_t got = 0;
    while (got < len) {
        ssize_t n = pread(fd, dst + got, len - got, off + (off_t)got);
        if (n < 0 && errno == EINTR)
            continue;
        if (n < 0)
            return -1;
        if (n == 0)
            break;
        got += (size_t)n;
    }
    return (ssize_t)got;
}

static int w_find_nl(int fd, off_t size, off_t off, off_t *out) {
    uint8_t small[256];
    uint8_t *big = NULL;
    int first = 1;
    while (off < size) {
        uint8_t *p = first ? small : big;
        size_t cap = first ? sizeof small : 4096;
        if (!first && !big) {
            big = malloc(4096);
            if (!big)
                return -1;
            p = big;
        }
        first = 0;
        size_t want = (size_t)(size - off) < cap ? (size_t)(size - off) : cap;
        ssize_t n = w_pread(fd, p, want, off);
        if (n < 0) {
            free(big);
            return -1;
        }
        if (n == 0) {
            free(big);
            *out = size;
            return 0;
        }
        uint8_t *nl = memchr(p, '\n', (size_t)n);
        if (nl) {
            free(big);
            *out = off + (nl - p) + 1;
            return 0;
        }
        off += n;
    }
    free(big);
    *out = size;
    return 0;
}

static int w_append(struct CoreWorker *w, const uint8_t *src, size_t n) {
    if (!n)
        return 0;
    if (n > SIZE_MAX - w->out_len)
        return -1;
    size_t need = w->out_len + n;
    if (need > w->out_cap) {
        size_t cap = w->out_cap ? w->out_cap : 65536;
        while (cap < need) {
            if (cap > SIZE_MAX / 2) {
                cap = need;
                break;
            }
            cap *= 2;
        }
        uint8_t *next = realloc(w->out, cap);
        if (!next)
            return -1;
        w->out = next;
        w->out_cap = cap;
    }
    memcpy(w->out + w->out_len, src, n);
    w->out_len += n;
    return 0;
}

static int w_line_count_slice(Guest *g, const uint8_t *data, size_t n, uint64_t *lines) {
    uint64_t st[4] = {*lines, 0, 0, 0};
    uint32_t len = sizeof st;
    uint64_t ptr = 0;
    if (w_call(g, "squid:allocate", (len + 7u) & ~3u, &ptr))
        return -1;
    uint8_t *in = w_mem(g, ptr, 4 + len);
    if (!in)
        return -1;
    memcpy(in, &len, 4);
    memcpy(in + 4, st, sizeof st);
    if (wtime_aot_bind_ro_memory(g, 1, data, n))
        return -1;
    int rc = w_call(g, "line_count", ((uint64_t)n << 32) | ptr, &ptr);
    if (wtime_aot_unbind_ro_memory(g, 1) || rc)
        return -1;
    uint8_t *lp = w_mem(g, ptr, 4);
    if (!lp)
        return -1;
    memcpy(&len, lp, 4);
    if (len < sizeof st)
        return -1;
    uint8_t *out = w_mem(g, ptr + 4, len);
    if (!out)
        return -1;
    memcpy(st, out, sizeof st);
    uint64_t dummy = 0;
    if (w_call(g, "squid:finish_invocation", 0, &dummy) || w_call(g, "squid:reset", 0, &dummy))
        return -1;
    *lines = st[0];
    return 0;
}

static void job_line_count(int id) {
    struct CoreWorker *w = &core_workers[id];
    w->err = 0;
    w->count = 0;
    w->start = (off_t)((uint64_t)par_size * (uint64_t)id / (uint64_t)par_njobs);
    w->end = (off_t)((uint64_t)par_size * (uint64_t)(id + 1) / (uint64_t)par_njobs);
    Guest *g = worker_guest(id);
    if (!g) {
        w->err = 1;
        return;
    }
    off_t pos = w->start;
    uint64_t lines = 0;
    while (pos < w->end) {
        size_t want = (size_t)(w->end - pos) > BLOCK ? BLOCK : (size_t)(w->end - pos);
        ssize_t got = w_pread(par_fd, w->buf, want, pos);
        if (got < 0) {
            w->err = 1;
            return;
        }
        if (got == 0)
            break;
        if (w_line_count_slice(g, w->buf, (size_t)got, &lines)) {
            w->err = 1;
            return;
        }
        pos += got;
    }
    w->count = lines;
}

static void job_cut(int id) {
    struct CoreWorker *w = &core_workers[id];
    w->err = 0;
    w->out_len = 0;
    off_t nom_s = (off_t)((uint64_t)par_size * (uint64_t)id / (uint64_t)par_njobs);
    off_t nom_e = (off_t)((uint64_t)par_size * (uint64_t)(id + 1) / (uint64_t)par_njobs);
    if (id == 0)
        w->start = 0;
    else if (w_find_nl(par_fd, par_size, nom_s, &w->start)) {
        w->err = 1;
        return;
    }
    if (id + 1 == par_njobs)
        w->end = par_size;
    else if (w_find_nl(par_fd, par_size, nom_e, &w->end)) {
        w->err = 1;
        return;
    }
    if (w->start >= w->end)
        return;
    Guest *g = worker_guest(id);
    if (!g) {
        w->err = 1;
        return;
    }
    uint64_t st[4] = {par_arg0, par_arg1, 0, 0};
    off_t pos = w->start;
    while (pos < w->end) {
        size_t want = (size_t)(w->end - pos) > BLOCK ? BLOCK : (size_t)(w->end - pos);
        ssize_t got = w_pread(par_fd, w->buf, want, pos);
        if (got < 0) {
            w->err = 1;
            return;
        }
        if (got == 0)
            break;
        uint32_t len = sizeof st;
        uint64_t ptr = 0;
        if (w_call(g, "squid:allocate", (len + 7u) & ~3u, &ptr)) {
            w->err = 1;
            return;
        }
        uint8_t *in = w_mem(g, ptr, 4 + len);
        if (!in) {
            w->err = 1;
            return;
        }
        memcpy(in, &len, 4);
        memcpy(in + 4, st, sizeof st);
        if (wtime_aot_bind_ro_memory(g, 1, w->buf, (size_t)got)) {
            w->err = 1;
            return;
        }
        int rc = w_call(g, "cut", ((uint64_t)(size_t)got << 32) | ptr, &ptr);
        if (wtime_aot_unbind_ro_memory(g, 1) || rc) {
            w->err = 1;
            return;
        }
        uint8_t *lp = w_mem(g, ptr, 4);
        if (!lp) {
            w->err = 1;
            return;
        }
        memcpy(&len, lp, 4);
        if (len < sizeof st) {
            w->err = 1;
            return;
        }
        uint8_t *out = w_mem(g, ptr + 4, len);
        if (!out) {
            w->err = 1;
            return;
        }
        memcpy(st, out, sizeof st);
        if (st[3] == 1) {
            st[3] = 0;
            if (w_append(w, w->buf, (size_t)got)) {
                w->err = 1;
                return;
            }
        } else if (w_append(w, out + sizeof st, len - sizeof st)) {
            w->err = 1;
            return;
        }
        uint64_t dummy = 0;
        if (w_call(g, "squid:finish_invocation", 0, &dummy) || w_call(g, "squid:reset", 0, &dummy)) {
            w->err = 1;
            return;
        }
        pos += got;
    }
    if (id + 1 == par_njobs && st[2] != 0) {
        uint8_t lf = '\n';
        if (w_append(w, &lf, 1))
            w->err = 1;
    }
}

static void job_nl_count(int id) {
    struct CoreWorker *w = &core_workers[id];
    w->err = 0;
    w->count = 0;
    w->has_delim = 0;
    off_t nom_s = (off_t)((uint64_t)par_size * (uint64_t)id / (uint64_t)par_njobs);
    off_t nom_e = (off_t)((uint64_t)par_size * (uint64_t)(id + 1) / (uint64_t)par_njobs);
    if (id == 0)
        w->start = 0;
    else if (w_find_nl(par_fd, par_size, nom_s, &w->start)) {
        w->err = 1;
        return;
    }
    if (id + 1 == par_njobs)
        w->end = par_size;
    else if (w_find_nl(par_fd, par_size, nom_e, &w->end)) {
        w->err = 1;
        return;
    }
    if (w->start >= w->end)
        return;
    Guest *g = (par_arg0 && id + 1 < par_njobs) ? worker_guest(id) : NULL;
    if (par_arg0 && id + 1 < par_njobs && !g) {
        w->err = 1;
        return;
    }
    off_t pos = w->start;
    uint64_t lines = 0;
    uint8_t prev = '\n';
    while (pos < w->end) {
        size_t want = (size_t)(w->end - pos) > BLOCK ? BLOCK : (size_t)(w->end - pos);
        ssize_t got = w_pread(par_fd, w->buf, want, pos);
        if (got < 0) {
            w->err = 1;
            return;
        }
        if (got == 0)
            break;
        size_t n = (size_t)got;
        if ((prev == '\\' && w->buf[0] == ':') || memmem(w->buf, n, "\\:", 2)) {
            w->has_delim = 1;
            return;
        }
        if (id + 1 < par_njobs) {
            if (par_arg0) {
                if (w_line_count_slice(g, w->buf, n, &lines)) {
                    w->err = 1;
                    return;
                }
            } else {
                for (size_t i = 0; i < n; ++i) {
                    uint8_t ch = w->buf[i];
                    if (prev == '\n' && ch != '\n')
                        lines++;
                    prev = ch;
                }
            }
        }
        prev = w->buf[n - 1];
        pos += got;
    }
    w->count = lines;
}

static void job_nl_format(int id) {
    struct CoreWorker *w = &core_workers[id];
    w->err = 0;
    w->out_len = 0;
    if (w->start >= w->end)
        return;
    Guest *g = worker_guest(id);
    if (!g) {
        w->err = 1;
        return;
    }
    uint64_t st[4] = {w->start_line, par_arg0, 0, 0};
    off_t pos = w->start;
    while (pos < w->end) {
        size_t want = (size_t)(w->end - pos) > BLOCK ? BLOCK : (size_t)(w->end - pos);
        ssize_t got = w_pread(par_fd, w->buf, want, pos);
        if (got < 0) {
            w->err = 1;
            return;
        }
        if (got == 0)
            break;
        uint32_t len = sizeof st + (uint32_t)got;
        uint64_t ptr = 0;
        if (w_call(g, "squid:allocate", (len + 7u) & ~3u, &ptr)) {
            w->err = 1;
            return;
        }
        uint8_t *in = w_mem(g, ptr, 4 + len);
        if (!in) {
            w->err = 1;
            return;
        }
        memcpy(in, &len, 4);
        memcpy(in + 4, st, sizeof st);
        memcpy(in + 4 + sizeof st, w->buf, (size_t)got);
        if (w_call(g, "nl", ptr, &ptr)) {
            w->err = 1;
            return;
        }
        uint8_t *lp = w_mem(g, ptr, 4);
        if (!lp) {
            w->err = 1;
            return;
        }
        memcpy(&len, lp, 4);
        if (len < sizeof st) {
            w->err = 1;
            return;
        }
        uint8_t *out = w_mem(g, ptr + 4, len);
        if (!out) {
            w->err = 1;
            return;
        }
        memcpy(st, out, sizeof st);
        if (w_append(w, out + sizeof st, len - sizeof st)) {
            w->err = 1;
            return;
        }
        uint64_t dummy = 0;
        if (w_call(g, "squid:finish_invocation", 0, &dummy) || w_call(g, "squid:reset", 0, &dummy)) {
            w->err = 1;
            return;
        }
        pos += got;
    }
    if (id + 1 == par_njobs && st[2] != 0) {
        uint8_t lf = '\n';
        if (w_append(w, &lf, 1))
            w->err = 1;
    }
}

static int parallel_line_count(int fd, off_t size) {
    int want = (int)(size / (256 * 1024));
    if (want < 2)
        want = 2;
    par_fd = fd;
    par_size = size;
    int njobs = core_run_parallel(want, job_line_count);
    if (!njobs)
        return 0;
    uint64_t total = 0;
    for (int i = 0; i < njobs; ++i) {
        if (core_workers[i].err)
            longjmp(abort_command, 1);
        total += core_workers[i].count;
    }
    state[0] = total;
    return 1;
}

static void release_par_outputs(int njobs, int keep_small) {
    for (int i = 0; i < njobs; ++i) {
        if (!keep_small || core_workers[i].out_cap > 512 * 1024) {
            free(core_workers[i].out);
            core_workers[i].out = NULL;
            core_workers[i].out_cap = 0;
        }
        core_workers[i].out_len = 0;
    }
}

static int parallel_cut(int fd, off_t size, int keep_small) {
    int want = (int)(size / (256 * 1024));
    if (want < 2)
        want = 2;
    par_fd = fd;
    par_size = size;
    par_arg0 = state[0];
    par_arg1 = state[1];
    int njobs = core_run_parallel(want, job_cut);
    if (!njobs)
        return 0;
    for (int i = 0; i < njobs; ++i) {
        if (core_workers[i].err) {
            release_par_outputs(njobs, 0);
            longjmp(abort_command, 1);
        }
    }
    for (int i = 0; i < njobs; ++i) {
        if (core_workers[i].out_len)
            write_all(STDOUT_FILENO, core_workers[i].out, core_workers[i].out_len);
    }
    release_par_outputs(njobs, keep_small);
    return 1;
}

static int parallel_nl(int fd, off_t size, int keep_small) {
    int want = (int)(size / (256 * 1024));
    if (want < 2)
        want = 2;
    par_fd = fd;
    par_size = size;
    par_arg0 = state[1];
    int njobs = core_run_parallel(want, job_nl_count);
    if (!njobs)
        return 0;
    for (int i = 0; i < njobs; ++i) {
        if (core_workers[i].err)
            longjmp(abort_command, 1);
        if (core_workers[i].has_delim)
            return 0;
    }
    uint64_t acc = 0;
    for (int i = 0; i < njobs; ++i) {
        core_workers[i].start_line = acc;
        acc += core_workers[i].count;
    }
    if (!core_run_parallel(njobs, job_nl_format))
        return 0;
    for (int i = 0; i < njobs; ++i) {
        if (core_workers[i].err) {
            release_par_outputs(njobs, 0);
            longjmp(abort_command, 1);
        }
    }
    for (int i = 0; i < njobs; ++i) {
        if (core_workers[i].out_len)
            write_all(STDOUT_FILENO, core_workers[i].out, core_workers[i].out_len);
    }
    release_par_outputs(njobs, keep_small);
    return 1;
}

static void parallel_sed_skip(int fd, off_t size) {
    int want = (int)(size / (256 * 1024));
    if (want < 2)
        want = 2;
    par_fd = fd;
    par_size = size;
    int njobs = core_run_parallel(want, job_line_count);
    if (!njobs)
        return;
    for (int i = 0; i < njobs; ++i) {
        if (core_workers[i].err)
            longjmp(abort_command, 1);
    }
    off_t seek_pos = 0;
    for (int i = 0; i < njobs; ++i) {
        if (state[0] >= core_workers[i].count) {
            state[0] -= core_workers[i].count;
            seek_pos = core_workers[i].end;
        } else {
            break;
        }
    }
    if (seek_pos > 0 && lseek(fd, seek_pos, SEEK_SET) < 0)
        fail("seek");
}

static int sed_open_out;

// Each array has a four-byte length followed by the header and payload.
// Guest calls can move memory, so reacquire the pointer after every call.
static void process_buf(const char *name, const uint8_t *data, size_t n) {
#ifdef SQUID_MODULE
    struct Transform *entry = NULL;
    if (slot < SLOTS && n) {
        struct Transform **place = &recent[slot++];
        if (!*place)
            *place = calloc(1, sizeof **place);
        entry = *place;
        if (entry && entry->name && entry->input_len == n && !strcmp(entry->name, name) &&
            !memcmp(entry->before, state, sizeof state) && !memcmp(entry->input, data, n)) {
            memcpy(state, entry->after, sizeof state);
            if (entry->passthrough)
                write_all(STDOUT_FILENO, data, n);
            else
                write_all(STDOUT_FILENO, entry->output, entry->output_len);
            return;
        }
        if (entry) {
            entry->name = NULL;
            memcpy(entry->before, state, sizeof state);
        }
    }
#endif
    int cut = !strcmp(name, "cut");
    int is_sed = !strcmp(name, "sed");
    int borrow = cut || is_sed || !strcmp(name, "line_count");
    uint32_t len = sizeof state + (borrow ? 0 : n);
    uint64_t ptr = call("squid:allocate", (len + 7u) & ~3u);
    uint8_t *in = memory(ptr, 4 + len);
    memcpy(in, &len, 4);
    memcpy(in + 4, state, sizeof state);
    if (borrow) {
        // A trap aborts the command and drops the guest before freeing data.
        if (wtime_aot_bind_ro_memory(guest, 1, data, n)) {
            dprintf(STDERR_FILENO, "Failed to bind Squid input block\n");
            longjmp(abort_command, 1);
        }
        ptr = call(name, ((uint64_t)n << 32) | ptr);
        if (wtime_aot_unbind_ro_memory(guest, 1)) {
            dprintf(STDERR_FILENO, "Failed to release Squid input block\n");
            longjmp(abort_command, 1);
        }
    } else {
        memcpy(in + 4 + sizeof state, data, n);
        ptr = call(name, ptr);
    }
    memcpy(&len, memory(ptr, 4), 4);
    if (len < sizeof state) {
        dprintf(STDERR_FILENO, "Missing Squid stream state\n");
        longjmp(abort_command, 1);
    }
    uint8_t *out = memory(ptr + 4, len);
    memcpy(state, out, sizeof state);
    int passthrough = cut && state[3] == 1;
    if (passthrough) {
        state[3] = 0;
        write_all(STDOUT_FILENO, data, n);
    } else if (is_sed) {
        if (state[2] > state[3] || state[3] > n) {
            dprintf(STDERR_FILENO, "Invalid Squid sed slice\n");
            longjmp(abort_command, 1);
        }
        if (state[3] > state[2]) {
            write_all(STDOUT_FILENO, data + state[2], state[3] - state[2]);
            sed_open_out = data[state[3] - 1] != '\n';
        }
    } else {
        write_all(STDOUT_FILENO, out + sizeof state, len - sizeof state);
    }
#ifdef SQUID_MODULE
    if (entry && len - sizeof state <= sizeof entry->output) {
        entry->passthrough = passthrough;
        entry->input_len = n;
        entry->output_len = len - sizeof state;
        memcpy(entry->input, data, n);
        memcpy(entry->output, out + sizeof state, entry->output_len);
        memcpy(entry->after, state, sizeof state);
        // Only the three static operation names below outlive argv.
        entry->name = !strcmp(name, "nl") ? "nl" : !strcmp(name, "cut") ? "cut" : "line_count";
    }
#endif
    call("squid:finish_invocation", 0);
    call("squid:reset", 0);
}

static void process(const char *name, size_t n) { process_buf(name, buf, n); }

// In a UTF-8 locale GNU cut -c counts characters. The byte fast path
// is valid for ASCII only. Inspect exactly the data we'll process, and
// leave streams and larger files to the locale-aware original.
static void ascii_cut(int fd, off_t size) {
    if (size <= 0 || size > 2 * 1024 * 1024)
        delegate();
    size_t len = (size_t)size;
    snapshot = malloc(len + 1);
    if (!snapshot || pread(fd, snapshot, len + 1, 0) != size)
        delegate();
    unsigned char high = 0;
    for (size_t i = 0; i < len; ++i)
        high |= snapshot[i];
    if (high & 0x80)
        delegate();
    for (size_t at = 0; at < len; at += BLOCK) {
        size_t n = len - at < BLOCK ? len - at : BLOCK;
        process_buf("cut", snapshot + at, n);
    }
    process("cut", 0);
}

static void stream(int fd, const char *name, int is_pipe, int early_quit) {
    // Let Linux move unchanged bytes directly when the fd pair allows
    // it. Unsupported pairs retain the ordinary Squid stream path.
    if (!strcmp(name, "cat")) {
        for (;;) {
            ssize_t n = sendfile(STDOUT_FILENO, fd, NULL, 1 << 26);
            if (n == 0)
                return;
            if (n < 0 && errno != EINTR)
                break;
        }
    }
    int is_sed = !strcmp(name, "sed");
    sed_open_out = 0;
    // Short prefix and suffix requests usually fit in one small read.
    size_t block_size = ((!strcmp(name, "head") && state[0] <= 256) ||
                         (is_sed && state[0] < 256 && state[1] <= 256 - state[0]))
                            ? WINDOW
                            : BLOCK;
    size_t held = 0;
    for (;;) {
        size_t got = read_block(fd, buf + held, block_size - held);
        block_size = BLOCK;
        size_t n = held + got;
        held = 0;
        // A GNU nl section delimiter can be split across reads. Hold
        // only a possible delimiter at the beginning of a record.
        if (got && !strcmp(name, "nl") && buf[n - 1] != '\n') {
            size_t at = n;
            while (at && n - at < 7 && buf[at - 1] != '\n')
                --at;
            if (n - at <= 6 && (at || !state[2]) && buf[at] == '\\') {
                held = n - at;
                n = at;
                if (!n)
                    continue;
            }
        }
        if (n || !strcmp(name, "nl") || !strcmp(name, "cut"))
            process(name, n);
        if (held)
            memmove(buf, buf + n, held);
        if (!n || (!strcmp(name, "head") && !state[0])) {
            if (!n && is_sed && early_quit && state[1] == 1 && sed_open_out)
                write_all(STDOUT_FILENO, (const uint8_t *)"\n", 1);
            break;
        }
        if (is_sed && !state[1]) {
            if (!is_pipe || early_quit)
                break;
            while (read_block(fd, buf, BLOCK))
                ;
            break;
        }
    }
}

// Read only the suffix needed for a regular file. A pipe needs seekable
// backing, so spool it to an anonymous temporary file with bounded RAM.
static void tail(int fd) {
    off_t begin = lseek(fd, 0, SEEK_CUR);
    if (begin < 0) {
        // Most pipelines fit in one block. Delay opening a temporary file
        // until there is definitely more input.
        size_t used = 0;
        while (used < BLOCK) {
            size_t n = read_block(fd, buf + used, BLOCK - used);
            if (!n) {
                if (used) {
                    state[1] = 1;
                    process("tail", used);
                    if (state[2] > used)
                        longjmp(abort_command, 1);
                    write_all(STDOUT_FILENO, buf + state[2], used - state[2]);
                }
                return;
            }
            used += n;
        }
        spool = tmpfile();
        if (!spool)
            fail("tmpfile");
        write_all(fileno(spool), buf, used);
        size_t n;
        while ((n = read_block(fd, buf, BLOCK)))
            write_all(fileno(spool), buf, n);
        fd = fileno(spool);
        begin = 0;
    }
    off_t pos = lseek(fd, 0, SEEK_END);
    if (pos < 0)
        fail("seek");
    state[1] = 1;
    size_t window = state[0] <= 256 ? WINDOW : BLOCK;
    while (pos > begin && state[0]) {
        size_t n = (size_t)(pos - begin) > window ? window : (size_t)(pos - begin);
        window = BLOCK;
        pos -= n;
        if (lseek(fd, pos, SEEK_SET) < 0)
            fail("seek");
        for (size_t done = 0; done < n;) {
            size_t got = read_block(fd, buf + done, n - done);
            if (!got) {
                dprintf(STDERR_FILENO, "Input shortened during tail\n");
                longjmp(abort_command, 1);
            }
            done += got;
        }
        process("tail", n);
    }
    if (lseek(fd, pos + state[2], SEEK_SET) < 0)
        fail("seek");
    stream(fd, "cat", 0, 0);
}

static int parse_u64(const char *s, const char **end, uint64_t *out) {
    if (*s < '0' || *s > '9')
        return 0;
    errno = 0;
    char *stop = NULL;
    uint64_t n = strtoull(s, &stop, 10);
    if (errno || stop == s)
        return 0;
    *end = stop;
    *out = n;
    return 1;
}

// Accept pure line-range prints: Ap, A,Bp, A,$p, A,+Np, and optional ;Cq.
// quit_mode: 0 = no quit (drain pipes), 1 = quit at last, 2 = quit after last (files only).
static int parse_sed_expr(const char *p, uint64_t *first, uint64_t *last, int *quit_mode) {
    uint64_t a = 0, b = 0;
    if (!parse_u64(p, &p, &a) || a == 0)
        return 0;
    if (*p == 'p') {
        p++;
        b = a;
    } else if (*p == ',') {
        p++;
        if (*p == '$') {
            p++;
            if (*p != 'p')
                return 0;
            p++;
            b = UINT64_MAX;
        } else if (*p == '+') {
            uint64_t delta = 0;
            p++;
            if (!parse_u64(p, &p, &delta) || delta >= UINT64_MAX - a || *p != 'p')
                return 0;
            p++;
            b = a + delta;
        } else {
            if (!parse_u64(p, &p, &b) || b < a || b == UINT64_MAX || *p != 'p')
                return 0;
            p++;
        }
    } else {
        return 0;
    }
    *quit_mode = 0;
    if (*p == ';') {
        uint64_t q = 0;
        p++;
        while (*p == ' ')
            p++;
        if (!parse_u64(p, &p, &q) || q == 0 || *p != 'q')
            return 0;
        p++;
        if (b == UINT64_MAX) {
            if (q < a)
                return 0;
            b = q;
            *quit_mode = 1;
        } else if (q == b) {
            *quit_mode = 1;
        } else if (q > b) {
            *quit_mode = 2;
        } else if (q >= a) {
            b = q;
            *quit_mode = 1;
        } else {
            return 0;
        }
    }
    if (*p != '\0')
        return 0;
    *first = a;
    *last = b;
    return 1;
}

static uint64_t decimal(const char *s, char **end) {
    if (*s < '0' || *s > '9')
        usage(2);
    errno = 0;
    uint64_t n = strtoull(s, end, 10);
    if (errno)
        usage(2);
    return n;
}

static int run(int argc, char **argv) {
    const char *name = basename(argv[0]);
    if (!strcmp(name, "squid-tools")) {
        if (argc < 2)
            usage(2);
        name = *++argv;
        argc--;
    }
    if (!strcmp(name, "--help") || (argc > 1 && !strcmp(argv[1], "--help")))
        usage(0);
    int is_cat = !strcmp(name, "cat"), is_wc = !strcmp(name, "wc");
    int lines = !strcmp(name, "head") || !strcmp(name, "tail");
    int is_cut = !strcmp(name, "cut"), is_nl = !strcmp(name, "nl");
    int is_sed = !strcmp(name, "sed");
    if (!(is_cat || is_wc || lines || is_cut || is_nl || is_sed))
        usage(2);
    if (lines)
        state[0] = 10;
    // Historical coreutils spelling, e.g. head -40.
    int index = 1;
    if (lines && argc > 1 && argv[1][0] == '-' && argv[1][1] >= '0' && argv[1][1] <= '9') {
        char *end;
        state[0] = decimal(argv[1] + 1, &end);
        if (*end)
            usage(2);
        index++;
    }
    // Local option parsing keeps the shell's getopt state untouched.
    unsigned flags = 0;
    int chars = 0, saw_end_opts = 0;
    int sed_quiet = 0, sed_quit_mode = 0;
    const char *sed_expr = NULL;
    while (index < argc && argv[index][0] == '-' && argv[index][1]) {
        const char *arg = argv[index++] + 1;
        if (!strcmp(arg, "-")) {
            saw_end_opts = 1;
            break;
        }
        if (is_wc) {
            for (; *arg; ++arg) {
                if (*arg != 'l' && *arg != 'w' && *arg != 'c')
                    usage(2);
                flags |= *arg == 'l' ? 1 : *arg == 'w' ? 2 : 4;
            }
            continue;
        }
        if (is_sed) {
            if (!strcmp(arg, "-quiet") || !strcmp(arg, "-silent")) {
                sed_quiet = 1;
                continue;
            }
            for (; *arg; ++arg) {
                if (*arg == 'n') {
                    sed_quiet = 1;
                } else if (*arg == 'e') {
                    if (sed_expr)
                        usage(2);
                    if (arg[1]) {
                        sed_expr = arg + 1;
                    } else {
                        if (index >= argc)
                            usage(2);
                        sed_expr = argv[index++];
                    }
                    break;
                } else {
                    usage(2);
                }
            }
            continue;
        }
        char opt = *arg++;
        if (!*arg) {
            if (index >= argc)
                usage(2);
            arg = argv[index++];
        }
        char *end;
        if (lines && opt == 'n') {
            state[0] = decimal(arg, &end);
            if (*end)
                usage(2);
        } else if (is_cut && (opt == 'b' || opt == 'c')) {
            if (compatible && state[0])
                delegate();
            chars = opt == 'c';
            state[0] = state[1] = decimal(arg, &end);
            if (*end == '-') {
                end++;
                int open_end = !*end;
                state[1] = open_end ? UINT64_MAX : decimal(end, &end);
                if (compatible && !open_end && state[1] > INT64_MAX)
                    delegate();
            }
            if (*end || !state[0] || state[0] > state[1])
                usage(2);
        } else if (is_nl && opt == 'b' && !strcmp(arg, "a")) {
            state[1] = 1;
        } else
            usage(2);
    }
    if (is_sed) {
        if (!sed_quiet)
            usage(2);
        if (!sed_expr) {
            if (index >= argc)
                usage(2);
            sed_expr = argv[index++];
        }
        if (!saw_end_opts && index < argc && argv[index][0] == '-' && argv[index][1])
            usage(2);
        uint64_t first = 0, last = 0;
        if (!parse_sed_expr(sed_expr, &first, &last, &sed_quit_mode))
            usage(2);
        state[0] = first - 1;
        state[1] = last == UINT64_MAX ? UINT64_MAX : (last - first + 1);
    }
    if ((!is_cat && argc - index > 1) || (is_cut && !state[0]))
        usage(2);
    if (is_wc && flags == 1)
        name = "line_count";
    if (compatible) {
        if (argc - index > 1 || getenv("POSIXLY_CORRECT"))
            delegate();
        if (is_wc && flags != 1 && flags != 4)
            delegate();
        if (chars || is_sed) {
            const char *locale = ctype_locale();
            if (!strcmp(locale, "C") || !strcmp(locale, "POSIX"))
                chars = 0;
            else if (!strcasestr(locale, "utf-8") && !strcasestr(locale, "utf8"))
                delegate();
        }
        if (is_cut && state[0] > INT64_MAX)
            delegate();
    }
    uint8_t trap = 0;
    if (!guest)
        guest = wtime_aot_new(NULL, NULL, 0, &trap);
    if (!guest) {
        dprintf(STDERR_FILENO, "Squid initialization failed (trap %u)\n", trap);
        return 1;
    }
    struct stat dest;
    if (fstat(STDOUT_FILENO, &dest)) {
        if (compatible)
            delegate();
        fail("stdout");
    }
    if (compatible && S_ISCHR(dest.st_mode) && dest.st_rdev != makedev(1, 3) &&
        !isatty(STDOUT_FILENO))
        delegate();
    do {
        const char *path = argv[index];
        int use_stdin = !path || !strcmp(path, "-");
        if (compatible && !use_stdin) {
            struct stat check;
            if (stat(path, &check) || !S_ISREG(check.st_mode) || check.st_size == 0)
                delegate();
            if (is_wc && strchr(path, '\n'))
                delegate();
        }
        int fd = use_stdin ? STDIN_FILENO : open(path, O_RDONLY);
        if (!use_stdin)
            opened = fd;
        if (fd < 0) {
            if (compatible)
                delegate();
            fail(path);
        }
        struct stat source;
        if (fstat(fd, &source)) {
            if (compatible)
                delegate();
            fail("input");
        }
        if (compatible && use_stdin && !S_ISFIFO(source.st_mode))
            delegate();
        if (is_sed && use_stdin && sed_quit_mode == 2)
            usage(2);
        if (S_ISREG(source.st_mode) && source.st_dev == dest.st_dev &&
            source.st_ino == dest.st_ino) {
            if (compatible)
                delegate();
            dprintf(STDERR_FILENO, "Input and output are the same file\n");
            return 1;
        }
#ifdef SQUID_MODULE
        slot = SLOTS;
        if (compatible && !use_stdin && (is_nl || is_cut || (is_wc && flags == 1))) {
            const char *mode = getenv("SQUID_TOOLS_CACHE");
            if (mode && !strcmp(mode, "0"))
                clear_transforms();
            else
                slot = 0;
        }
#endif
        int reg = !use_stdin && S_ISREG(source.st_mode);
        int cache_enabled = 0, uncached = 1;
#ifdef SQUID_MODULE
        cache_enabled = slot < SLOTS;
        uncached = !cache_enabled || source.st_size > 6 * 1024 * 1024;
#endif
        if (compatible && chars) {
            if (use_stdin)
                delegate();
            ascii_cut(fd, source.st_size);
        } else if (is_wc && flags == 4 && reg && source.st_size > 0) {
            state[2] = source.st_size;
        } else if (is_nl && reg && uncached &&
                   source.st_size >=
#ifdef SQUID_MODULE
                       CORE_PAR_MIN
#else
                       2 * 1024 * 1024
#endif
                   && parallel_nl(fd, source.st_size, cache_enabled)) {
            ;
        } else if (is_cut && reg &&
                   source.st_size >=
#ifdef SQUID_MODULE
                       (uncached ? CORE_PAR_MIN : 1024 * 1024)
#else
                       4 * 1024 * 1024
#endif
                   && parallel_cut(fd, source.st_size, cache_enabled)) {
            ;
        } else if (is_wc && flags == 1 && reg &&
                   source.st_size >=
#ifdef SQUID_MODULE
                       1024 * 1024
#else
                       4 * 1024 * 1024
#endif
                   && parallel_line_count(fd, source.st_size)) {
            ;
        } else if (!lines || state[0]) {
            if (is_sed && reg && source.st_size >= 1024 * 1024 && state[0] >= 8000)
                parallel_sed_skip(fd, source.st_size);
            if (!strcmp(name, "tail"))
                tail(fd);
            else
                stream(fd, name, !reg, sed_quit_mode == 1);
        }
        if (!use_stdin) {
            close(fd);
            opened = -1;
        }
        if (is_wc) {
            if (!flags)
                flags = 7;
            int width = 1;
            if (flags & (flags - 1)) {
                if (S_ISREG(source.st_mode)) {
                    for (off_t size = source.st_size; size >= 10; size /= 10)
                        width++;
                } else
                    width = 7;
            }
            char counts[96];
            int len = 0;
            for (int i = 0; i < 3; i++) {
                if (flags & (1u << i)) {
                    len += snprintf(counts + len, sizeof counts - len, "%s%*" PRIu64,
                                    len ? " " : "", width, state[i]);
                }
            }
            if (path)
                counts[len++] = ' ';
            write_all(STDOUT_FILENO, (uint8_t *)counts, len);
            if (path)
                write_all(STDOUT_FILENO, (const uint8_t *)path, strlen(path));
            write_all(STDOUT_FILENO, (const uint8_t *)"\n", 1);
        }
    } while (++index < argc);
    return 0;
}

void squid_core_drop(void) {
    core_pool_drop();
#ifdef SQUID_MODULE
    clear_transforms();
#endif
    if (guest)
        wtime_aot_drop(guest);
    guest = NULL;
}

int squid_core(int argc, char **argv, int compat) {
    compatible = compat;
    memset(state, 0, sizeof state);
    opened = -1;
    spool = NULL;
    snapshot = NULL;
    int status;
    switch (setjmp(abort_command)) {
    case 0:
        status = run(argc, argv);
        break;
    case 1:
        squid_core_drop();
        status = 1;
        break;
    case DELEGATE:
        status = DELEGATE;
        break;
    case 2:
        status = 2;
        break;
    default:
        status = 0;
        break; // --help
    }
    free(snapshot);
    if (opened >= 0)
        close(opened);
    if (spool)
        fclose(spool);
    return status;
}

#ifndef SQUID_MODULE
// Skip our own aliases even when the build directory leads PATH.
int main(int argc, char **argv) {
    const char *tool = basename(argv[0]);
    if (!strcmp(tool, "squid-tools"))
        return squid_core(argc, argv, 0);
    int status = squid_core(argc, argv, 1);
    if (status != DELEGATE)
        return status;
    struct stat self, target;
    const char *path = getenv("PATH");
    if (stat("/proc/self/exe", &self) || !path)
        return 127;
    char *dirs = strdup(path), *rest = dirs, *dir;
    char file[PATH_MAX];
    argv[0] = (char *)tool;
    while ((dir = strsep(&rest, ":"))) {
        int n = snprintf(file, sizeof file, "%s/%s", *dir ? dir : ".", tool);
        if (n < 0 || (size_t)n >= sizeof file || stat(file, &target))
            continue;
        if (target.st_dev != self.st_dev || target.st_ino != self.st_ino)
            execv(file, argv);
    }
    free(dirs);
    dprintf(STDERR_FILENO, "%s: original tool not found on PATH\n", tool);
    return 127;
}
#endif
