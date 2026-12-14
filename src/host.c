// Linux host for Squid ABI 8. Keep file descriptors and OS errors here.
// All byte selection, line boundaries and counters live in tools.sq.
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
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

enum { BLOCK = 32768 };
static Guest *guest;
static uint64_t state[4];
static uint8_t buf[BLOCK];

static void fail(const char *what) {
    perror(what);
    exit(1);
}

static void usage(int status) {
    fputs("Usage: squid-tools COMMAND [OPTIONS] [FILE]\n"
          "  cat  [FILE ...]     concatenate files\n"
          "  wc   [-lwc]         count lines, words, bytes\n"
          "  head [-n COUNT]     first lines (default 10)\n"
          "  tail [-n COUNT]     last lines (default 10)\n"
          "  nl   [-ba]          number nonempty lines, or all lines\n"
          "  cut  -b/-c N[-M]    select a byte or inclusive range per line\n"
          "With no file or with -, read standard input.\n",
          status ? stderr : stdout);
    exit(status);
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
        fprintf(stderr, "%s failed (trap %u)\n", name, trap);
        exit(1);
    }
    return result;
}

static uint8_t *memory(uint64_t offset, size_t length) {
    uint8_t *base;
    size_t size;
    wtime_aot_mem_data(guest, &base, &size);
    if (!base || offset > size || length > size - offset) {
        fputs("Invalid Squid memory range\n", stderr);
        exit(1);
    }
    return base + offset;
}

// Each array has a four-byte length followed by the header and payload.
// Guest calls can move memory, so reacquire the pointer after every call.
static void process(const char *name, size_t n) {
    uint32_t len = sizeof state + n;
    uint64_t ptr = call("squid:allocate", (len + 7u) & ~3u);
    uint8_t *in = memory(ptr, 4 + len);
    memcpy(in, &len, 4);
    memcpy(in + 4, state, sizeof state);
    memcpy(in + 4 + sizeof state, buf, n);
    ptr = call(name, ptr);
    memcpy(&len, memory(ptr, 4), 4);
    if (len < sizeof state) {
        fputs("Missing Squid stream state\n", stderr);
        exit(1);
    }
    uint8_t *out = memory(ptr + 4, len);
    memcpy(state, out, sizeof state);
    write_all(STDOUT_FILENO, out + sizeof state, len - sizeof state);
    call("squid:finish_invocation", 0);
    call("squid:reset", 0);
}

static void stream(int fd, const char *name) {
    for (;;) {
        size_t n = read_block(fd, buf, BLOCK);
        process(name, n);
        if (!n || (!strcmp(name, "head") && !state[0]))
            break;
    }
}

// Read only the suffix needed for a regular file. A pipe needs seekable
// backing, so spool it to an anonymous temporary file with bounded RAM.
static void tail(int fd) {
    FILE *spool = NULL;
    off_t begin = lseek(fd, 0, SEEK_CUR);
    if (begin < 0) {
        spool = tmpfile();
        if (!spool)
            fail("tmpfile");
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
    while (pos > begin && state[0]) {
        size_t n = pos - begin > BLOCK ? BLOCK : (size_t)(pos - begin);
        pos -= n;
        if (lseek(fd, pos, SEEK_SET) < 0)
            fail("seek");
        for (size_t done = 0; done < n;) {
            size_t got = read_block(fd, buf + done, n - done);
            if (!got) {
                fputs("Input shortened during tail\n", stderr);
                exit(1);
            }
            done += got;
        }
        process("tail", n);
    }
    if (lseek(fd, pos + state[2], SEEK_SET) < 0)
        fail("seek");
    stream(fd, "cat");
    if (spool)
        fclose(spool);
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

int main(int argc, char **argv) {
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
    if (lines && argc > 1 && argv[1][0] == '-' && argv[1][1] >= '0' && argv[1][1] <= '9') {
        char *end;
        state[0] = decimal(argv[1] + 1, &end);
        if (*end)
            usage(2);
        optind = 2;
    }
    unsigned flags = 0;
    int opt;
    while ((opt = getopt(argc, argv, is_cut ? "+b:c:" : "+lwcn:b:")) != -1) {
        char *end;
        if (is_wc && (opt == 'l' || opt == 'w' || opt == 'c')) {
            flags |= opt == 'l' ? 1 : opt == 'w' ? 2 : 4;
        } else if (lines && opt == 'n') {
            state[0] = decimal(optarg, &end);
            if (*end)
                usage(2);
        } else if (is_cut && (opt == 'b' || opt == 'c')) {
            state[0] = state[1] = decimal(optarg, &end);
            if (*end == '-') {
                end++;
                state[1] = *end ? decimal(end, &end) : UINT64_MAX;
            }
            if (*end || !state[0] || state[0] > state[1])
                usage(2);
        } else if (is_nl && opt == 'b' && !strcmp(optarg, "a")) {
            state[1] = 1;
        } else
            usage(2);
    }
    if ((!is_cat && argc - optind > 1) || (is_cut && !state[0]))
        usage(2);
    if (is_wc && flags == 1)
        name = "line_count";
    uint8_t trap = 0;
    guest = wtime_aot_new(NULL, NULL, 0, &trap);
    if (!guest) {
        fprintf(stderr, "Squid initialization failed (trap %u)\n", trap);
        return 1;
    }
    struct stat dest;
    if (fstat(STDOUT_FILENO, &dest))
        fail("stdout");
    do {
        const char *path = argv[optind];
        int use_stdin = !path || !strcmp(path, "-");
        int fd = use_stdin ? STDIN_FILENO : open(path, O_RDONLY);
        if (fd < 0)
            fail(path);
        struct stat source;
        if (fstat(fd, &source))
            fail("input");
        if (S_ISREG(source.st_mode) && source.st_dev == dest.st_dev &&
            source.st_ino == dest.st_ino) {
            fputs("Input and output are the same file\n", stderr);
            return 1;
        }
        if (!lines || state[0]) {
            if (!strcmp(name, "tail"))
                tail(fd);
            else
                stream(fd, name);
        }
        if (!use_stdin)
            close(fd);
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
            const char *sep = "";
            for (int i = 0; i < 3; i++) {
                if (flags & (1u << i)) {
                    printf("%s%*" PRIu64, sep, width, state[i]);
                    sep = " ";
                }
            }
            if (path)
                printf(" %s", path);
            if (putchar('\n') == EOF || fflush(stdout))
                fail("stdout");
        }
    } while (++optind < argc);
    wtime_aot_drop(guest);
}
