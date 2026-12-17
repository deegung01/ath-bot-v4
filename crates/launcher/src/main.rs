#![windows_subsystem = "windows"]

mod app;
mod connectivity;
mod envfile;
mod keys;
mod paths;
mod process;
mod settings;

fn main() {
    app::run_app();
}
