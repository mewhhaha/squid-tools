fn main() -> std::process::ExitCode {
    squid_rg::execute(std::env::args_os().skip(1)).into()
}
