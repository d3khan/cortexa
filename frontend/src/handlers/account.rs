use crate::app::App;
use crate::support::{conversations_model, messages_model, toast_model, update_ui};
use crate::MainWindow;
use slint::Weak;
use std::sync::Arc;

pub(crate) fn register(window: &MainWindow, app: &Arc<App>, weak: &Weak<MainWindow>) {
    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_signOut(move || {
            let app = app.clone();
            let weak = weak.clone();
            tokio::spawn(async move {
                app.sign_out().await;
                let snapshot = app.snapshot().await;
                update_ui(&weak, move |window| {
                    window.set_isAuthenticated(false);
                    window.set_isPremium(false);
                    window.set_username("Guest".into());
                    window.set_email("".into());
                    window.set_token("".into());
                    window.set_guestMessageCount(snapshot.guest_message_count);
                    window.set_guestLimitReached(snapshot.guest_limit_reached);
                    window.set_messages(messages_model(snapshot.messages));
                    window.set_conversations(conversations_model(snapshot.conversations));
                    window.set_activeConversationId(snapshot.active_conversation_id.into());
                    window.set_showSettingsModal(false);
                    window.set_toasts(toast_model(
                        "Signed out successfully".to_string(),
                        "success",
                        3000,
                    ));
                });
            });
        });
    }

    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_saveAccount(move |current_password, new_email, new_username| {
            let app = app.clone();
            let weak = weak.clone();
            tokio::spawn(async move {
                match app
                    .update_profile(
                        current_password.to_string(),
                        new_email.to_string(),
                        new_username.to_string(),
                    )
                    .await
                {
                    Ok(auth) => {
                        {
                            let mut state = app.state.lock().await;
                            state.token = Some(auth.token.clone());
                            state.user_email = Some(auth.email.clone());
                            state.username = Some(auth.username.clone());
                            state.is_premium = auth.is_premium;
                            state.save();
                        }
                        update_ui(&weak, move |window| {
                            window.set_username(auth.username.into());
                            window.set_email(auth.email.into());
                            window.set_token(auth.token.into());
                            window.set_isPremium(auth.is_premium);
                            window.set_toasts(toast_model(
                                "Account updated".to_string(),
                                "success",
                                3000,
                            ));
                        });
                    }
                    Err(e) => update_ui(&weak, move |window| {
                        window.set_toasts(toast_model(
                            format!("Update failed: {}", e),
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
        window.on_changePassword(move |current_password, new_password, confirm_password| {
            let app = app.clone();
            let weak = weak.clone();
            tokio::spawn(async move {
                match app
                    .change_password(
                        current_password.to_string(),
                        new_password.to_string(),
                        confirm_password.to_string(),
                    )
                    .await
                {
                    Ok(auth) => {
                        {
                            let mut state = app.state.lock().await;
                            state.token = Some(auth.token.clone());
                            state.save();
                        }
                        update_ui(&weak, move |window| {
                            window.set_token(auth.token.into());
                            window.set_toasts(toast_model(
                                "Password changed".to_string(),
                                "success",
                                3000,
                            ));
                        });
                    }
                    Err(e) => update_ui(&weak, move |window| {
                        window.set_toasts(toast_model(
                            format!("Password change failed: {}", e),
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
        window.on_deleteAccount(move |password, confirmation| {
            let app = app.clone();
            let weak = weak.clone();
            tokio::spawn(async move {
                match app
                    .delete_account(password.to_string(), confirmation.to_string())
                    .await
                {
                    Ok(()) => {
                        update_ui(&weak, move |window| {
                            window.set_isAuthenticated(false);
                            window.set_isPremium(false);
                            window.set_username("Guest".into());
                            window.set_email("".into());
                            window.set_token("".into());
                            window.set_guestMessageCount(0);
                            window.set_guestLimitReached(false);
                            window.set_messages(messages_model(vec![]));
                            window.set_conversations(conversations_model(vec![]));
                            window.set_activeConversationId("".into());
                            window.set_showSettingsModal(false);
                            window.set_toasts(toast_model(
                                "Account deleted permanently".to_string(),
                                "success",
                                4000,
                            ));
                        });
                    }
                    Err(e) => update_ui(&weak, move |window| {
                        window.set_toasts(toast_model(
                            format!("Deletion failed: {}", e),
                            "error",
                            4000,
                        ));
                    }),
                }
            });
        });
    }
}
