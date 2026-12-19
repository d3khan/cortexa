slint::include_modules!();

mod api;
mod app;
mod handlers;
mod startup;
mod state;
mod support;

use crate::app::App;
use std::sync::Arc;

fn main() {
    let runtime = tokio::runtime::Runtime::new().expect("failed to create Tokio runtime");

    let window = MainWindow::new().expect("failed to create Slint window");
    let app = Arc::new(App::new());
    let weak = window.as_weak();

    startup::apply_initial_state(&window, runtime.block_on(app.snapshot()));

    // Keep the runtime context alive for the whole event loop so callbacks can spawn tasks.
    let _runtime_guard = runtime.enter();
    startup::spawn_guest_session(app.clone(), weak.clone());
    startup::spawn_initial_conversation_load(app.clone(), weak.clone());
    handlers::register_all(&window, &app, &weak);

    window.show().expect("failed to show Slint window");
    slint::run_event_loop().expect("Slint event loop failed");
}
