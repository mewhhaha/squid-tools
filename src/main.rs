use std::env;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let code = squid_rg::execute(env::args_os().skip(1), true, false);
    if code != squid_rg::DELEGATE {
        return code.into();
    }
    // Preserve argv, environment and descriptors, skipping our own PATH entry.
    if let (Ok(me), Some(path)) = (std::fs::metadata("/proc/self/exe"), env::var_os("PATH")) {
        for dir in env::split_paths(&path) {
            let file = dir.join("rg");
            if file
                .metadata()
                .is_ok_and(|m| (m.dev(), m.ino()) != (me.dev(), me.ino()))
            {
                let _ = Command::new(file)
                    .arg0("rg")
                    .args(env::args_os().skip(1))
                    .exec();
            }
        }
    }
    eprintln!("rg: original tool not found on PATH");
    ExitCode::from(127)
}
