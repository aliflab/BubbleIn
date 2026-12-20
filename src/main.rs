mod ai;
mod app;
mod components;
mod csv;
mod download;
mod icons;
mod layout;
mod model;
mod ocr;
mod share;
mod storage;
mod store;

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(app::App);
}
