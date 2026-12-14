// Linux host for Squid ABI 8. Keep file descriptors and OS errors here.
// All byte selection, line boundaries and counters live in tools.sq.
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <limits.h>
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
    int borrow = cut || !strcmp(name, "line_count");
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

static void stream(int fd, const char *name) {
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
    // Short prefix and suffix requests usually fit in one small read.
    size_t block_size = !strcmp(name, "head") && state[0] <= 256 ? WINDOW : BLOCK;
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
        if (!n || (!strcmp(name, "head") && !state[0]))
            break;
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
    stream(fd, "cat");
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
    if (!(is_cat || is_wc || lines || is_cut || is_nl))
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
    int chars = 0;
    while (index < argc && argv[index][0] == '-' && argv[index][1]) {
        const char *arg = argv[index++] + 1;
        if (!strcmp(arg, "-"))
            break;
        if (is_wc) {
            for (; *arg; ++arg) {
                if (*arg != 'l' && *arg != 'w' && *arg != 'c')
                    usage(2);
                flags |= *arg == 'l' ? 1 : *arg == 'w' ? 2 : 4;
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
    if ((!is_cat && argc - index > 1) || (is_cut && !state[0]))
        usage(2);
    if (is_wc && flags == 1)
        name = "line_count";
    if (compatible) {
        if (argc - index > 1 || getenv("POSIXLY_CORRECT"))
            delegate();
        if (is_wc && flags != 1 && flags != 4)
            delegate();
        if (chars) {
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
        if (compatible && chars) {
            if (use_stdin)
                delegate();
            ascii_cut(fd, source.st_size);
        } else if (is_wc && flags == 4 && !use_stdin && S_ISREG(source.st_mode) &&
                   source.st_size > 0) {
            state[2] = source.st_size;
        } else if (!lines || state[0]) {
            if (!strcmp(name, "tail"))
                tail(fd);
            else
                stream(fd, name);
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
