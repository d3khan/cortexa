use crate::app::App;
use crate::startup;
use crate::support::{toast_model, update_ui};
use crate::MainWindow;
use slint::Weak;
use std::sync::Arc;

/// Open the Paystack checkout page in the default browser.
async fn open_checkout(app: &App, weak: &Weak<MainWindow>) {
    match app.initialize_payment().await {
        Ok(url) => {
            if let Err(e) = opener::open(&url) {
                tracing::warn!("failed to open checkout URL: {}", e);
            }
        }
        Err(e) => update_ui(weak, move |window| {
            window.set_toasts(toast_model(format!("Payment error: {}", e), "error", 4000));
        }),
    }
}

pub(crate) fn register(window: &MainWindow, app: &Arc<App>, weak: &Weak<MainWindow>) {
    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_toggleTheme(move || {
            let app = app.clone();
            let weak = weak.clone();
            tokio::spawn(async move {
                let is_dark = app.toggle_theme().await;
                update_ui(&weak, move |window| window.set_isDarkMode(is_dark));
            });
        });
    }

    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_toggleSidebar(move || {
            let app = app.clone();
            let weak = weak.clone();
            tokio::spawn(async move {
                let collapsed = app.toggle_sidebar().await;
                update_ui(&weak, move |window| window.set_sidebarCollapsed(collapsed));
            });
        });
    }

    {
        let weak = weak.clone();
        window.on_showSettings(move || {
            update_ui(&weak, move |window| window.set_showSettingsModal(true));
        });
    }

    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_showUpgrade(move || {
            let app = app.clone();
            let weak = weak.clone();
            tokio::spawn(async move {
                open_checkout(&app, &weak).await;
            });
        });
    }

    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_initializePayment(move || {
            let app = app.clone();
            let weak = weak.clone();
            tokio::spawn(async move {
                open_checkout(&app, &weak).await;
            });
        });
    }

    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_ensureGuestSession(move || {
            startup::spawn_guest_session(app.clone(), weak.clone());
        });
    }
}
