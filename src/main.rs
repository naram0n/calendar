// No console window on Windows release and debug builds.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    #[cfg(windows)]
    {
        std::process::exit(yearview::win32::run());
    }
    #[cfg(not(windows))]
    {
        eprintln!(
            "Year View opens a window on Windows only.\n\
             On this system, run `cargo run --release --example snapshot` to render preview images."
        );
        std::process::exit(1);
    }
}
