use crate::app::App;
use crate::state::AppSnapshot;
use crate::support::{conversations_model, messages_model, toast_model, update_ui};
use crate::{MainWindow, Message};
use slint::Weak;
use std::sync::Arc;

/// Push the persisted app state into the freshly created window.
pub(crate) fn apply_initial_state(window: &MainWindow, snapshot: AppSnapshot) {
    window.set_isDarkMode(snapshot.is_dark_mode);
    window.set_sidebarCollapsed(snapshot.sidebar_collapsed);
    window.set_isAuthenticated(snapshot.is_authenticated);
    window.set_isPremium(snapshot.is_premium);
    window.set_username(snapshot.username.into());
    window.set_email(snapshot.user_email.into());
    window.set_token(snapshot.token.into());
    window.set_guestId(snapshot.guest_id.into());
    window.set_guestReady(snapshot.guest_ready);
    window.set_guestMessageCount(snapshot.guest_message_count);
    window.set_guestLimitReached(snapshot.guest_limit_reached);
    window.set_messages(messages_model(snapshot.messages));
    window.set_conversations(conversations_model(snapshot.conversations));
    window.set_activeConversationId(snapshot.active_conversation_id.into());
    window.set_inputText(snapshot.input_text.into());
    window.set_attachmentName(snapshot.attachment_name.into());
    window.set_attachmentType(snapshot.attachment_type.into());
    window.set_hasAttachment(snapshot.has_attachment);
    window.set_isLoading(snapshot.is_loading);
}

/// Create (or reuse) the guest session in the background.
pub(crate) fn spawn_guest_session(app: Arc<App>, weak: Weak<MainWindow>) {
    tokio::spawn(async move {
        match app.ensure_guest_session().await {
            Ok(_) => {
                let snapshot = app.snapshot().await;
                update_ui(&weak, move |window| {
                    window.set_guestReady(true);
                    window.set_guestId(snapshot.guest_id.into());
                    window.set_guestMessageCount(snapshot.guest_message_count);
                    window.set_guestLimitReached(snapshot.guest_limit_reached);
                });
            }
            Err(e) => update_ui(&weak, move |window| {
                window.set_toasts(toast_model(
                    format!("Guest session error: {}", e),
                    "error",
                    4000,
                ));
            }),
        }
    });
}

/// Load server conversations for authenticated sessions, selecting the first one when none is active.
pub(crate) fn spawn_initial_conversation_load(app: Arc<App>, weak: Weak<MainWindow>) {
    tokio::spawn(async move {
        let is_authenticated = app.state.lock().await.is_authenticated;
        if !is_authenticated {
            return;
        }
        if let Ok(conversations) = app.load_conversations().await {
            let has_active = app.state.lock().await.active_conversation_id.is_some();
            let mut first_id: Option<String> = None;
            let mut messages: Option<Vec<Message>> = None;
            if !has_active && !conversations.is_empty() {
                let id = conversations[0].id.to_string();
                let _ = app.select_conversation(id.clone()).await;
                if let Ok(msgs) = app.load_conversation(id.clone()).await {
                    messages = Some(msgs);
                    first_id = Some(id);
                }
            }
            update_ui(&weak, move |window| {
                window.set_conversations(conversations_model(conversations));
                if let (Some(id), Some(msgs)) = (first_id, messages) {
                    window.set_activeConversationId(id.into());
                    window.set_messages(messages_model(msgs));
                }
            });
        }
    });
}
