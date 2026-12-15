use std::env;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let tool = env::args_os()
        .next()
        .and_then(|a| {
            Path::new(&a)
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "rg".to_owned());
    let is_grep = tool == "grep";
    let code = if is_grep {
        squid_rg::execute_grep(env::args_os().skip(1), true, false)
    } else {
        squid_rg::execute(env::args_os().skip(1), true, false)
    };
    if code != squid_rg::DELEGATE {
        return code.into();
    }
    let orig = if is_grep { "grep" } else { "rg" };
    // Preserve argv, environment and descriptors, skipping our own PATH entry.
    if let (Ok(me), Some(path)) = (std::fs::metadata("/proc/self/exe"), env::var_os("PATH")) {
        for dir in env::split_paths(&path) {
            let file = dir.join(orig);
            if file
                .metadata()
                .is_ok_and(|m| (m.dev(), m.ino()) != (me.dev(), me.ino()))
            {
                let _ = Command::new(file)
                    .arg0(orig)
                    .args(env::args_os().skip(1))
                    .exec();
            }
        }
    }
    eprintln!("{orig}: original tool not found on PATH");
    ExitCode::from(127)
}
