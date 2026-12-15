// One thin module per Wtime guest. Keep the two sets of generated
// symbols local to their own shared libraries.
#define MODULE
#define IMPORTING_MODULE_zshQsmain
#include "zsh.mdh"

#ifdef SQUID_SEARCH
extern int squid_search(int, char **, int);
extern void squid_search_drop(void);
#else
extern int squid_core(int, char **, int);
extern void squid_core_drop(void);
#endif

static int invoke(char *name, char **args, Options opts, int id) {
    // A shell trap can try to run another command during an invocation.
    static int busy;
    if (busy) {
        zwarnnam(name, "recursive invocation");
        return 2;
    }
    int argc = 1;
    for (char **s = args; *s; ++s)
        ++argc;
    char **argv = zhalloc((argc + 1) * sizeof(*argv));
    argv[0] = id ? name : name + 3; // strip sq- for the prefixed commands
    argv[argc] = NULL;
    for (int i = 1; i < argc; ++i) {
        int n;
        argv[i] = unmetafy(dupstring(args[i - 1]), &n);
        if (strlen(argv[i]) != (size_t)n) {
            zwarnnam(name, "NUL in argument");
            return 2;
        }
    }
    busy = 1;
#ifdef SQUID_SEARCH
    int status_code = squid_search(argc, argv, id);
#else
    int status_code = squid_core(argc, argv, id);
#endif
    busy = 0;
    if (id && status_code == 125) {
        Shfunc original = getshfunc("_squid_tools_original");
        if (!original) {
            zwarnnam(name, "load aliases.zsh to enable fallback");
            return 127;
        }
        // Pass the shell's original metafied words. Never reconstruct
        // or evaluate a command string from user input.
        LinkList words = newlinklist();
        addlinknode(words, dupstring("_squid_tools_original"));
        addlinknode(words, dupstring(name));
        for (char **s = args; *s; ++s)
            addlinknode(words, dupstring(*s));
        return doshfunc(original, words, 1);
    }
    return status_code;
}

#define TOOL(name)                                                                                 \
    BUILTIN("sq-" name, BINF_HANDLES_OPTS, invoke, 0, -1, 0, NULL, NULL),                          \
        BUILTIN(name, BINF_HANDLES_OPTS, invoke, 0, -1, 1, NULL, NULL)
static struct builtin tools[] = {
#ifdef SQUID_SEARCH
    TOOL("rg"), TOOL("grep"),
#else
    TOOL("cat"), TOOL("head"), TOOL("tail"), TOOL("cut"), TOOL("nl"), TOOL("wc"), TOOL("sed"),
#endif
};
static struct features features = {.bn_list = tools, .bn_size = sizeof(tools) / sizeof(*tools)};

int setup_(Module m) { return 0; }
int features_(Module m, char ***p) {
    *p = featuresarray(m, &features);
    return 0;
}
int enables_(Module m, int **p) { return handlefeatures(m, &features, p); }
int boot_(Module m) { return 0; }
int cleanup_(Module m) { return setfeatureenables(m, &features, NULL); }
int finish_(Module m) {
#ifdef SQUID_SEARCH
    squid_search_drop();
#else
    squid_core_drop();
#endif
    return 0;
}
