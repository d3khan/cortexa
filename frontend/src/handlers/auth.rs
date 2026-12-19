use crate::app::App;
use crate::support::{toast_model, update_ui, welcome_message};
use crate::MainWindow;
use slint::Weak;
use std::sync::Arc;

pub(crate) fn register(window: &MainWindow, app: &Arc<App>, weak: &Weak<MainWindow>) {
    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_login(move |email_or_username, password| {
            let app = app.clone();
            let weak = weak.clone();
            tokio::spawn(async move {
                match app
                    .login(email_or_username.to_string(), password.to_string())
                    .await
                {
                    Ok(auth) => {
                        {
                            let mut state = app.state.lock().await;
                            state.token = Some(auth.token.clone());
                            state.user_email = Some(auth.email.clone());
                            state.username = Some(auth.username.clone());
                            state.is_authenticated = true;
                            state.is_premium = auth.is_premium;
                            state.guest_token = None;
                            state.guest_id = None;
                            state.save();
                        }
                        let welcome = welcome_message(&auth.username);
                        update_ui(&weak, move |window| {
                            window.set_isAuthenticated(true);
                            window.set_isPremium(auth.is_premium);
                            window.set_username(auth.username.into());
                            window.set_email(auth.email.into());
                            window.set_token(auth.token.into());
                            window.set_showAuthModal(false);
                            window.set_authView("login".into());
                            window.set_guestMessageCount(0);
                            window.set_guestLimitReached(false);
                            window.set_toasts(toast_model(welcome, "success", 4000));
                        });
                        super::load_first_conversation(&app, &weak).await;
                    }
                    Err(e) => update_ui(&weak, move |window| {
                        window.set_showAuthModal(true);
                        window.set_authView("login".into());
                        window.set_toasts(toast_model(
                            format!("Login error: {}", e),
                            "error",
                            4000,
                        ));
                    }),
                }
            });
        });
    }

    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_register(move |email, username, password, confirm_password| {
            let app = app.clone();
            let weak = weak.clone();
            tokio::spawn(async move {
                match app
                    .register(
                        email.to_string(),
                        username.to_string(),
                        password.to_string(),
                        confirm_password.to_string(),
                    )
                    .await
                {
                    Ok(auth) => {
                        {
                            let mut state = app.state.lock().await;
                            state.token = Some(auth.token.clone());
                            state.user_email = Some(auth.email.clone());
                            state.username = Some(auth.username.clone());
                            state.is_authenticated = true;
                            state.is_premium = auth.is_premium;
                            // IMPORTANT: Do NOT clear guest_conversations until migration confirmed.
                            // The backend handles migration atomically.
                            state.guest_token = None;
                            state.guest_id = None;
                            state.save();
                        }
                        let welcome = welcome_message(&auth.username);
                        update_ui(&weak, move |window| {
                            window.set_isAuthenticated(true);
                            window.set_isPremium(auth.is_premium);
                            window.set_username(auth.username.into());
                            window.set_email(auth.email.into());
                            window.set_token(auth.token.into());
                            window.set_showAuthModal(false);
                            window.set_authView("login".into());
                            window.set_guestMessageCount(0);
                            window.set_guestLimitReached(false);
                            window.set_toasts(toast_model(welcome, "success", 4000));
                        });
                        // Load conversations (includes migrated guest conversations)
                        super::load_first_conversation(&app, &weak).await;
                    }
                    Err(e) => update_ui(&weak, move |window| {
                        window.set_showAuthModal(true);
                        window.set_authView("register".into());
                        window.set_toasts(toast_model(
                            format!("Registration error: {}", e),
                            "error",
                            4000,
                        ));
                    }),
                }
            });
        });
    }
}
