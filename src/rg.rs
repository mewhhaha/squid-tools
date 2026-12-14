mod scanner;

use ignore::{WalkBuilder, overrides::OverrideBuilder};
use memchr::{memchr, memchr_iter, memrchr};
use regex::bytes::{Regex, RegexBuilder};
use std::cell::RefCell;
use std::ffi::{CStr, OsString, c_char};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Write};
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

struct Search<'a> {
    opt: &'a Options,
    matcher: Matcher,
    out: io::BufWriter<io::StdoutLock<'a>>,
    hits: Vec<usize>,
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
            let block = if first {
                block.strip_prefix(b"\xef\xbb\xbf").unwrap_or(block)
            } else {
                block
            };
            first = false;
            if !o.text && memchr(0, block).is_some() {
                break;
            }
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

// Reuse only the last compiled query. Every call opens and reads the
// current files, rebuilds the walk and starts with new counters.
struct Query {
    pattern: Option<String>,
    fixed: bool,
    insensitive: bool,
    matcher: Matcher,
}
thread_local! {
    static LAST: RefCell<Option<Query>> = const { RefCell::new(None) };
}

fn take_matcher(o: &Options) -> io::Result<Matcher> {
    if o.files {
        return Ok(Matcher::Files);
    }
    if let Some(q) = LAST.take()
        && q.pattern == o.pattern
        && q.fixed == o.fixed
        && q.insensitive == o.insensitive
    {
        return Ok(q.matcher);
    }
    Matcher::new(o)
}

fn run(args: impl Iterator<Item = OsString>) -> io::Result<u8> {
    let Some(o) = options(args)? else {
        return Ok(0);
    };
    if o.limit == Some(0) {
        return Ok(1);
    }
    let implicit = o.paths.is_empty();
    let mut paths = o.paths.clone();
    if implicit {
        let stdin = std::fs::metadata("/dev/stdin")
            .is_ok_and(|m| m.is_file() || m.file_type().is_fifo() || m.file_type().is_socket());
        paths.push(if !o.files && stdin { "-" } else { "." }.into());
    }
    let single = paths.len() == 1 && (paths[0] == Path::new("-") || paths[0].is_file());
    let mut search = Search {
        opt: &o,
        matcher: take_matcher(&o)?,
        out: io::BufWriter::new(io::stdout().lock()),
        hits: vec![],
        prefix: o.filenames.unwrap_or(!single),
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
                Err(e) => {
                    eprintln!("rg: {e}");
                    failed = true;
                    continue;
                }
            };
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
                Err(e) if e.kind() == io::ErrorKind::BrokenPipe => return Err(e),
                Err(e) => {
                    eprintln!("rg: {}: {e}", path.display());
                    failed = true;
                }
            }
        }
    }
    search.out.flush()?;
    if !failed && !o.files {
        LAST.set(Some(Query {
            pattern: o.pattern.clone(),
            fixed: o.fixed,
            insensitive: o.insensitive,
            matcher: search.matcher,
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

pub fn execute(args: impl Iterator<Item = OsString>) -> u8 {
    match run(args) {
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
pub unsafe extern "C" fn squid_search(argc: i32, argv: *const *const c_char) -> i32 {
    std::panic::catch_unwind(|| {
        let args = unsafe { std::slice::from_raw_parts(argv, argc as usize) };
        execute(
            args.iter()
                .skip(1)
                .map(|p| OsString::from_vec(unsafe { CStr::from_ptr(*p) }.to_bytes().to_vec())),
        ) as i32
    })
    .unwrap_or(2)
}
