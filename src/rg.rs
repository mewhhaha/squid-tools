mod pool;
mod scanner;

use ignore::{WalkBuilder, overrides::OverrideBuilder};
use memchr::{memchr, memchr_iter, memrchr};
use regex::bytes::{Regex, RegexBuilder};
use regex_syntax::hir::{Class, Hir, HirKind, Look};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::{CStr, OsString, c_char};
use std::fs::File;
use std::io::{self, IsTerminal, Read, Write};
use std::os::fd::AsFd;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{FileExt, FileTypeExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};

use pool::BLOCK_SIZE;

const RG_HELP: &str = "Usage: rg [OPTIONS] PATTERN [PATH ...]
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

const GREP_HELP: &str = "Usage: grep [OPTIONS] PATTERN [FILE ...]
  -E/-F/-G  extended regex, fixed strings, or basic regex (default)
  -i        ignore case
  -v        select non-matching lines
  -w/-x     match whole words or whole lines
  -n        show line numbers
  -H/-h     show/hide filenames
  -l/-c/-q  list matching files, count matching lines, or stay quiet
  -s        suppress file error messages
  -m N      stop after N matches per file
  -e EXPR   supply a pattern (repeatable)
  -a/-I     search binary files as text, or ignore them
  -r/-R     search directories recursively";

const PARALLEL_FILE_MIN: u64 = 512 * 1024;
const PARALLEL_CHUNK_MIN: u64 = 256 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Rg,
    Grep,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Syntax {
    Default, // rg regex or grep BRE
    Ere,
    Fixed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Locale {
    C,
    Utf8,
    Other,
}

fn ctype_locale() -> Locale {
    let val = std::env::var("LC_ALL")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("LC_CTYPE").ok().filter(|s| !s.is_empty()))
        .or_else(|| std::env::var("LANG").ok().filter(|s| !s.is_empty()));
    match val.as_deref() {
        None | Some("C") | Some("POSIX") => Locale::C,
        Some(s) => {
            let lower = s.to_ascii_lowercase();
            if lower.contains("utf-8") || lower.contains("utf8") {
                Locale::Utf8
            } else {
                Locale::Other
            }
        }
    }
}

struct Options {
    mode: Mode,
    syntax: Syntax,
    numbers: bool,
    filenames: Option<bool>,
    insensitive: bool,
    invert: bool,
    word: bool,
    line_exact: bool,
    list: bool,
    count: bool,
    quiet: bool,
    no_messages: bool,
    files: bool,
    text: bool,
    ignore_binary: bool,
    recursive: bool,
    follow_links: bool,
    hidden: bool,
    no_ignore: bool,
    sort: bool,
    limit: Option<usize>,
    patterns: Vec<String>,
    paths: Vec<PathBuf>,
    globs: Vec<String>,
}

impl Options {
    fn new(mode: Mode) -> Self {
        Self {
            mode,
            syntax: Syntax::Default,
            numbers: false,
            filenames: None,
            insensitive: false,
            invert: false,
            word: false,
            line_exact: false,
            list: false,
            count: false,
            quiet: false,
            no_messages: false,
            files: false,
            text: false,
            ignore_binary: false,
            recursive: false,
            follow_links: false,
            hidden: false,
            no_ignore: false,
            sort: false,
            limit: None,
            patterns: Vec::new(),
            paths: Vec::new(),
            globs: Vec::new(),
        }
    }

    fn prog(&self) -> &'static str {
        match self.mode {
            Mode::Rg => "rg",
            Mode::Grep => "grep",
        }
    }
}

fn invalid(s: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, s.to_string())
}

fn options_rg(mut args: impl Iterator<Item = OsString>) -> io::Result<Option<Options>> {
    let mut opts = Options::new(Mode::Rg);
    let mut positional = false;
    while let Some(arg) = args.next() {
        if positional || arg == "-" || !arg.as_bytes().starts_with(b"-") {
            if !opts.files && opts.patterns.is_empty() {
                opts.patterns.push(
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
                writeln!(io::stdout(), "{RG_HELP}")?;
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
                'F' => opts.syntax = Syntax::Fixed,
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
                            if !opts.patterns.is_empty() {
                                return Err(invalid("only one pattern is supported"));
                            }
                            opts.patterns.push(value);
                        }
                    }
                    break;
                }
                _ => return Err(invalid(format!("unsupported option {arg}"))),
            }
        }
    }
    if opts.files && !opts.patterns.is_empty() {
        return Err(invalid("--files must precede paths"));
    }
    if !opts.files && opts.patterns.is_empty() {
        return Err(invalid("missing pattern (try --help)"));
    }
    Ok(Some(opts))
}

fn options_grep(mut args: impl Iterator<Item = OsString>) -> io::Result<Option<Options>> {
    let mut opts = Options::new(Mode::Grep);
    let mut positional = false;
    let mut seen_nonopt = false;
    let mut syntax_set: Option<Syntax> = None;
    let mut set_syntax = |next: Syntax| -> io::Result<()> {
        if let Some(prev) = syntax_set
            && prev != next
        {
            return Err(invalid("conflicting matchers"));
        }
        syntax_set = Some(next);
        opts.syntax = next;
        Ok(())
    };
    while let Some(arg) = args.next() {
        if positional || arg == "-" || !arg.as_bytes().starts_with(b"-") {
            seen_nonopt = true;
            if opts.patterns.is_empty() {
                opts.patterns.push(
                    arg.into_string()
                        .map_err(|_| invalid("expected UTF-8 pattern"))?,
                );
            } else {
                opts.paths.push(arg.into());
            }
            continue;
        }
        if seen_nonopt {
            return Err(invalid("options after arguments"));
        }
        let arg = arg
            .to_str()
            .ok_or_else(|| invalid("expected UTF-8 option"))?;
        if let Some(val) = arg.strip_prefix("--regexp=") {
            opts.patterns.push(val.to_owned());
            continue;
        }
        if let Some(val) = arg.strip_prefix("--max-count=") {
            opts.limit = Some(val.parse().map_err(|_| invalid("invalid count"))?);
            continue;
        }
        let flags = match arg {
            "--" => {
                positional = true;
                continue;
            }
            "--help" => {
                writeln!(io::stdout(), "{GREP_HELP}")?;
                return Ok(None);
            }
            "--color=never" | "--colour=never" => continue,
            "--binary-files=text" => {
                opts.text = true;
                opts.ignore_binary = false;
                continue;
            }
            "--binary-files=without-match" => {
                opts.ignore_binary = true;
                opts.text = false;
                continue;
            }
            "--extended-regexp" => "E",
            "--fixed-strings" => "F",
            "--basic-regexp" => "G",
            "--ignore-case" => "i",
            "--invert-match" => "v",
            "--word-regexp" => "w",
            "--line-regexp" => "x",
            "--line-number" => "n",
            "--with-filename" => "H",
            "--no-filename" => "h",
            "--files-with-matches" => "l",
            "--count" => "c",
            "--quiet" | "--silent" => "q",
            "--no-messages" => "s",
            "--text" => "a",
            "--recursive" => "r",
            "--dereference-recursive" => "R",
            "--regexp" => "e",
            "--max-count" => "m",
            _ if arg.starts_with("--") => {
                return Err(invalid(format!("unsupported option {arg}")));
            }
            _ => &arg[1..],
        };
        let mut flags = flags.chars();
        while let Some(flag) = flags.next() {
            match flag {
                'E' => set_syntax(Syntax::Ere)?,
                'F' => set_syntax(Syntax::Fixed)?,
                'G' => set_syntax(Syntax::Default)?,
                'i' => opts.insensitive = true,
                'v' => opts.invert = true,
                'w' => opts.word = true,
                'x' => opts.line_exact = true,
                'n' => opts.numbers = true,
                'H' => opts.filenames = Some(true),
                'h' => opts.filenames = Some(false),
                'l' => opts.list = true,
                'c' => opts.count = true,
                'q' => opts.quiet = true,
                's' => opts.no_messages = true,
                'a' => {
                    opts.text = true;
                    opts.ignore_binary = false;
                }
                'I' => {
                    opts.ignore_binary = true;
                    opts.text = false;
                }
                'r' => opts.recursive = true,
                'R' => {
                    opts.recursive = true;
                    opts.follow_links = true;
                }
                'e' | 'm' => {
                    let value = if flags.as_str().is_empty() {
                        args.next()
                            .and_then(|v| v.into_string().ok())
                            .ok_or_else(|| invalid(format!("missing argument to -{flag}")))?
                    } else {
                        flags.as_str().to_string()
                    };
                    match flag {
                        'e' => opts.patterns.push(value),
                        _ => {
                            opts.limit = Some(value.parse().map_err(|_| invalid("invalid count"))?)
                        }
                    }
                    break;
                }
                _ => return Err(invalid(format!("unsupported option -{flag}"))),
            }
        }
    }
    if opts.patterns.is_empty() {
        return Err(invalid("missing pattern (try --help)"));
    }
    Ok(Some(opts))
}

fn parse_bracket(chars: &[char], start: usize, locale: Locale, out: &mut String) -> Option<usize> {
    let n = chars.len();
    let mut i = start + 1;
    out.push('[');
    if i < n && chars[i] == '^' {
        out.push('^');
        i += 1;
    }
    let first = i;
    while i < n {
        let ch = chars[i];
        if ch == ']' && i > first {
            out.push(']');
            return Some(i + 1);
        }
        if ch == '[' && i + 1 < n && matches!(chars[i + 1], ':' | '.' | '=') {
            let kind = chars[i + 1];
            if kind != ':' || locale != Locale::C {
                return None;
            }
            let mut j = i + 2;
            while j + 1 < n && !(chars[j] == ':' && chars[j + 1] == ']') {
                j += 1;
            }
            if j + 1 >= n {
                return None;
            }
            let name: String = chars[i + 2..j].iter().collect();
            if !matches!(
                name.as_str(),
                "alnum"
                    | "alpha"
                    | "ascii"
                    | "blank"
                    | "cntrl"
                    | "digit"
                    | "graph"
                    | "lower"
                    | "print"
                    | "punct"
                    | "space"
                    | "upper"
                    | "xdigit"
            ) {
                return None;
            }
            out.push_str("[:");
            out.push_str(&name);
            out.push_str(":]");
            i = j + 2;
            continue;
        }
        if ch == '\\' || (ch == ']' && i == first) {
            out.push('\\');
        }
        out.push(ch);
        i += 1;
    }
    None
}

fn parse_rep_body(chars: &[char], start: usize, end_escaped: bool) -> Option<(String, usize)> {
    let n = chars.len();
    let mut i = start;
    let mut s = String::new();
    let mut saw_digits = false;
    let mut saw_comma = false;
    while i < n {
        if end_escaped {
            if chars[i] == '\\' && i + 1 < n && chars[i + 1] == '}' {
                if !saw_digits {
                    return None;
                }
                return Some((s, i + 2));
            }
        } else if chars[i] == '}' {
            if !saw_digits {
                return None;
            }
            return Some((s, i + 1));
        }
        let ch = chars[i];
        if ch.is_ascii_digit() {
            saw_digits = true;
            s.push(ch);
        } else if ch == ',' && !saw_comma && saw_digits {
            saw_comma = true;
            s.push(',');
        } else {
            return None;
        }
        i += 1;
    }
    None
}

// Translate GNU BRE to Rust regex syntax, returning None for constructs that
// should delegate to GNU grep (backreferences, locale classes, unusual escapes).
fn translate_bre(pat: &str, locale: Locale) -> Option<String> {
    let chars: Vec<char> = pat.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(pat.len() + 8);
    let mut i = 0;
    let mut at_branch_start = true;
    while i < n {
        match chars[i] {
            '\\' => {
                if i + 1 >= n {
                    return None;
                }
                let next = chars[i + 1];
                i += 2;
                match next {
                    '|' => {
                        out.push('|');
                        at_branch_start = true;
                        continue;
                    }
                    '(' => {
                        out.push('(');
                        at_branch_start = true;
                        continue;
                    }
                    ')' => {
                        out.push(')');
                    }
                    '+' | '?' => {
                        out.push(next);
                    }
                    '{' => {
                        let (body, end) = parse_rep_body(&chars, i, true)?;
                        out.push('{');
                        out.push_str(&body);
                        out.push('}');
                        i = end;
                    }
                    'w' | 'W' | 's' | 'S' | 'b' | 'B' if locale == Locale::C => {
                        out.push('\\');
                        out.push(next);
                    }
                    '.' | '*' | '[' | ']' | '\\' | '^' | '$' | '/' | '-' | '_' | ':' => {
                        if r"\.^$*+?()[]{}|".contains(next) {
                            out.push('\\');
                        }
                        out.push(next);
                    }
                    _ => return None,
                }
            }
            '^' => {
                if !at_branch_start {
                    return None;
                }
                out.push('^');
                i += 1;
            }
            '$' => {
                let at_end = i + 1 == n
                    || (i + 2 < n && chars[i + 1] == '\\' && matches!(chars[i + 2], ')' | '|'));
                if !at_end {
                    return None;
                }
                out.push('$');
                i += 1;
            }
            '[' => {
                i = parse_bracket(&chars, i, locale, &mut out)?;
            }
            '+' | '?' | '(' | ')' | '{' | '}' | '|' => {
                out.push('\\');
                out.push(chars[i]);
                i += 1;
            }
            ch => {
                out.push(ch);
                i += 1;
            }
        }
        at_branch_start = false;
    }
    Some(out)
}

// Validate and normalize GNU ERE for Rust regex syntax, returning None for
// constructs where GNU grep semantics differ (backrefs, Perl escapes, `{lit}`).
fn translate_ere(pat: &str, locale: Locale) -> Option<String> {
    let chars: Vec<char> = pat.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(pat.len() + 8);
    let mut i = 0;
    while i < n {
        match chars[i] {
            '\\' => {
                if i + 1 >= n {
                    return None;
                }
                let next = chars[i + 1];
                i += 2;
                match next {
                    'w' | 'W' | 's' | 'S' | 'b' | 'B' if locale == Locale::C => {
                        out.push('\\');
                        out.push(next);
                    }
                    _ if r"\.^$*+?()[]{}|/-_:".contains(next) => {
                        if r"\.^$*+?()[]{}|".contains(next) {
                            out.push('\\');
                        }
                        out.push(next);
                    }
                    _ => return None,
                }
            }
            '(' => {
                if i + 1 < n && chars[i + 1] == '?' {
                    return None;
                }
                out.push('(');
                i += 1;
            }
            '[' => {
                i = parse_bracket(&chars, i, locale, &mut out)?;
            }
            '{' => {
                let (body, end) = parse_rep_body(&chars, i + 1, false)?;
                out.push('{');
                out.push_str(&body);
                out.push('}');
                i = end;
            }
            ch => {
                out.push(ch);
                i += 1;
            }
        }
    }
    Some(out)
}

// Recognize literal patterns and literal alternations, including escaped
// regex punctuation such as `input\[i\]`, so they bypass the regex engine.
fn parse_literal_alternation(pattern: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut chars = pattern.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '|' => {
                if !(1..=255).contains(&cur.len()) || words.len() >= 7 {
                    return None;
                }
                words.push(std::mem::take(&mut cur));
            }
            '\\' => {
                let next = chars.next()?;
                if r"\.^$*+?()[]{}|".contains(next) {
                    cur.push(next);
                } else {
                    return None;
                }
            }
            '.' | '^' | '$' | '*' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' => {
                return None;
            }
            _ => cur.push(ch),
        }
    }
    if !(1..=255).contains(&cur.len()) {
        return None;
    }
    words.push(cur);
    Some(words)
}

// Whole-block multi_line search is equivalent to per-line matching when the
// expression cannot match a newline and does not use \A / \z anchors.
fn hir_safe_for_block(hir: &Hir) -> bool {
    match hir.kind() {
        HirKind::Empty => true,
        HirKind::Literal(lit) => !lit.0.contains(&b'\n'),
        HirKind::Class(Class::Bytes(cls)) => !cls
            .ranges()
            .iter()
            .any(|r| r.start() <= b'\n' && b'\n' <= r.end()),
        HirKind::Class(Class::Unicode(cls)) => !cls
            .ranges()
            .iter()
            .any(|r| r.start() <= '\n' && '\n' <= r.end()),
        HirKind::Look(Look::Start | Look::End) => false,
        HirKind::Look(_) => true,
        HirKind::Repetition(rep) => hir_safe_for_block(&rep.sub),
        HirKind::Capture(cap) => hir_safe_for_block(&cap.sub),
        HirKind::Concat(subs) | HirKind::Alternation(subs) => subs.iter().all(hir_safe_for_block),
    }
}

fn is_ascii_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

enum Matcher {
    Files,
    Literals(scanner::Scanner),
    Regex {
        re: Regex,
        unicode: bool,
        block_safe: bool,
        warmup: usize,
        filter: Option<scanner::Scanner>,
    },
}

impl Matcher {
    fn new(o: &Options, locale: Locale) -> io::Result<Self> {
        if o.files {
            return Ok(Self::Files);
        }
        if o.patterns.iter().any(|p| p.contains('\n')) {
            return Err(invalid("multiline search is unsupported"));
        }
        let unicode = match o.mode {
            Mode::Rg => true,
            Mode::Grep => locale == Locale::Utf8,
        };
        if o.mode == Mode::Rg {
            let pattern = &o.patterns[0];
            if !o.insensitive {
                if o.syntax == Syntax::Fixed {
                    if (1..=255).contains(&pattern.len()) {
                        return Ok(Self::Literals(scanner::Scanner::new(&[pattern.as_str()])));
                    }
                } else if let Some(words) = parse_literal_alternation(pattern) {
                    let refs: Vec<&str> = words.iter().map(String::as_str).collect();
                    return Ok(Self::Literals(scanner::Scanner::new(&refs)));
                }
            }
            let pat = if o.syntax == Syntax::Fixed {
                regex::escape(pattern)
            } else {
                pattern.clone()
            };
            return Self::build_regex(&pat, o.insensitive, unicode);
        }

        // Mode::Grep
        if o.word
            && (o.patterns.iter().any(|p| p.is_empty())
                || (locale != Locale::C && o.patterns.iter().any(|p| !p.is_ascii())))
        {
            return Err(invalid("delegate word pattern"));
        }
        if !o.insensitive
            && !o.word
            && !o.line_exact
            && o.syntax == Syntax::Fixed
            && o.patterns.len() <= 8
            && o.patterns.iter().all(|p| (1..=255).contains(&p.len()))
        {
            let refs: Vec<&str> = o.patterns.iter().map(String::as_str).collect();
            return Ok(Self::Literals(scanner::Scanner::new(&refs)));
        }

        let mut translated = Vec::with_capacity(o.patterns.len());
        for pat in &o.patterns {
            let norm = match o.syntax {
                Syntax::Fixed => regex::escape(pat),
                Syntax::Default => {
                    translate_bre(pat, locale).ok_or_else(|| invalid("delegate BRE pattern"))?
                }
                Syntax::Ere => {
                    translate_ere(pat, locale).ok_or_else(|| invalid("delegate ERE pattern"))?
                }
            };
            translated.push(norm);
        }

        if !o.insensitive && !o.word && !o.line_exact {
            let mut lits = Vec::new();
            let mut all_lit = true;
            for pat in &translated {
                if let Some(words) = parse_literal_alternation(pat)
                    && lits.len() + words.len() <= 8
                {
                    lits.extend(words);
                } else {
                    all_lit = false;
                    break;
                }
            }
            if all_lit && !lits.is_empty() {
                let refs: Vec<&str> = lits.iter().map(String::as_str).collect();
                return Ok(Self::Literals(scanner::Scanner::new(&refs)));
            }
        }

        let joined = if translated.len() == 1 {
            translated.pop().unwrap()
        } else {
            translated
                .into_iter()
                .map(|p| format!("(?:{p})"))
                .collect::<Vec<_>>()
                .join("|")
        };
        let pat = if o.line_exact {
            format!("^(?:{joined})$")
        } else if o.word {
            // Fast `\b` path when every pattern is a plain ASCII word literal.
            let plain_words = parse_literal_alternation(&joined).is_some_and(|ws| {
                ws.iter().all(|w| {
                    w.as_bytes().first().is_some_and(|b| is_ascii_word(*b))
                        && w.as_bytes().last().is_some_and(|b| is_ascii_word(*b))
                })
            });
            if plain_words {
                format!(r"\b(?:{joined})\b")
            } else {
                format!(r"(?:^|[^0-9A-Za-z_\n])(?:{joined})(?:$|[^0-9A-Za-z_\n])")
            }
        } else {
            joined
        };
        Self::build_regex(&pat, o.insensitive, unicode)
    }

    fn build_regex(pat: &str, insensitive: bool, unicode: bool) -> io::Result<Self> {
        let block_safe = regex_syntax::ParserBuilder::new()
            .utf8(false)
            .unicode(unicode)
            .multi_line(true)
            .case_insensitive(insensitive)
            .build()
            .parse(pat)
            .is_ok_and(|hir| hir_safe_for_block(&hir));
        let re = RegexBuilder::new(pat)
            .unicode(unicode)
            .multi_line(block_safe)
            .case_insensitive(insensitive)
            .build()
            .map_err(invalid)?;
        let warmup = if insensitive { 0 } else { 32 * 1024 };
        Ok(Self::Regex {
            re,
            unicode,
            block_safe,
            warmup,
            filter: None,
        })
    }

    // Only prune when every possible match starts with one of a small
    // number of nonempty literals. Extracted prefixes can be inexact,
    // so the regex always makes the final decision on a whole line.
    fn prefixes(pattern: &str, unicode: bool) -> Option<scanner::Scanner> {
        let hir = regex_syntax::ParserBuilder::new()
            .utf8(false)
            .unicode(unicode)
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
        Some(scanner::Scanner::new(&words))
    }

    fn prepare_parallel(&mut self) {
        if let Self::Regex {
            re,
            unicode,
            warmup,
            filter,
            ..
        } = self
            && *warmup > 0
        {
            *warmup = 0;
            *filter = Self::prefixes(re.as_str(), *unicode);
        }
    }

    fn scan_raw(&self, block: &[u8], hits: &mut Vec<usize>) -> io::Result<()> {
        hits.clear();
        match self {
            Self::Files => unreachable!("file listing never scans contents"),
            Self::Literals(scanner) => scanner.scan(block, hits),
            Self::Regex {
                re,
                block_safe,
                filter,
                ..
            } => {
                if let Some(scanner) = filter {
                    scanner.scan(block, hits)?;
                    hits.retain(|&start| {
                        let data = &block[start..];
                        re.is_match(&data[..memchr(b'\n', data).unwrap_or(data.len())])
                    });
                    return Ok(());
                }
                if *block_safe {
                    let scan_len = if block.ends_with(b"\n") {
                        block.len() - 1
                    } else {
                        block.len()
                    };
                    let hay = &block[..scan_len];
                    let mut at = 0;
                    while at <= scan_len {
                        let Some(m) = re.find_at(hay, at) else {
                            break;
                        };
                        let line_start = memrchr(b'\n', &block[..m.start()]).map_or(0, |p| p + 1);
                        hits.push(line_start);
                        let Some(nl) = memchr(b'\n', &block[m.end()..]) else {
                            break;
                        };
                        at = m.end() + nl + 1;
                    }
                    return Ok(());
                }
                let mut start = 0;
                while start < block.len() {
                    let end = memchr(b'\n', &block[start..]).map_or(block.len(), |p| start + p);
                    if re.is_match(&block[start..end]) {
                        hits.push(start);
                    }
                    start = end + 1;
                }
                Ok(())
            }
        }
    }

    fn scan(&mut self, block: &[u8], hits: &mut Vec<usize>) -> io::Result<()> {
        if let Self::Regex {
            re,
            unicode,
            warmup,
            filter,
            ..
        } = self
            && *warmup > 0
        {
            *warmup = warmup.saturating_sub(block.len());
            if *warmup == 0 {
                *filter = Self::prefixes(re.as_str(), *unicode);
            }
        }
        self.scan_raw(block, hits)
    }
}

fn invert_hits(block: &[u8], matched: &[usize], out: &mut Vec<usize>) {
    out.clear();
    let mut pos = 0;
    let mut mi = 0;
    while pos < block.len() {
        while mi < matched.len() && matched[mi] < pos {
            mi += 1;
        }
        if mi < matched.len() && matched[mi] == pos {
            mi += 1;
        } else {
            out.push(pos);
        }
        match memchr(b'\n', &block[pos..]) {
            Some(nl) => pos += nl + 1,
            None => break,
        }
    }
}

fn select_lines(
    matcher: &Matcher,
    block: &[u8],
    invert: bool,
    hits: &mut Vec<usize>,
    scratch: &mut Vec<usize>,
) -> io::Result<()> {
    if !invert {
        return matcher.scan_raw(block, hits);
    }
    matcher.scan_raw(block, scratch)?;
    invert_hits(block, scratch, hits);
    Ok(())
}

// The compatibility entry point can decline a search until its first
// write. Bound staging even for recursive searches with dense matches.
pub const DELEGATE: u8 = 125;
const OUTPUT_LIMIT: usize = 4 * 1024 * 1024;

#[inline]
fn push_decimal(buf: &mut Vec<u8>, mut n: usize, suffix: u8) {
    let mut tmp = [0u8; 24];
    let mut i = tmp.len() - 1;
    tmp[i] = suffix;
    loop {
        i -= 1;
        tmp[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    buf.extend_from_slice(&tmp[i..]);
}

#[inline]
fn push_line(buf: &mut Vec<u8>, data: &[u8]) {
    match memchr(b'\n', data) {
        Some(end) => buf.extend_from_slice(&data[..=end]),
        None => {
            buf.extend_from_slice(data);
            buf.push(b'\n');
        }
    }
}

enum Output<'a> {
    Direct(io::BufWriter<io::StdoutLock<'a>>),
    Staged(Vec<u8>),
}

impl Output<'_> {
    #[inline]
    fn write_all(&mut self, data: &[u8]) -> io::Result<()> {
        match self {
            Self::Direct(w) => w.write_all(data),
            Self::Staged(v) => {
                if data.len() > OUTPUT_LIMIT - v.len() {
                    return Err(invalid("output exceeds staging limit"));
                }
                v.extend_from_slice(data);
                Ok(())
            }
        }
    }

    #[inline]
    fn write_decimal(&mut self, mut n: usize, suffix: u8) -> io::Result<()> {
        let mut tmp = [0u8; 24];
        let mut i = tmp.len() - 1;
        tmp[i] = suffix;
        loop {
            i -= 1;
            tmp[i] = b'0' + (n % 10) as u8;
            n /= 10;
            if n == 0 {
                break;
            }
        }
        self.write_all(&tmp[i..])
    }

    #[inline]
    fn write_line(&mut self, data: &[u8]) -> io::Result<()> {
        match memchr(b'\n', data) {
            Some(end) => self.write_all(&data[..=end]),
            None => {
                self.write_all(data)?;
                self.write_all(b"\n")
            }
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
        if i >= 1024 || data.len() > BLOCK_SIZE {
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

fn path_label(mode: Mode, path: &Path) -> &[u8] {
    if path == Path::new("-") {
        match mode {
            Mode::Rg => b"<stdin>",
            Mode::Grep => b"(standard input)",
        }
    } else {
        path.as_os_str().as_bytes()
    }
}

fn grep_needs_delegate_block(o: &Options, locale: Locale, block: &[u8]) -> bool {
    if !o.text && memchr(0, block).is_some() {
        return true;
    }
    if locale == Locale::Utf8 {
        if !o.text && std::str::from_utf8(block).is_err() {
            return true;
        }
        if (o.insensitive || o.word) && block.iter().any(|&b| b >= 0x80) {
            return true;
        }
    }
    false
}

struct Search<'a> {
    opt: &'a Options,
    locale: Locale,
    matcher: Matcher,
    out: Output<'a>,
    buf: &'a mut Vec<u8>,
    hits: &'a mut Vec<usize>,
    inv_scratch: Vec<usize>,
    index: Option<Index>,
    next_block: usize,
    prefix: bool,
}

impl Search<'_> {
    fn run(&mut self, path: &Path, mut input: impl Read, is_pipe: bool) -> io::Result<bool> {
        let o = self.opt;
        let label = path_label(o.mode, path);
        if o.files {
            if !o.quiet {
                self.out.write_all(label)?;
                self.out.write_all(b"\n")?;
            }
            return Ok(true);
        }
        let limit = if o.list || o.quiet {
            1
        } else {
            o.limit.unwrap_or(usize::MAX)
        };
        let (mut count, mut line, mut first) = (0, 1usize, true);
        let (mut filled, mut used, mut eof) = (0, 0, false);
        let mut pipe_binary_suppressed = false;
        self.buf.truncate(BLOCK_SIZE);
        while count < limit && !eof {
            if used < filled {
                self.buf.copy_within(used..filled, 0);
            }
            filled -= used;
            used = loop {
                if filled == self.buf.len() {
                    let next = (2 * filled).min(i32::MAX as usize);
                    if next == filled {
                        return Err(io::Error::other("line exceeds 2 GiB"));
                    }
                    self.buf.resize(next, 0);
                }
                let start = filled;
                while filled < self.buf.len() {
                    match input.read(&mut self.buf[filled..]) {
                        Ok(0) => {
                            eof = true;
                            break;
                        }
                        Ok(n) => {
                            filled += n;
                            if is_pipe {
                                break;
                            }
                        }
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                        Err(e) => return Err(e),
                    }
                }
                if eof {
                    break filled;
                }
                if let Some(p) = memrchr(b'\n', &self.buf[start..filled]) {
                    break start + p + 1;
                }
            };
            if used == 0 {
                break;
            }
            let raw = &self.buf[..used];
            if o.mode == Mode::Rg
                && first
                && matches!(self.out, Output::Staged(_))
                && (raw.starts_with(b"\xfe\xff") || raw.starts_with(b"\xff\xfe"))
            {
                return Err(invalid("encoded input"));
            }
            let block = if o.mode == Mode::Rg && first {
                raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(raw)
            } else {
                raw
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
                        continue;
                    }
                    if o.mode == Mode::Rg {
                        if memchr(0, block).is_some() {
                            return Err(invalid("binary input"));
                        }
                    } else if grep_needs_delegate_block(o, self.locale, block) {
                        return Err(invalid("binary or locale input"));
                    }
                    out.len()
                }
                Output::Direct(_) => {
                    if !o.text && memchr(0, block).is_some() {
                        if o.mode == Mode::Rg || o.ignore_binary {
                            break;
                        }
                        if !o.count && !o.list && !o.quiet {
                            pipe_binary_suppressed = true;
                        }
                    }
                    0
                }
            };
            if !block.is_empty() {
                if o.invert {
                    self.matcher.scan(block, &mut self.inv_scratch)?;
                    invert_hits(block, &self.inv_scratch, self.hits);
                } else {
                    self.matcher.scan(block, self.hits)?;
                }
            } else {
                self.hits.clear();
            }
            if pipe_binary_suppressed {
                if !self.hits.is_empty() {
                    count += 1;
                    self.out.flush()?;
                    let _ = writeln!(
                        io::stderr(),
                        "grep: {}: binary file matches",
                        String::from_utf8_lossy(label)
                    );
                    break;
                }
                continue;
            }
            let mut cursor = 0;
            let mut hit_invalid_utf8 = false;
            for &start in self.hits.iter() {
                let line_slice = &block[start..];
                let line_end = memchr(b'\n', line_slice).map_or(line_slice.len(), |p| p + 1);
                if o.mode == Mode::Grep
                    && matches!(self.out, Output::Direct(_))
                    && self.locale == Locale::Utf8
                    && !o.text
                    && !o.count
                    && !o.list
                    && !o.quiet
                    && std::str::from_utf8(&line_slice[..line_end]).is_err()
                {
                    if o.ignore_binary {
                        count = 0;
                        hit_invalid_utf8 = true;
                        break;
                    }
                    count += 1;
                    self.out.flush()?;
                    let _ = writeln!(
                        io::stderr(),
                        "grep: {}: binary file matches",
                        String::from_utf8_lossy(label)
                    );
                    hit_invalid_utf8 = true;
                    break;
                }
                count += 1;
                if !o.quiet && !o.list && !o.count {
                    if self.prefix {
                        self.out.write_all(label)?;
                        self.out.write_all(b":")?;
                    }
                    if o.numbers {
                        line += memchr_iter(b'\n', &block[cursor..start]).count();
                        self.out.write_decimal(line, b':')?;
                        cursor = start;
                    }
                    self.out.write_line(line_slice)?;
                }
                if count == limit {
                    break;
                }
            }
            if hit_invalid_utf8 {
                break;
            }
            if o.numbers && (!eof || self.index.is_some()) {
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
        }
        if !o.quiet {
            if o.list && count > 0 {
                self.out.write_all(label)?;
                self.out.write_all(b"\n")?;
            } else if o.count && (count > 0 || o.mode == Mode::Grep) {
                if self.prefix {
                    self.out.write_all(label)?;
                    self.out.write_all(b":")?;
                }
                self.out.write_decimal(count, b'\n')?;
            }
        }
        Ok(count > 0)
    }

    fn visit(&mut self, path: &Path) -> io::Result<bool> {
        if self.opt.files {
            self.run(path, io::empty(), false)
        } else if path == Path::new("-") {
            self.run(
                path,
                File::from(io::stdin().as_fd().try_clone_to_owned()?),
                true,
            )
        } else {
            self.run(path, File::open(path)?, false)
        }
    }
}

fn find_next_nl(file: &File, file_len: u64, mut offset: u64) -> io::Result<u64> {
    let mut small = [0u8; 256];
    let mut first = true;
    let mut big = Vec::new();
    while offset < file_len {
        let buf: &mut [u8] = if first {
            first = false;
            &mut small
        } else {
            if big.is_empty() {
                big.resize(4096, 0);
            }
            &mut big
        };
        let want = ((file_len - offset) as usize).min(buf.len());
        let n = file.read_at(&mut buf[..want], offset)?;
        if n == 0 {
            return Ok(file_len);
        }
        if let Some(p) = memchr(b'\n', &buf[..n]) {
            return Ok(offset + p as u64 + 1);
        }
        offset += n as u64;
    }
    Ok(file_len)
}

#[derive(Default)]
struct ChunkResult {
    out: Vec<u8>,
    lines: Vec<(usize, usize, usize)>,
    total_newlines: usize,
    count: usize,
}

#[allow(clippy::too_many_arguments)]
fn run_file_parallel(
    o: &Options,
    locale: Locale,
    matcher: &mut Matcher,
    path: &Path,
    file: &File,
    file_len: u64,
    prefix: bool,
    compatible: bool,
    resident: bool,
) -> io::Result<Option<bool>> {
    matcher.prepare_parallel();
    let label = path_label(o.mode, path);
    let chunks = ((file_len / PARALLEL_CHUNK_MIN) as usize).clamp(2, pool::max_threads());
    let results: Vec<Mutex<ChunkResult>> = (0..chunks).map(|_| Mutex::default()).collect();
    let abort_delegate = AtomicBool::new(false);
    let io_failed = AtomicBool::new(false);
    let staged_bytes = AtomicUsize::new(0);
    let actual_chunks = AtomicUsize::new(1);

    pool::run_parallel(chunks, resident, |id, total| {
        if id == 0 {
            actual_chunks.store(total, Ordering::Relaxed);
        }
        let nom_start = file_len * id as u64 / total as u64;
        let nom_end = file_len * (id + 1) as u64 / total as u64;
        let mut res = ChunkResult::default();
        let mut inv_scratch = Vec::new();
        let ok: io::Result<()> = pool::with_scratch(BLOCK_SIZE, |scratch| {
            let start = if id == 0 {
                0
            } else {
                find_next_nl(file, file_len, nom_start)?
            };
            let end = if id + 1 == total {
                file_len
            } else {
                find_next_nl(file, file_len, nom_end)?
            };
            if start >= end {
                return Ok(());
            }
            let mut pos = start;
            let mut filled = 0usize;
            let mut used = 0usize;
            let mut first = id == 0;
            let mut rel_line = 0usize;
            while pos < end || used < filled {
                if abort_delegate.load(Ordering::Relaxed) || io_failed.load(Ordering::Relaxed) {
                    return Ok(());
                }
                if used < filled {
                    scratch.buf.copy_within(used..filled, 0);
                }
                filled -= used;
                used = loop {
                    if filled == scratch.buf.len() {
                        let next = (2 * filled).min(i32::MAX as usize);
                        if next == filled {
                            return Err(io::Error::other("line exceeds 2 GiB"));
                        }
                        scratch.buf.resize(next, 0);
                    }
                    let read_start = filled;
                    while filled < scratch.buf.len() && pos < end {
                        let want = ((end - pos) as usize).min(scratch.buf.len() - filled);
                        let n = file.read_at(&mut scratch.buf[filled..filled + want], pos)?;
                        if n == 0 {
                            pos = end;
                            break;
                        }
                        filled += n;
                        pos += n as u64;
                    }
                    if pos >= end {
                        break filled;
                    }
                    if let Some(p) = memrchr(b'\n', &scratch.buf[read_start..filled]) {
                        break read_start + p + 1;
                    }
                };
                if used == 0 {
                    break;
                }
                let raw = &scratch.buf[..used];
                if o.mode == Mode::Rg
                    && first
                    && compatible
                    && (raw.starts_with(b"\xfe\xff") || raw.starts_with(b"\xff\xfe"))
                {
                    abort_delegate.store(true, Ordering::Relaxed);
                    return Ok(());
                }
                let block = if o.mode == Mode::Rg && first {
                    raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(raw)
                } else {
                    raw
                };
                first = false;
                if compatible {
                    let bad = if o.mode == Mode::Rg {
                        memchr(0, block).is_some()
                    } else {
                        grep_needs_delegate_block(o, locale, block)
                    };
                    if bad {
                        abort_delegate.store(true, Ordering::Relaxed);
                        return Ok(());
                    }
                } else if !o.text && memchr(0, block).is_some() {
                    if o.mode == Mode::Rg || o.ignore_binary {
                        break;
                    }
                    abort_delegate.store(true, Ordering::Relaxed);
                    return Ok(());
                }
                if block.is_empty() {
                    continue;
                }
                select_lines(
                    matcher,
                    block,
                    o.invert,
                    &mut scratch.hits,
                    &mut inv_scratch,
                )?;
                if o.count {
                    res.count += scratch.hits.len();
                    continue;
                }
                if o.numbers {
                    let mut cursor = 0;
                    let before_len = res.out.len();
                    for &h in &scratch.hits {
                        res.count += 1;
                        rel_line += memchr_iter(b'\n', &block[cursor..h]).count();
                        cursor = h;
                        let line_slice = &block[h..];
                        let len = memchr(b'\n', line_slice).map_or(line_slice.len(), |p| p + 1);
                        let off = res.out.len();
                        res.out.extend_from_slice(&line_slice[..len]);
                        res.lines.push((rel_line, off, len));
                    }
                    if id + 1 < total || pos < end {
                        rel_line += memchr_iter(b'\n', &block[cursor..]).count();
                    }
                    let added = res.out.len() - before_len + scratch.hits.len() * 12;
                    if compatible
                        && staged_bytes.fetch_add(added, Ordering::Relaxed) + added > OUTPUT_LIMIT
                    {
                        abort_delegate.store(true, Ordering::Relaxed);
                        return Ok(());
                    }
                } else {
                    let before_len = res.out.len();
                    for &h in &scratch.hits {
                        res.count += 1;
                        if prefix {
                            res.out.extend_from_slice(label);
                            res.out.push(b':');
                        }
                        push_line(&mut res.out, &block[h..]);
                    }
                    let added = res.out.len() - before_len;
                    if compatible
                        && staged_bytes.fetch_add(added, Ordering::Relaxed) + added > OUTPUT_LIMIT
                    {
                        abort_delegate.store(true, Ordering::Relaxed);
                        return Ok(());
                    }
                }
            }
            res.total_newlines = rel_line;
            Ok(())
        });
        if ok.is_err() {
            if compatible {
                abort_delegate.store(true, Ordering::Relaxed);
            } else {
                io_failed.store(true, Ordering::Relaxed);
            }
        } else {
            *results[id].lock().unwrap() = res;
        }
    });

    if abort_delegate.load(Ordering::Relaxed) {
        return Ok(None);
    }
    if io_failed.load(Ordering::Relaxed) {
        return Err(io::Error::other("parallel read failed"));
    }
    let total = actual_chunks.load(Ordering::Relaxed);
    let locked: Vec<ChunkResult> = results
        .into_iter()
        .take(total)
        .map(|m| m.into_inner().unwrap())
        .collect();
    let mut count = 0usize;
    if o.count {
        for r in &locked {
            count += r.count;
        }
        let mut out = Vec::with_capacity(64);
        if count > 0 || o.mode == Mode::Grep {
            if prefix {
                out.extend_from_slice(label);
                out.push(b':');
            }
            push_decimal(&mut out, count, b'\n');
            io::stdout().lock().write_all(&out)?;
        }
        return Ok(Some(count > 0));
    }

    if !o.numbers {
        let mut total_bytes = 0usize;
        for r in &locked {
            total_bytes += r.out.len();
            if compatible && total_bytes > OUTPUT_LIMIT {
                return Ok(None);
            }
        }
        let mut stdout = io::stdout().lock();
        for r in &locked {
            count += r.count;
            if !r.out.is_empty() {
                stdout.write_all(&r.out)?;
            }
        }
        return Ok(Some(count > 0));
    }

    let mut base_lines = Vec::with_capacity(total);
    let mut base_line = 1usize;
    let mut est_bytes = 0usize;
    let mut total_hits = 0usize;
    for r in &locked {
        base_lines.push(base_line);
        base_line += r.total_newlines;
        count += r.count;
        total_hits += r.lines.len();
        est_bytes += r.out.len() + r.lines.len() * (10 + if prefix { label.len() + 1 } else { 0 });
    }
    if total_hits >= 8192 && total > 1 {
        let formatted: Vec<Mutex<Vec<u8>>> = (0..total).map(|_| Mutex::default()).collect();
        let fmt_over_limit = AtomicBool::new(false);
        let fmt_bytes = AtomicUsize::new(0);
        let format_chunk = |i: usize| {
            let r = &locked[i];
            let mut buf = Vec::with_capacity(r.out.len() + r.lines.len() * 10);
            let bl = base_lines[i];
            for &(rel, off, len) in &r.lines {
                if prefix {
                    buf.extend_from_slice(label);
                    buf.push(b':');
                }
                push_decimal(&mut buf, bl + rel, b':');
                let slice = &r.out[off..off + len];
                buf.extend_from_slice(slice);
                if !slice.ends_with(b"\n") {
                    buf.push(b'\n');
                }
            }
            if compatible
                && fmt_bytes.fetch_add(buf.len(), Ordering::Relaxed) + buf.len() > OUTPUT_LIMIT
            {
                fmt_over_limit.store(true, Ordering::Relaxed);
                return;
            }
            *formatted[i].lock().unwrap() = buf;
        };
        pool::run_parallel(total, resident, |id, t| {
            if t == 1 {
                for i in 0..total {
                    if fmt_over_limit.load(Ordering::Relaxed) {
                        return;
                    }
                    format_chunk(i);
                }
                return;
            }
            if id < total && !fmt_over_limit.load(Ordering::Relaxed) {
                format_chunk(id);
            }
        });
        if fmt_over_limit.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let mut stdout = io::stdout().lock();
        for slot in formatted {
            let data = slot.into_inner().unwrap();
            if !data.is_empty() {
                stdout.write_all(&data)?;
            }
        }
        return Ok(Some(count > 0));
    }

    let mut staged = Vec::with_capacity(est_bytes.min(OUTPUT_LIMIT));
    for (i, r) in locked.iter().enumerate() {
        let bl = base_lines[i];
        for &(rel, off, len) in &r.lines {
            if prefix {
                staged.extend_from_slice(label);
                staged.push(b':');
            }
            push_decimal(&mut staged, bl + rel, b':');
            let slice = &r.out[off..off + len];
            staged.extend_from_slice(slice);
            if !slice.ends_with(b"\n") {
                staged.push(b'\n');
            }
            if compatible && staged.len() > OUTPUT_LIMIT {
                return Ok(None);
            }
        }
    }
    if !staged.is_empty() {
        io::stdout().lock().write_all(&staged)?;
    }
    Ok(Some(count > 0))
}

#[allow(clippy::too_many_arguments)]
fn scan_one_file_into(
    o: &Options,
    locale: Locale,
    matcher: &Matcher,
    path: &Path,
    prefix: bool,
    compatible: bool,
    buf: &mut Vec<u8>,
    hits: &mut Vec<usize>,
    inv_scratch: &mut Vec<usize>,
    out: &mut Vec<u8>,
    staged_bytes: &AtomicUsize,
    abort_delegate: &AtomicBool,
    found_quiet: &AtomicBool,
) -> io::Result<bool> {
    let mut file = File::open(path)?;
    let label = path_label(o.mode, path);
    let limit = if o.list || o.quiet {
        1
    } else {
        o.limit.unwrap_or(usize::MAX)
    };
    let (mut count, mut line, mut first) = (0, 1usize, true);
    let (mut filled, mut used, mut eof) = (0, 0, false);
    let before_file = out.len();
    buf.truncate(BLOCK_SIZE);
    while count < limit && !eof {
        if abort_delegate.load(Ordering::Relaxed)
            || (o.quiet && found_quiet.load(Ordering::Relaxed))
        {
            return Ok(false);
        }
        if used < filled {
            buf.copy_within(used..filled, 0);
        }
        filled -= used;
        used = loop {
            if filled == buf.len() {
                let next = (2 * filled).min(i32::MAX as usize);
                if next == filled {
                    return Err(io::Error::other("line exceeds 2 GiB"));
                }
                buf.resize(next, 0);
            }
            let start = filled;
            while filled < buf.len() {
                match file.read(&mut buf[filled..]) {
                    Ok(0) => {
                        eof = true;
                        break;
                    }
                    Ok(n) => filled += n,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => return Err(e),
                }
            }
            if eof {
                break filled;
            }
            if let Some(p) = memrchr(b'\n', &buf[start..filled]) {
                break start + p + 1;
            }
        };
        if used == 0 {
            break;
        }
        let raw = &buf[..used];
        if o.mode == Mode::Rg
            && first
            && compatible
            && (raw.starts_with(b"\xfe\xff") || raw.starts_with(b"\xff\xfe"))
        {
            abort_delegate.store(true, Ordering::Relaxed);
            return Ok(false);
        }
        let block = if o.mode == Mode::Rg && first {
            raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(raw)
        } else {
            raw
        };
        first = false;
        if compatible {
            let bad = if o.mode == Mode::Rg {
                memchr(0, block).is_some()
            } else {
                grep_needs_delegate_block(o, locale, block)
            };
            if bad {
                abort_delegate.store(true, Ordering::Relaxed);
                return Ok(false);
            }
        } else if !o.text && memchr(0, block).is_some() {
            if o.mode == Mode::Rg || o.ignore_binary {
                break;
            }
            if !o.count && !o.list && !o.quiet {
                // Match non-compatible binary handling by stopping output.
                break;
            }
        }
        if block.is_empty() {
            continue;
        }
        select_lines(matcher, block, o.invert, hits, inv_scratch)?;
        let before_block = out.len();
        let mut cursor = 0;
        for &start in hits.iter() {
            count += 1;
            if !o.quiet && !o.list && !o.count {
                if prefix {
                    out.extend_from_slice(label);
                    out.push(b':');
                }
                if o.numbers {
                    line += memchr_iter(b'\n', &block[cursor..start]).count();
                    push_decimal(out, line, b':');
                    cursor = start;
                }
                push_line(out, &block[start..]);
            }
            if count == limit {
                break;
            }
        }
        if o.numbers && !eof {
            line += memchr_iter(b'\n', &block[cursor..]).count();
        }
        let added = out.len() - before_block;
        if compatible
            && added > 0
            && staged_bytes.fetch_add(added, Ordering::Relaxed) + added > OUTPUT_LIMIT
        {
            abort_delegate.store(true, Ordering::Relaxed);
            return Ok(false);
        }
    }
    if !o.quiet {
        let before_tail = out.len();
        if o.list && count > 0 {
            out.extend_from_slice(label);
            out.push(b'\n');
        } else if o.count && (count > 0 || o.mode == Mode::Grep) {
            if prefix {
                out.extend_from_slice(label);
                out.push(b':');
            }
            push_decimal(out, count, b'\n');
        }
        let added = out.len() - before_tail;
        if compatible
            && added > 0
            && staged_bytes.fetch_add(added, Ordering::Relaxed) + added > OUTPUT_LIMIT
        {
            abort_delegate.store(true, Ordering::Relaxed);
            out.truncate(before_file);
            return Ok(false);
        }
    }
    if count > 0 && o.quiet {
        found_quiet.store(true, Ordering::Relaxed);
    }
    Ok(count > 0)
}

struct WorkQueue {
    items: VecDeque<Vec<(usize, PathBuf)>>,
    closed: bool,
}

#[allow(clippy::too_many_arguments)]
fn run_walk_parallel(
    o: &Options,
    locale: Locale,
    matcher: &mut Matcher,
    walk: WalkBuilder,
    implicit: bool,
    prefix: bool,
    compatible: bool,
    resident: bool,
) -> io::Result<Option<(bool, bool)>> {
    matcher.prepare_parallel();
    let mut iter = walk.build();
    let mut initial = Vec::with_capacity(8);
    let mut failed = false;
    while initial.len() < 5 {
        let Some(entry) = iter.next() else {
            break;
        };
        let entry = match entry {
            Ok(e) => e,
            Err(_) if compatible => return Ok(None),
            Err(e) => {
                if !o.no_messages {
                    eprintln!("{}: {e}", o.prog());
                }
                failed = true;
                continue;
            }
        };
        if compatible && entry.error().is_some() {
            return Ok(None);
        }
        if !entry.is_stdin() && !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let p = entry.path();
        let path = if entry.is_stdin() {
            PathBuf::from("-")
        } else if implicit {
            p.strip_prefix(".").unwrap_or(p).to_path_buf()
        } else {
            p.to_path_buf()
        };
        initial.push(path);
    }

    // Small directory (<= 4 files): stay single-threaded with zero sync cost.
    if initial.len() < 5 {
        let staged_bytes = AtomicUsize::new(0);
        let abort_delegate = AtomicBool::new(false);
        let found_quiet = AtomicBool::new(false);
        let mut found = false;
        let mut out = Vec::new();
        let mut inv_scratch = Vec::new();
        pool::with_scratch(BLOCK_SIZE, |scratch| {
            for path in &initial {
                match scan_one_file_into(
                    o,
                    locale,
                    matcher,
                    path,
                    prefix,
                    compatible,
                    &mut scratch.buf,
                    &mut scratch.hits,
                    &mut inv_scratch,
                    &mut out,
                    &staged_bytes,
                    &abort_delegate,
                    &found_quiet,
                ) {
                    Ok(hit) => {
                        found |= hit;
                        if hit && o.quiet {
                            break;
                        }
                    }
                    Err(_) if compatible => {
                        abort_delegate.store(true, Ordering::Relaxed);
                        break;
                    }
                    Err(e) => {
                        if !o.no_messages {
                            eprintln!("{}: {}: {e}", o.prog(), path.display());
                        }
                        failed = true;
                    }
                }
                if abort_delegate.load(Ordering::Relaxed) {
                    break;
                }
            }
        });
        if abort_delegate.load(Ordering::Relaxed) {
            return Ok(None);
        }
        if !out.is_empty() {
            io::stdout().lock().write_all(&out)?;
        }
        return Ok(Some((found, failed)));
    }

    let queue = Mutex::new(WorkQueue {
        items: VecDeque::new(),
        closed: false,
    });
    let queue_cv = Condvar::new();
    {
        let mut q = queue.lock().unwrap();
        for (seq, path) in initial.into_iter().enumerate() {
            q.items.push_back(vec![(seq, path)]);
        }
    }
    let abort_delegate = AtomicBool::new(false);
    let found_quiet = AtomicBool::new(false);
    let found_any = AtomicBool::new(false);
    let failed_any = AtomicBool::new(failed);
    let staged_bytes = AtomicUsize::new(0);
    let ordered = o.sort;
    let max_t = pool::max_threads();
    let worker_outputs: Vec<Mutex<Vec<u8>>> = (0..max_t).map(|_| Mutex::default()).collect();
    let ordered_outputs: Mutex<Vec<(usize, Vec<u8>)>> = Mutex::default();
    let walk_iter = Mutex::new(Some(iter));

    pool::run_parallel(max_t, resident, |id, _total| {
        if id == 0 {
            struct CloseGuard<'a>(&'a Mutex<WorkQueue>, &'a Condvar);
            impl Drop for CloseGuard<'_> {
                fn drop(&mut self) {
                    let mut q = self.0.lock().unwrap();
                    q.closed = true;
                    self.1.notify_all();
                }
            }
            let _close = CloseGuard(&queue, &queue_cv);
            if let Some(iter) = walk_iter.lock().unwrap().take() {
                let mut seq = 5usize;
                let mut batch = Vec::with_capacity(4);
                for entry in iter {
                    if abort_delegate.load(Ordering::Relaxed)
                        || (o.quiet && found_quiet.load(Ordering::Relaxed))
                    {
                        break;
                    }
                    let entry = match entry {
                        Ok(e) => e,
                        Err(_) if compatible => {
                            abort_delegate.store(true, Ordering::Relaxed);
                            break;
                        }
                        Err(e) => {
                            if !o.no_messages {
                                eprintln!("{}: {e}", o.prog());
                            }
                            failed_any.store(true, Ordering::Relaxed);
                            continue;
                        }
                    };
                    if compatible && entry.error().is_some() {
                        abort_delegate.store(true, Ordering::Relaxed);
                        break;
                    }
                    if !entry.is_stdin() && !entry.file_type().is_some_and(|t| t.is_file()) {
                        continue;
                    }
                    let p = entry.path();
                    let path = if entry.is_stdin() {
                        PathBuf::from("-")
                    } else if implicit {
                        p.strip_prefix(".").unwrap_or(p).to_path_buf()
                    } else {
                        p.to_path_buf()
                    };
                    batch.push((seq, path));
                    seq += 1;
                    let batch_target = if seq < 24 { 2 } else { 4 };
                    if batch.len() >= batch_target {
                        let mut q = queue.lock().unwrap();
                        q.items
                            .push_back(std::mem::replace(&mut batch, Vec::with_capacity(4)));
                        queue_cv.notify_one();
                    }
                }
                if !batch.is_empty() && !abort_delegate.load(Ordering::Relaxed) {
                    let mut q = queue.lock().unwrap();
                    q.items.push_back(batch);
                    queue_cv.notify_one();
                }
            }
            // Drop `_close` before helping scan so waiting workers see `closed = true`.
        }

        let mut local_out = Vec::new();
        let mut local_ordered = Vec::new();
        let mut inv_scratch = Vec::new();
        pool::with_scratch(BLOCK_SIZE, |scratch| {
            loop {
                if abort_delegate.load(Ordering::Relaxed)
                    || (o.quiet && found_quiet.load(Ordering::Relaxed))
                {
                    break;
                }
                let batch = {
                    let mut q = queue.lock().unwrap();
                    loop {
                        if abort_delegate.load(Ordering::Relaxed)
                            || (o.quiet && found_quiet.load(Ordering::Relaxed))
                        {
                            break None;
                        }
                        if let Some(b) = q.items.pop_front() {
                            break Some(b);
                        }
                        if q.closed {
                            break None;
                        }
                        q = queue_cv.wait(q).unwrap();
                    }
                };
                let Some(batch) = batch else {
                    break;
                };
                for (seq, path) in batch {
                    if abort_delegate.load(Ordering::Relaxed)
                        || (o.quiet && found_quiet.load(Ordering::Relaxed))
                    {
                        break;
                    }
                    let mut single_out = Vec::new();
                    let target = if ordered {
                        &mut single_out
                    } else {
                        &mut local_out
                    };
                    match scan_one_file_into(
                        o,
                        locale,
                        matcher,
                        &path,
                        prefix,
                        compatible,
                        &mut scratch.buf,
                        &mut scratch.hits,
                        &mut inv_scratch,
                        target,
                        &staged_bytes,
                        &abort_delegate,
                        &found_quiet,
                    ) {
                        Ok(hit) => {
                            if hit {
                                found_any.store(true, Ordering::Relaxed);
                            }
                            if ordered && !single_out.is_empty() {
                                local_ordered.push((seq, single_out));
                            }
                        }
                        Err(_) if compatible => {
                            abort_delegate.store(true, Ordering::Relaxed);
                            break;
                        }
                        Err(e) => {
                            if !o.no_messages {
                                eprintln!("{}: {}: {e}", o.prog(), path.display());
                            }
                            failed_any.store(true, Ordering::Relaxed);
                        }
                    }
                }
            }
        });
        if ordered {
            if !local_ordered.is_empty() {
                ordered_outputs.lock().unwrap().extend(local_ordered);
            }
        } else if !local_out.is_empty() {
            *worker_outputs[id].lock().unwrap() = local_out;
        }
    });

    if abort_delegate.load(Ordering::Relaxed) {
        return Ok(None);
    }
    let mut stdout = io::stdout().lock();
    if ordered {
        let mut chunks = ordered_outputs.into_inner().unwrap();
        chunks.sort_unstable_by_key(|(seq, _)| *seq);
        for (_, data) in chunks {
            stdout.write_all(&data)?;
        }
    } else {
        for slot in worker_outputs {
            let data = slot.into_inner().unwrap();
            if !data.is_empty() {
                stdout.write_all(&data)?;
            }
        }
    }
    Ok(Some((
        found_any.load(Ordering::Relaxed),
        failed_any.load(Ordering::Relaxed),
    )))
}

#[allow(clippy::too_many_arguments)]
fn run_paths_parallel(
    o: &Options,
    locale: Locale,
    matcher: &mut Matcher,
    paths: &[PathBuf],
    prefix: bool,
    compatible: bool,
    resident: bool,
) -> io::Result<Option<(bool, bool)>> {
    matcher.prepare_parallel();
    let next = AtomicUsize::new(0);
    let abort_delegate = AtomicBool::new(false);
    let found_quiet = AtomicBool::new(false);
    let found_any = AtomicBool::new(false);
    let failed_any = AtomicBool::new(false);
    let staged_bytes = AtomicUsize::new(0);
    let outputs: Vec<Mutex<Vec<u8>>> = (0..paths.len()).map(|_| Mutex::default()).collect();
    let threads = paths.len().min(pool::max_threads());

    pool::run_parallel(threads, resident, |_id, _total| {
        let mut inv_scratch = Vec::new();
        pool::with_scratch(BLOCK_SIZE, |scratch| {
            loop {
                if abort_delegate.load(Ordering::Relaxed)
                    || (o.quiet && found_quiet.load(Ordering::Relaxed))
                {
                    break;
                }
                let idx = next.fetch_add(1, Ordering::Relaxed);
                if idx >= paths.len() {
                    break;
                }
                let mut local = Vec::new();
                match scan_one_file_into(
                    o,
                    locale,
                    matcher,
                    &paths[idx],
                    prefix,
                    compatible,
                    &mut scratch.buf,
                    &mut scratch.hits,
                    &mut inv_scratch,
                    &mut local,
                    &staged_bytes,
                    &abort_delegate,
                    &found_quiet,
                ) {
                    Ok(hit) => {
                        if hit {
                            found_any.store(true, Ordering::Relaxed);
                        }
                        if !local.is_empty() {
                            *outputs[idx].lock().unwrap() = local;
                        }
                    }
                    Err(_) if compatible => {
                        abort_delegate.store(true, Ordering::Relaxed);
                        break;
                    }
                    Err(e) => {
                        if !o.no_messages {
                            eprintln!("{}: {}: {e}", o.prog(), paths[idx].display());
                        }
                        failed_any.store(true, Ordering::Relaxed);
                    }
                }
            }
        });
    });

    if abort_delegate.load(Ordering::Relaxed) {
        return Ok(None);
    }
    let mut stdout = io::stdout().lock();
    for slot in outputs {
        let data = slot.into_inner().unwrap();
        if !data.is_empty() {
            stdout.write_all(&data)?;
        }
    }
    Ok(Some((
        found_any.load(Ordering::Relaxed),
        failed_any.load(Ordering::Relaxed),
    )))
}

// Retain the last compiled query and its bounded index. Every call opens and reads the
// current files, rebuilds the walk and starts with new counters.
struct Query {
    mode: Mode,
    syntax: Syntax,
    locale: Locale,
    patterns: Vec<String>,
    insensitive: bool,
    word: bool,
    line_exact: bool,
    format: (bool, bool, bool, bool, bool),
    matcher: Matcher,
    index: Option<Index>,
}

thread_local! {
    static LAST: RefCell<Option<Query>> = const { RefCell::new(None) };
}

fn take_matcher(o: &Options, locale: Locale, reuse: bool) -> io::Result<(Matcher, Option<Index>)> {
    if o.files {
        return Ok((Matcher::Files, None));
    }
    let format = (o.numbers, o.quiet, o.count, o.list, o.invert);
    if let Some(q) = LAST.take()
        && q.mode == o.mode
        && q.syntax == o.syntax
        && q.locale == locale
        && q.patterns == o.patterns
        && q.insensitive == o.insensitive
        && q.word == o.word
        && q.line_exact == o.line_exact
    {
        let index = reuse.then(|| {
            if q.format == format {
                q.index.unwrap_or_default()
            } else {
                Index::default()
            }
        });
        return Ok((q.matcher, index));
    }
    Ok((Matcher::new(o, locale)?, reuse.then(Index::default)))
}

fn save_query(o: &Options, locale: Locale, matcher: Matcher, index: Option<Index>) {
    if !o.files {
        LAST.set(Some(Query {
            mode: o.mode,
            syntax: o.syntax,
            locale,
            patterns: o.patterns.clone(),
            insensitive: o.insensitive,
            word: o.word,
            line_exact: o.line_exact,
            format: (o.numbers, o.quiet, o.count, o.list, o.invert),
            matcher,
            index,
        }));
    }
}

fn run(
    o: Options,
    locale: Locale,
    compatible: bool,
    reuse: bool,
    resident: bool,
) -> io::Result<u8> {
    let implicit = o.paths.is_empty();
    let mut paths = o.paths.clone();
    if implicit {
        match o.mode {
            Mode::Rg => {
                let stdin = std::fs::metadata("/dev/stdin").is_ok_and(|m| {
                    m.is_file() || m.file_type().is_fifo() || m.file_type().is_socket()
                });
                paths.push(if !o.files && stdin { "-" } else { "." }.into());
            }
            Mode::Grep => {
                paths.push(if o.recursive { "." } else { "-" }.into());
            }
        }
    }

    if compatible
        && (o.limit == Some(0)
            || [o.files, o.list, o.count, o.quiet]
                .into_iter()
                .filter(|v| *v)
                .count()
                > 1)
    {
        return Ok(DELEGATE);
    }

    let mut buffer_len = BLOCK_SIZE;
    let mut single_file_len: Option<u64> = None;
    let mut all_explicit_files = false;
    let single = match o.mode {
        Mode::Rg => {
            if compatible {
                if paths.len() != 1
                    || paths[0] == Path::new("-")
                    || (o.syntax != Syntax::Fixed
                        && o.patterns.iter().any(|p| {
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
                if info.is_file() {
                    single_file_len = Some(info.len());
                    if info.len() < BLOCK_SIZE as u64 {
                        buffer_len = (info.len() as usize + 1).max(8192);
                    }
                }
                info.is_file()
            } else if paths.len() == 1 && paths[0] == Path::new("-") {
                true
            } else if paths.len() == 1 {
                if let Ok(info) = paths[0].metadata()
                    && info.is_file()
                {
                    single_file_len = Some(info.len());
                    true
                } else {
                    false
                }
            } else {
                false
            }
        }
        Mode::Grep => {
            if paths.len() == 1 && paths[0] == Path::new("-") {
                if compatible {
                    if locale == Locale::Utf8 && (o.insensitive || o.word) {
                        return Ok(DELEGATE);
                    }
                    let is_fifo =
                        std::fs::metadata("/dev/stdin").is_ok_and(|m| m.file_type().is_fifo());
                    if !is_fifo {
                        return Ok(DELEGATE);
                    }
                }
                true
            } else if !o.recursive {
                if compatible {
                    for p in &paths {
                        if p == Path::new("-") {
                            return Ok(DELEGATE);
                        }
                        let info = p.metadata()?;
                        if !info.is_file() {
                            return Ok(DELEGATE);
                        }
                    }
                }
                all_explicit_files = paths
                    .iter()
                    .all(|p| p != Path::new("-") && p.metadata().is_ok_and(|m| m.is_file()));
                if paths.len() == 1
                    && let Ok(info) = paths[0].metadata()
                    && info.is_file()
                {
                    single_file_len = Some(info.len());
                    if info.len() < BLOCK_SIZE as u64 {
                        buffer_len = (info.len() as usize + 1).max(8192);
                    }
                    true
                } else {
                    false
                }
            } else {
                if compatible {
                    for p in &paths {
                        if p == Path::new("-") {
                            return Ok(DELEGATE);
                        }
                        let info = p.metadata()?;
                        if !(info.is_file() || info.is_dir()) {
                            return Ok(DELEGATE);
                        }
                    }
                }
                false
            }
        }
    };

    if o.limit == Some(0) {
        return Ok(1);
    }

    let prefix = match o.mode {
        Mode::Rg => o.filenames.unwrap_or(!single),
        Mode::Grep => o.filenames.unwrap_or(paths.len() > 1 || o.recursive),
    };
    let is_pipe = single && paths[0] == Path::new("-");

    // Validate globs even on explicit files in the prefixed rg interface.
    let globs = if o.globs.is_empty() {
        None
    } else {
        let mut builder = OverrideBuilder::new(".");
        for glob in &o.globs {
            builder.add(glob).map_err(invalid)?;
        }
        Some(builder.build().map_err(invalid)?)
    };

    let reuse = reuse
        && !is_pipe
        && single
        && o.limit.is_none()
        && (!prefix || o.count || o.list || o.quiet);
    let (mut matcher, index) = take_matcher(&o, locale, reuse)?;

    // Parallel large single-file scan when uncached or larger than the 4 MiB cache budget.
    let can_parallel_file = single
        && !is_pipe
        && !o.files
        && !o.list
        && !o.quiet
        && o.limit.is_none()
        && single_file_len
            .is_some_and(|n| n >= PARALLEL_FILE_MIN && (!reuse || n > 4 * 1024 * 1024));
    if can_parallel_file {
        let file = File::open(&paths[0])?;
        let file_len = single_file_len.unwrap();
        match run_file_parallel(
            &o,
            locale,
            &mut matcher,
            &paths[0],
            &file,
            file_len,
            prefix,
            compatible,
            resident,
        )? {
            None => return Ok(DELEGATE),
            Some(found) => {
                save_query(&o, locale, matcher, index);
                return Ok(if found { 0 } else { 1 });
            }
        }
    }

    // Parallel multi-file explicit path search (e.g., `grep -n pat f1 f2 ... fN`).
    if !single && all_explicit_files && paths.len() >= 4 && !o.files {
        match run_paths_parallel(
            &o,
            locale,
            &mut matcher,
            &paths,
            prefix,
            compatible,
            resident,
        )? {
            None => return Ok(DELEGATE),
            Some((found, failed)) => {
                if !failed {
                    save_query(&o, locale, matcher, None);
                }
                return Ok(if failed {
                    2
                } else if found {
                    0
                } else {
                    1
                });
            }
        }
    }

    // Parallel recursive directory search (for both `rg` and `grep -r/-R`).
    let has_stdin = paths.iter().any(|p| p == Path::new("-"));
    if !single && !all_explicit_files && !o.files && !has_stdin {
        let mut walk = WalkBuilder::new(&paths[0]);
        for path in &paths[1..] {
            walk.add(path);
        }
        match o.mode {
            Mode::Rg => {
                walk.standard_filters(!o.no_ignore)
                    .hidden(!o.hidden)
                    .skip_stdout(true);
                if let Some(globs) = globs {
                    walk.overrides(globs);
                }
                if !o.no_ignore {
                    walk.add_custom_ignore_filename(".rgignore");
                }
                if o.sort {
                    walk.sort_by_file_path(|a, b| a.cmp(b));
                }
            }
            Mode::Grep => {
                walk.standard_filters(false)
                    .hidden(false)
                    .follow_links(o.follow_links)
                    .skip_stdout(true);
            }
        }
        match run_walk_parallel(
            &o,
            locale,
            &mut matcher,
            walk,
            implicit,
            prefix,
            compatible,
            resident,
        )? {
            None => return Ok(DELEGATE),
            Some((found, failed)) => {
                if !failed {
                    save_query(&o, locale, matcher, None);
                }
                return Ok(if failed {
                    2
                } else if found {
                    0
                } else {
                    1
                });
            }
        }
    }

    // Fast sequential path: small/medium single file, pipe, `--files`, or < 4 explicit files.
    let use_staged = compatible && !is_pipe;
    let init_buf = if o.files { 0 } else { buffer_len };
    let mut dummy_buf = Vec::new();
    let mut dummy_hits = Vec::new();
    pool::with_scratch(init_buf, |scratch| -> io::Result<u8> {
        let (buf_ref, hits_ref) = if o.files {
            (&mut dummy_buf, &mut dummy_hits)
        } else {
            (&mut scratch.buf, &mut scratch.hits)
        };
        let mut search = Search {
            opt: &o,
            locale,
            matcher,
            index,
            out: if use_staged {
                Output::Staged(Vec::new())
            } else {
                Output::Direct(io::BufWriter::new(io::stdout().lock()))
            },
            buf: buf_ref,
            hits: hits_ref,
            inv_scratch: Vec::new(),
            next_block: 0,
            prefix,
        };
        let (mut found, mut failed) = (false, false);
        if single {
            found = search.visit(&paths[0])?;
        } else if all_explicit_files {
            for path in &paths {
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
                        if !o.no_messages {
                            eprintln!("{}: {}: {e}", o.prog(), path.display());
                        }
                        failed = true;
                    }
                }
            }
        } else {
            // `rg --files` path listing (no file reads).
            let mut walk = WalkBuilder::new(&paths[0]);
            for path in &paths[1..] {
                walk.add(path);
            }
            walk.standard_filters(!o.no_ignore)
                .hidden(!o.hidden)
                .skip_stdout(true);
            if let Some(globs) = globs {
                walk.overrides(globs);
            }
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
                let _ = writeln!(io::stderr(), "{}: {e}", o.prog());
                return Ok(2);
            }
        }
        if !failed {
            save_query(&o, locale, search.matcher, search.index);
        }
        Ok(if failed {
            2
        } else if found {
            0
        } else {
            1
        })
    })
}

fn execute_mode(
    mode: Mode,
    args: impl Iterator<Item = OsString>,
    compatible: bool,
    resident: bool,
) -> u8 {
    let args: Vec<_> = args.collect();
    let locale = if mode == Mode::Grep {
        ctype_locale()
    } else {
        Locale::Utf8
    };
    if compatible {
        if io::stdout().is_terminal() || args.iter().any(|a| a == "--help" || a == "--version") {
            return DELEGATE;
        }
        match mode {
            Mode::Rg => {
                if std::env::var_os("RIPGREP_CONFIG_PATH").is_some_and(|s| !s.is_empty()) {
                    return DELEGATE;
                }
            }
            Mode::Grep => {
                if locale == Locale::Other
                    || std::env::var_os("GREP_OPTIONS").is_some_and(|s| !s.is_empty())
                    || std::env::var_os("POSIXLY_CORRECT").is_some()
                {
                    return DELEGATE;
                }
            }
        }
    }
    let parsed = match mode {
        Mode::Rg => options_rg(args.into_iter()),
        Mode::Grep => options_grep(args.into_iter()),
    };
    let result = parsed.and_then(|o| match o {
        None => Ok(0),
        Some(o) => {
            let reuse = resident
                && compatible
                && std::env::var_os("SQUID_TOOLS_CACHE").is_none_or(|v| v != "0");
            run(o, locale, compatible, reuse, resident)
        }
    });
    match result {
        Err(_) if compatible => DELEGATE,
        Ok(code) => code,
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => 0,
        Err(e) => {
            let prog = match mode {
                Mode::Rg => "rg",
                Mode::Grep => "grep",
            };
            let _ = writeln!(io::stderr(), "{prog}: {e}");
            2
        }
    }
}

pub fn execute(args: impl Iterator<Item = OsString>, compatible: bool, resident: bool) -> u8 {
    execute_mode(Mode::Rg, args, compatible, resident)
}

pub fn execute_grep(args: impl Iterator<Item = OsString>, compatible: bool, resident: bool) -> u8 {
    execute_mode(Mode::Grep, args, compatible, resident)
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
        let prog = args
            .first()
            .map(|p| unsafe { CStr::from_ptr(*p) }.to_bytes())
            .unwrap_or(b"rg");
        let mode = if prog == b"grep" {
            Mode::Grep
        } else {
            Mode::Rg
        };
        execute_mode(
            mode,
            args.iter()
                .skip(1)
                .map(|p| OsString::from_vec(unsafe { CStr::from_ptr(*p) }.to_bytes().to_vec())),
            compatible != 0,
            true,
        ) as i32
    })
    .unwrap_or(2)
}

#[unsafe(no_mangle)]
pub extern "C" fn squid_search_drop() {
    LAST.set(None);
    pool::drop_pool();
    scanner::drop_guest();
}
