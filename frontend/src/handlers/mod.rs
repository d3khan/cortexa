mod account;
mod auth;
mod chat;
mod conversations;
mod ui;

use crate::app::App;
use crate::support::{conversations_model, messages_model, update_ui};
use crate::{MainWindow, Message};
use slint::Weak;
use std::sync::Arc;

pub(crate) fn register_all(window: &MainWindow, app: &Arc<App>, weak: &Weak<MainWindow>) {
    auth::register(window, app, weak);
    account::register(window, app, weak);
    chat::register(window, app, weak);
    conversations::register(window, app, weak);
    ui::register(window, app, weak);
}

/// Load server conversations after sign-in and select the first one when none is active.
pub(crate) async fn load_first_conversation(app: &App, weak: &Weak<MainWindow>) {
    if let Ok(conversations) = app.load_conversations().await {
        let mut first_id: Option<String> = None;
        let mut first_messages: Option<Vec<Message>> = None;
        if !conversations.is_empty() {
            let id = conversations[0].id.to_string();
            let _ = app.select_conversation(id.clone()).await;
            if let Ok(messages) = app.load_conversation(id.clone()).await {
                first_messages = Some(messages);
                first_id = Some(id);
            }
        }
        update_ui(weak, move |window| {
            window.set_conversations(conversations_model(conversations));
            if let (Some(id), Some(messages)) = (first_id, first_messages) {
                window.set_activeConversationId(id.into());
                window.set_messages(messages_model(messages));
            }
        });
    }
}
