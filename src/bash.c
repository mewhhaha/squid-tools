// Thin GNU Bash loadable-builtin adapter for Squid Tools.
// Reuses the exact same squid_core / squid_search entry points as zsh.c.
#define _GNU_SOURCE 1
#include <dlfcn.h>
#include <errno.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

#define HAVE_CONFIG_H
#define SHELL
#include <builtins.h>
#include <command.h>
#include <variables.h>

extern char **environ;

#ifdef SQUID_SEARCH
extern int squid_search(int, char **, int);
extern void squid_search_drop(void);
#else
extern int squid_core(int, char **, int);
extern void squid_core_drop(void);
#endif

static int loaded_count;

// Resolve the installed original binary on PATH, skipping any copy inside our
// own sibling ../bin directory so delegation can never loop back into itself.
static int find_original(const char *tool, char *out, size_t out_sz, char **envp) {
    const char *path = NULL;
    for (char **e = envp; e && *e; ++e) {
        if (!strncmp(*e, "PATH=", 5)) {
            path = *e + 5;
            break;
        }
    }
    if (!path || !*path)
        return 0;

    struct stat own_bin;
    int has_own = 0;
    Dl_info info;
    if (dladdr((void *)find_original, &info) && info.dli_fname) {
        char self_dir[PATH_MAX];
        if (strlen(info.dli_fname) < sizeof self_dir) {
            strcpy(self_dir, info.dli_fname);
            char *slash = strrchr(self_dir, '/');
            if (slash) {
                *slash = '\0';
                char own_path[PATH_MAX];
                int n = snprintf(own_path, sizeof own_path, "%s/../bin/%s", self_dir, tool);
                if (n > 0 && (size_t)n < sizeof own_path && !stat(own_path, &own_bin))
                    has_own = 1;
            }
        }
    }

    char *dirs = strdup(path);
    if (!dirs)
        return 0;
    char *rest = dirs, *dir;
    struct stat st;
    int found = 0;
    while ((dir = strsep(&rest, ":"))) {
        int n = snprintf(out, out_sz, "%s/%s", *dir ? dir : ".", tool);
        if (n < 0 || (size_t)n >= out_sz)
            continue;
        if (stat(out, &st) || !S_ISREG(st.st_mode) || access(out, X_OK))
            continue;
        if (has_own && st.st_dev == own_bin.st_dev && st.st_ino == own_bin.st_ino)
            continue;
        found = 1;
        break;
    }
    free(dirs);
    return found;
}

static int delegate_exec(const char *tool, char **argv, char **envp) {
    char bin[PATH_MAX];
    if (!find_original(tool, bin, sizeof bin, envp)) {
        dprintf(STDERR_FILENO, "%s: original tool not found on PATH\n", tool);
        return 127;
    }
    pid_t pid = fork();
    if (pid < 0) {
        dprintf(STDERR_FILENO, "%s: fork: %s\n", tool, strerror(errno));
        return 126;
    }
    if (pid == 0) {
        argv[0] = (char *)tool;
        execve(bin, argv, envp);
        dprintf(STDERR_FILENO, "%s: %s: %s\n", tool, bin, strerror(errno));
        _exit(127);
    }
    int status = 0;
    while (waitpid(pid, &status, 0) < 0) {
        if (errno != EINTR)
            return 1;
    }
    if (WIFEXITED(status))
        return WEXITSTATUS(status);
    if (WIFSIGNALED(status))
        return 128 + WTERMSIG(status);
    return 1;
}

static int invoke(const char *tool, WORD_LIST *list, int compat) {
    static int busy;
    if (busy) {
        dprintf(STDERR_FILENO, "%s: recursive invocation\n", tool);
        return 2;
    }
    int argc = 1;
    for (WORD_LIST *w = list; w; w = w->next)
        argc++;
    char *stack_argv[32];
    char **argv = argc + 1 <= 32 ? stack_argv : malloc((size_t)(argc + 1) * sizeof(*argv));
    if (!argv)
        return 2;
    argv[0] = (char *)tool;
    int i = 1;
    for (WORD_LIST *w = list; w; w = w->next)
        argv[i++] = w->word ? w->word->word : "";
    argv[argc] = NULL;

    fflush(stdout);
    fflush(stderr);
    maybe_make_export_env();
    char **envp = export_env ? export_env : environ;
    char **saved_environ = environ;
    environ = envp;

    busy = 1;
#ifdef SQUID_SEARCH
    int status_code = squid_search(argc, argv, compat);
#else
    int status_code = squid_core(argc, argv, compat);
#endif
    busy = 0;
    environ = saved_environ;

    if (compat && status_code == 125)
        status_code = delegate_exec(tool, argv, envp);

    if (argv != stack_argv)
        free(argv);
    return status_code;
}

static int on_load(char *name) {
    (void)name;
    loaded_count++;
    return 1;
}

static void on_unload(char *name) {
    (void)name;
    if (loaded_count > 0 && --loaded_count == 0) {
#ifdef SQUID_SEARCH
        squid_search_drop();
#else
        squid_core_drop();
#endif
    }
}

#define BASH_TOOL(sym, name)                                                                       \
    static int sym##_fn(WORD_LIST *list) { return invoke(name, list, 1); }                         \
    static int sq_##sym##_fn(WORD_LIST *list) { return invoke(name, list, 0); }                    \
    static char *const sym##_doc[] = {"Squid Tools " name " builtin.", NULL};                      \
    int sym##_builtin_load(char *s) { return on_load(s); }                                         \
    void sym##_builtin_unload(char *s) { on_unload(s); }                                           \
    int sq_##sym##_builtin_load(char *s) { return on_load(s); }                                    \
    void sq_##sym##_builtin_unload(char *s) { on_unload(s); }                                      \
    struct builtin sym##_struct = {name, sym##_fn, BUILTIN_ENABLED, sym##_doc, name, 0};           \
    struct builtin sq_##sym##_struct = {"sq_" name,   sq_##sym##_fn, BUILTIN_ENABLED,              \
                                        sym##_doc,    "sq_" name,    0};

#ifdef SQUID_SEARCH
BASH_TOOL(rg, "rg")
BASH_TOOL(grep, "grep")
#else
BASH_TOOL(cat, "cat")
BASH_TOOL(head, "head")
BASH_TOOL(tail, "tail")
BASH_TOOL(cut, "cut")
BASH_TOOL(nl, "nl")
BASH_TOOL(wc, "wc")
BASH_TOOL(sed, "sed")
#endif
