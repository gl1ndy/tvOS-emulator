mod boot;
mod devices;

fn main() {
    if let Err(error) = boot::run() {
        eprintln!();
        eprintln!("[FATAL] Emulator initialization failed:");
        eprintln!("{error}");
        std::process::exit(1);
    }
}
