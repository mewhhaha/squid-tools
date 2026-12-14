mod scanner;

use ignore::{WalkBuilder, overrides::OverrideBuilder};
use memchr::{memchr, memchr_iter, memrchr};
use regex::bytes::{Regex, RegexBuilder};
use std::cell::RefCell;
use std::ffi::{CStr, OsString, c_char};
use std::fs::File;
use std::io::{self, BufRead, BufReader, IsTerminal, Write};
use std::os::fd::AsFd;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::{ffi::OsStrExt, fs::FileTypeExt};
use std::path::{Path, PathBuf};

const HELP: &str = "Usage: rg [OPTIONS] PATTERN [PATH ...]
       rg --files [OPTIONS] [PATH ...]
  -n/-N     show/hide line numbers
  -H/-I     show/hide filenames
  -F        match fixed strings
  -i        ignore case
  -l/-c/-q  list matching files, count matching lines, or stay quiet
  -m N      stop after N matches per file
  -g GLOB   include or exclude paths (repeatable)
  -e EXPR   supply a pattern starting with '-'
  -a        search binary files as text
  --hidden  include hidden files
  --no-ignore  disable ignore rules
  --sort path  sort directory entries";

#[derive(Default)]
struct Options {
    numbers: bool,
    filenames: Option<bool>,
    fixed: bool,
    insensitive: bool,
    list: bool,
    count: bool,
    quiet: bool,
    files: bool,
    text: bool,
    hidden: bool,
    no_ignore: bool,
    sort: bool,
    limit: Option<usize>,
    pattern: Option<String>,
    paths: Vec<PathBuf>,
    globs: Vec<String>,
}

fn invalid(s: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, s.to_string())
}

fn options(mut args: impl Iterator<Item = OsString>) -> io::Result<Option<Options>> {
    let mut opts = Options::default();
    let mut positional = false;
    while let Some(arg) = args.next() {
        if positional || arg == "-" || !arg.as_bytes().starts_with(b"-") {
            if !opts.files && opts.pattern.is_none() {
                opts.pattern = Some(
                    arg.into_string()
                        .map_err(|_| invalid("expected UTF-8 pattern"))?,
                );
            } else {
                opts.paths.push(arg.into());
            }
            continue;
        }
        let arg = arg
            .to_str()
            .ok_or_else(|| invalid("expected UTF-8 option"))?;
        let flags = match arg {
            "--" => {
                positional = true;
                continue;
            }
            "--help" => {
                writeln!(io::stdout(), "{HELP}")?;
                return Ok(None);
            }
            "--files" => {
                opts.files = true;
                continue;
            }
            "--hidden" => {
                opts.hidden = true;
                continue;
            }
            "--no-ignore" => {
                opts.no_ignore = true;
                continue;
            }
            "--no-heading" | "--color=never" => continue,
            "--sort" => {
                if args.next().is_none_or(|v| v != "path") {
                    return Err(invalid("expected --sort path"));
                }
                opts.sort = true;
                continue;
            }
            "--line-number" => "n",
            "--no-line-number" => "N",
            "--with-filename" => "H",
            "--no-filename" => "I",
            "--fixed-strings" => "F",
            "--ignore-case" => "i",
            "--files-with-matches" => "l",
            "--count" => "c",
            "--quiet" => "q",
            "--text" => "a",
            "--glob" => "g",
            "--regexp" => "e",
            "--max-count" => "m",
            _ => &arg[1..],
        };
        let mut flags = flags.chars();
        while let Some(flag) = flags.next() {
            match flag {
                'n' => opts.numbers = true,
                'N' => opts.numbers = false,
                'H' => opts.filenames = Some(true),
                'I' => opts.filenames = Some(false),
                'F' => opts.fixed = true,
                'i' => opts.insensitive = true,
                'l' => opts.list = true,
                'c' => opts.count = true,
                'q' => opts.quiet = true,
                'a' => opts.text = true,
                'g' | 'm' | 'e' => {
                    let value = if flags.as_str().is_empty() {
                        args.next()
                            .and_then(|v| v.into_string().ok())
                            .ok_or_else(|| invalid(format!("missing argument to -{flag}")))?
                    } else {
                        flags.as_str().to_string()
                    };
                    match flag {
                        'g' => opts.globs.push(value),
                        'm' => {
                            opts.limit = Some(value.parse().map_err(|_| invalid("invalid count"))?)
                        }
                        _ => {
                            if opts.pattern.replace(value).is_some() {
                                return Err(invalid("only one pattern is supported"));
                            }
                        }
                    }
                    break;
                }
                _ => return Err(invalid(format!("unsupported option {arg}"))),
            }
        }
    }
    if opts.files && opts.pattern.is_some() {
        return Err(invalid("--files must precede paths"));
    }
    if !opts.files && opts.pattern.is_none() {
        return Err(invalid("missing pattern (try --help)"));
    }
    Ok(Some(opts))
}

enum Matcher {
    Files,
    Literals(scanner::Scanner),
    Regex {
        re: Regex,
        warmup: usize,
        filter: Option<scanner::Scanner>,
    },
}
impl Matcher {
    fn new(o: &Options) -> io::Result<Self> {
        if o.files {
            return Ok(Self::Files);
        }
        let pattern = o.pattern.as_deref().unwrap();
        if pattern.contains('\n') {
            return Err(invalid("multiline search is unsupported"));
        }
        let words = if o.fixed {
            vec![pattern]
        } else {
            pattern.split('|').collect()
        };
        // Only bypass the regex parser when every alternative is literal.
        if !o.insensitive
            && words.len() <= 8
            && words.iter().all(|w| {
                (1..=255).contains(&w.len())
                    && (o.fixed || !w.contains(|ch: char| r"\.^$*+?()[]{}".contains(ch)))
            })
        {
            return Ok(Self::Literals(scanner::Scanner::new(&words)?));
        }
        let pat = if o.fixed {
            regex::escape(pattern)
        } else {
            pattern.to_owned()
        };
        let re = RegexBuilder::new(&pat)
            .case_insensitive(o.insensitive)
            .build()
            .map_err(invalid)?;
        // Avoid paying for a second parse and guest setup on short searches.
        // Zero means disabled or already attempted. Count bytes across files.
        let warmup = if o.insensitive { 0 } else { 128 * 1024 };
        Ok(Self::Regex {
            re,
            warmup,
            filter: None,
        })
    }

    // Only prune when every possible match starts with one of a small
    // number of nonempty literals. Extracted prefixes can be inexact,
    // so the regex always makes the final decision on a whole line.
    fn prefixes(pattern: &str) -> Option<scanner::Scanner> {
        let hir = regex_syntax::ParserBuilder::new()
            .utf8(false)
            .build()
            .parse(pattern)
            .ok()?;
        let seq = regex_syntax::hir::literal::Extractor::new().extract(&hir);
        let literals = seq.literals()?;
        if !(1..=4).contains(&literals.len()) {
            return None;
        }
        let mut words = Vec::new();
        for literal in literals {
            let word = std::str::from_utf8(literal.as_bytes()).ok()?;
            if word.len() < 3 || word.len() > 255 || word.contains('\n') {
                return None;
            }
            words.push(word);
        }
        scanner::Scanner::new(&words).ok()
    }

    fn scan(&mut self, block: &[u8], hits: &mut Vec<usize>) -> io::Result<()> {
        hits.clear();
        match self {
            Self::Files => unreachable!("file listing never scans contents"),
            Self::Literals(scanner) => scanner.scan(block, hits),
            Self::Regex { re, warmup, filter } => {
                if *warmup > 0 {
                    *warmup = warmup.saturating_sub(block.len());
                    if *warmup == 0 {
                        *filter = Self::prefixes(re.as_str());
                    }
                }
                if let Some(scanner) = filter {
                    scanner.scan(block, hits)?;
                    hits.retain(|&start| {
                        let data = &block[start..];
                        re.is_match(&data[..memchr(b'\n', data).unwrap_or(data.len())])
                    });
                    return Ok(());
                }
                let mut start = 0;
                for end in memchr_iter(b'\n', block).chain(std::iter::once(block.len())) {
                    if start < block.len() && re.is_match(&block[start..end]) {
                        hits.push(start);
                    }
                    start = end + 1;
                }
                Ok(())
            }
        }
    }
}

// The compatibility entry point can decline a search until its first
// write. Bound staging even for recursive searches with dense matches.
pub const DELEGATE: u8 = 125;
const OUTPUT_LIMIT: usize = 4 * 1024 * 1024;

enum Output<'a> {
    Direct(io::BufWriter<io::StdoutLock<'a>>),
    Staged(Vec<u8>),
}

impl Write for Output<'_> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        match self {
            Self::Direct(w) => w.write(data),
            Self::Staged(v) if data.len() <= OUTPUT_LIMIT - v.len() => v.write(data),
            Self::Staged(_) => Err(invalid("output exceeds staging limit")),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Direct(w) => w.flush(),
            Self::Staged(_) => Ok(()),
        }
    }
}

// Whole-line blocks can be reused after edits. Never trust paths or
// timestamps. Verify the input and the incoming line number, and keep
// filenames out of cached data. Counts and lists add labels afterwards.
#[derive(Default)]
struct Index {
    blocks: Vec<Block>,
    size: usize,
}

#[derive(Default)]
struct Block {
    bytes: Box<[u8]>,
    output: Box<[u8]>,
    first_line: usize,
    next_line: usize,
    count: usize,
}

impl Index {
    fn store(
        &mut self,
        i: usize,
        data: &[u8],
        output: &[u8],
        first_line: usize,
        next_line: usize,
        count: usize,
    ) {
        if i >= 1024 || data.len() > 32768 {
            return;
        }
        if self.blocks.len() <= i {
            self.blocks.resize_with(i + 1, Block::default);
        }
        let block = &mut self.blocks[i];
        let size = self.size - block.bytes.len() - block.output.len() + data.len() + output.len();
        if size <= 4 * 1024 * 1024 {
            self.size = size;
            *block = Block {
                bytes: data.into(),
                output: output.into(),
                first_line,
                next_line,
                count,
            };
        }
    }
}

struct Search<'a> {
    opt: &'a Options,
    matcher: Matcher,
    out: Output<'a>,
    hits: Vec<usize>,
    index: Option<Index>,
    next_block: usize,
    prefix: bool,
}

impl Search<'_> {
    fn run(&mut self, path: &Path, mut input: impl BufRead) -> io::Result<bool> {
        let o = self.opt;
        let label = if path == Path::new("-") {
            b"<stdin>"
        } else {
            path.as_os_str().as_bytes()
        };
        if o.files {
            if !o.quiet {
                self.out.write_all(label)?;
                writeln!(self.out)?;
            }
            return Ok(true);
        }
        let limit = if o.list || o.quiet {
            1
        } else {
            o.limit.unwrap_or(usize::MAX)
        };
        let (mut count, mut line, mut first) = (0, 1usize, true);
        let mut spill = Vec::new();
        // Keep ordinary reads borrowed. Assemble only a line spanning
        // buffers, so a literal can straddle any read boundary.
        while count < limit {
            let buf = input.fill_buf()?;
            if buf.is_empty() {
                break;
            }
            let used = memrchr(b'\n', buf).map_or(0, |p| p + 1);
            let block = if used == 0 {
                spill.clear();
                input.read_until(b'\n', &mut spill)?;
                &spill[..]
            } else {
                &buf[..used]
            };
            if first
                && matches!(self.out, Output::Staged(_))
                && (block.starts_with(b"\xfe\xff") || block.starts_with(b"\xff\xfe"))
            {
                return Err(invalid("encoded input"));
            }
            let block = if first {
                block.strip_prefix(b"\xef\xbb\xbf").unwrap_or(block)
            } else {
                block
            };
            first = false;
            let block_id = self.next_block;
            self.next_block += 1;
            let (before, first_line) = (count, line);
            let start_out = match &mut self.out {
                Output::Staged(out) => {
                    if let Some(old) = self.index.as_ref().and_then(|idx| idx.blocks.get(block_id))
                        && old.first_line == line
                        && &*old.bytes == block
                    {
                        if old.output.len() > OUTPUT_LIMIT - out.len() {
                            return Err(invalid("output exceeds staging limit"));
                        }
                        out.extend_from_slice(&old.output);
                        count += old.count;
                        line = old.next_line;
                        input.consume(used);
                        continue;
                    }
                    if memchr(0, block).is_some() {
                        return Err(invalid("binary input"));
                    }
                    out.len()
                }
                Output::Direct(_) => {
                    if !o.text && memchr(0, block).is_some() {
                        break;
                    }
                    0
                }
            };
            if !block.is_empty() {
                self.matcher.scan(block, &mut self.hits)?;
            } else {
                self.hits.clear();
            }
            let mut cursor = 0;
            for &start in &self.hits {
                count += 1;
                if !o.quiet && !o.list && !o.count {
                    if self.prefix {
                        self.out.write_all(label)?;
                        write!(self.out, ":")?;
                    }
                    if o.numbers {
                        line += memchr_iter(b'\n', &block[cursor..start]).count();
                        write!(self.out, "{line}:")?;
                        cursor = start;
                    }
                    let data = &block[start..];
                    let end = memchr(b'\n', data).unwrap_or(data.len());
                    self.out.write_all(&data[..end])?;
                    writeln!(self.out)?;
                }
                if count == limit {
                    break;
                }
            }
            if o.numbers {
                line += memchr_iter(b'\n', &block[cursor..]).count();
            }
            if let (Some(index), Output::Staged(data)) = (&mut self.index, &self.out) {
                index.store(
                    block_id,
                    block,
                    &data[start_out..],
                    first_line,
                    line,
                    count - before,
                );
            }
            input.consume(used);
        }
        if count > 0 && !o.quiet {
            if o.list {
                self.out.write_all(label)?;
                writeln!(self.out)?;
            } else if o.count {
                if self.prefix {
                    self.out.write_all(label)?;
                    write!(self.out, ":")?;
                }
                writeln!(self.out, "{count}")?;
            }
        }
        Ok(count > 0)
    }

    fn visit(&mut self, path: &Path) -> io::Result<bool> {
        if self.opt.files {
            self.run(path, io::empty())
        } else if path == Path::new("-") {
            self.run(
                path,
                BufReader::new(File::from(io::stdin().as_fd().try_clone_to_owned()?)),
            )
        } else {
            self.run(path, BufReader::with_capacity(32768, File::open(path)?))
        }
    }
}

// Retain the last compiled query and its bounded index. Every call opens and reads the
// current files, rebuilds the walk and starts with new counters.
struct Query {
    pattern: Option<String>,
    fixed: bool,
    insensitive: bool,
    format: (bool, bool, bool, bool),
    matcher: Matcher,
    index: Option<Index>,
}
thread_local! {
    static LAST: RefCell<Option<Query>> = const { RefCell::new(None) };
}

fn take_matcher(o: &Options, reuse: bool) -> io::Result<(Matcher, Option<Index>)> {
    if o.files {
        return Ok((Matcher::Files, None));
    }
    if let Some(q) = LAST.take()
        && q.pattern == o.pattern
        && q.fixed == o.fixed
        && q.insensitive == o.insensitive
    {
        let index = reuse.then(|| {
            if q.format == (o.numbers, o.quiet, o.count, o.list) {
                q.index.unwrap_or_default()
            } else {
                Index::default()
            }
        });
        return Ok((q.matcher, index));
    }
    Ok((Matcher::new(o)?, reuse.then(Index::default)))
}

fn run(o: Options, compatible: bool, reuse: bool) -> io::Result<u8> {
    let implicit = o.paths.is_empty();
    let mut paths = o.paths.clone();
    if implicit {
        let stdin = std::fs::metadata("/dev/stdin")
            .is_ok_and(|m| m.is_file() || m.file_type().is_fifo() || m.file_type().is_socket());
        paths.push(if !o.files && stdin { "-" } else { "." }.into());
    }
    let single = if compatible {
        // Never start reading a stream we might have to give back. Let
        // ripgrep diagnose escaped newlines and NULs in every spelling.
        if paths.len() != 1
            || paths[0] == Path::new("-")
            || o.limit == Some(0)
            || [o.files, o.list, o.count, o.quiet]
                .into_iter()
                .filter(|v| *v)
                .count()
                > 1
            || (!o.fixed
                && o.pattern.as_deref().is_some_and(|p| {
                    ["(?", "\\n", "\\x", "\\u", "\\U"]
                        .iter()
                        .any(|escape| p.contains(escape))
                }))
        {
            return Ok(DELEGATE);
        }
        let info = paths[0].metadata()?;
        if !(info.is_file() || info.is_dir())
            || (info.is_file() && (!o.globs.is_empty() || o.files))
        {
            return Ok(DELEGATE);
        }
        info.is_file()
    } else {
        paths.len() == 1 && (paths[0] == Path::new("-") || paths[0].is_file())
    };
    if o.limit == Some(0) {
        return Ok(1);
    }
    let prefix = o.filenames.unwrap_or(!single);
    // A match limit depends on previous blocks. Prefixed output depends
    // on the path. Don't cache either as a pure block transformation.
    let reuse = reuse && o.limit.is_none() && (!prefix || o.count || o.list || o.quiet);
    let (matcher, index) = take_matcher(&o, reuse)?;
    let mut search = Search {
        opt: &o,
        matcher,
        index,
        out: if compatible {
            Output::Staged(Vec::new())
        } else {
            Output::Direct(io::BufWriter::new(io::stdout().lock()))
        },
        hits: vec![],
        next_block: 0,
        prefix,
    };
    let mut globs = OverrideBuilder::new(".");
    for glob in &o.globs {
        globs.add(glob).map_err(invalid)?;
    }
    let (mut found, mut failed) = (false, false);
    if single {
        found = search.visit(&paths[0])?;
    } else {
        let mut walk = WalkBuilder::new(&paths[0]);
        for path in &paths[1..] {
            walk.add(path);
        }
        walk.standard_filters(!o.no_ignore)
            .hidden(!o.hidden)
            .skip_stdout(true)
            .overrides(globs.build().map_err(invalid)?);
        if !o.no_ignore {
            walk.add_custom_ignore_filename(".rgignore");
        }
        if o.sort {
            walk.sort_by_file_path(|a, b| a.cmp(b));
        }
        for entry in walk.build() {
            let entry = match entry {
                Ok(e) => e,
                Err(_) if compatible => return Ok(DELEGATE),
                Err(e) => {
                    eprintln!("rg: {e}");
                    failed = true;
                    continue;
                }
            };
            if compatible && entry.error().is_some() {
                return Ok(DELEGATE);
            }
            if !entry.is_stdin() && !entry.file_type().is_some_and(|t| t.is_file()) {
                continue;
            }
            let path = entry.path();
            let path = if entry.is_stdin() {
                Path::new("-")
            } else if implicit {
                path.strip_prefix(".").unwrap_or(path)
            } else {
                path
            };
            match search.visit(path) {
                Ok(true) => {
                    found = true;
                    if o.quiet {
                        break;
                    }
                }
                Ok(false) => (),
                Err(_) if compatible => return Ok(DELEGATE),
                Err(e) if e.kind() == io::ErrorKind::BrokenPipe => return Err(e),
                Err(e) => {
                    eprintln!("rg: {}: {e}", path.display());
                    failed = true;
                }
            }
        }
    }
    search.out.flush()?;
    if let Output::Staged(data) = search.out {
        // Never retry after output starts, including on short writes.
        if let Err(e) = io::stdout().lock().write_all(&data) {
            if e.kind() == io::ErrorKind::BrokenPipe {
                return Ok(0);
            }
            let _ = writeln!(io::stderr(), "rg: {e}");
            return Ok(2);
        }
    }
    if !failed && !o.files {
        LAST.set(Some(Query {
            pattern: o.pattern.clone(),
            fixed: o.fixed,
            insensitive: o.insensitive,
            format: (o.numbers, o.quiet, o.count, o.list),
            matcher: search.matcher,
            index: search.index,
        }));
    }
    Ok(if failed {
        2
    } else if found {
        0
    } else {
        1
    })
}

pub fn execute(args: impl Iterator<Item = OsString>, compatible: bool, resident: bool) -> u8 {
    let args: Vec<_> = args.collect();
    if compatible
        && (io::stdout().is_terminal()
            || std::env::var_os("RIPGREP_CONFIG_PATH").is_some_and(|s| !s.is_empty())
            || args.iter().any(|a| a == "--help"))
    {
        return DELEGATE;
    }
    let result = options(args.into_iter()).and_then(|o| match o {
        None => Ok(0),
        Some(o) => {
            let reuse = resident
                && compatible
                && std::env::var_os("SQUID_TOOLS_CACHE").is_none_or(|v| v != "0");
            run(o, compatible, reuse)
        }
    });
    match result {
        Err(_) if compatible => DELEGATE,
        Ok(code) => code,
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => 0,
        Err(e) => {
            let _ = writeln!(io::stderr(), "rg: {e}");
            2
        }
    }
}

/// Entry point for the optional zsh module.
///
/// # Safety
/// The caller supplies argc live pointers to NUL-terminated strings for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn squid_search(
    argc: i32,
    argv: *const *const c_char,
    compatible: i32,
) -> i32 {
    std::panic::catch_unwind(|| {
        let args = unsafe { std::slice::from_raw_parts(argv, argc as usize) };
        execute(
            args.iter()
                .skip(1)
                .map(|p| OsString::from_vec(unsafe { CStr::from_ptr(*p) }.to_bytes().to_vec())),
            compatible != 0,
            true,
        ) as i32
    })
    .unwrap_or(2)
}
