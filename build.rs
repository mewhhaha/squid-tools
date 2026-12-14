use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=src/search.sq");
    for var in ["SQUID", "WTIME_AOT_BIN", "SQUIDC_BIN", "CFLAGS"] {
        println!("cargo:rerun-if-env-changed={var}");
    }
    let squid = env::var_os("SQUID").unwrap_or_else(|| "squid".into());
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let wasm = out.join("search.wasm");
    let dir = out.join("scan");
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    assert!(
        Command::new(&squid)
            .args(["build", "src/search.sq"])
            .arg(&wasm)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new(&squid)
            .arg("aot")
            .arg(wasm)
            .args(["--backend", "c", "--cdylib", "-o"])
            .arg(&dir)
            .status()
            .unwrap()
            .success()
    );
    let mut build = cc::Build::new();
    for file in fs::read_dir(dir).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "c") {
            build.file(path);
        }
    }
    build
        .warnings(false)
        .define("WT_LINEAR_MEMORY_NO_THP", "1")
        .flag("-ffp-contract=off")
        .compile("search");
}
