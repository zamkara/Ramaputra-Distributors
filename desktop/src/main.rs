#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if std::env::args().any(|argument| argument == "--worker") {
        distributor_lib::worker()
    }
    distributor_lib::run()
}
