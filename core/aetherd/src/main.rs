//! The Aether HF station daemon. Its run is the library's [`aetherd::daemon`].

fn main() -> std::process::ExitCode {
    aetherd::daemon::main()
}
