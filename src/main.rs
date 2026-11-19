#![windows_subsystem = "windows"]

mod ui;

fn main() {
    if let Err(error) = ui::run() {
        ui::show_startup_error(&error);
        std::process::exit(1);
    }
}
