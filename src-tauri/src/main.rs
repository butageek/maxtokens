// Release builds hide the console window; the tray is the interface. (The CLI
// is a separate binary, `crates/usage-cli`.)
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    maxtokens_lib::run()
}
