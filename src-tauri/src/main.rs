// Prevents an extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if std::env::args().any(|arg| arg == "--selftest") {
        std::process::exit(novamind_lib::selftest::run());
    }
    novamind_lib::run();
}
