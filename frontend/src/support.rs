use crate::{ConversationSummary, MainWindow, Message, ToastData};
use slint::{ModelRc, VecModel, Weak};

pub(crate) fn api_error(status: reqwest::StatusCode, body: &str) -> String {
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(body) {
        if let Some(error) = value["error"].as_str() {
            return error.to_string();
        }
    }
    if body.trim().is_empty() {
        format!("Request failed with status {}", status)
    } else {
        format!("{} ({})", body.trim(), status)
    }
}

pub(crate) fn welcome_message(username: &str) -> String {
    let variants = [
        format!("Welcome back, {}! How can I help you today?", username),
        format!(
            "Great to see you, {}! What would you like to explore?",
            username
        ),
        format!("Hello {}! Ready when you are.", username),
    ];
    let index = username.bytes().map(|b| b as usize).sum::<usize>() % variants.len();
    variants[index].clone()
}

pub(crate) fn update_ui(weak: &Weak<MainWindow>, f: impl FnOnce(MainWindow) + Send + 'static) {
    let weak = weak.clone();
    if let Err(e) = weak.upgrade_in_event_loop(f) {
        tracing::warn!("failed to update Slint UI: {}", e);
    }
}

pub(crate) fn conversations_model(
    conversations: Vec<ConversationSummary>,
) -> ModelRc<ConversationSummary> {
    ModelRc::new(VecModel::from(conversations))
}

pub(crate) fn messages_model(messages: Vec<Message>) -> ModelRc<Message> {
    ModelRc::new(VecModel::from(messages))
}

pub(crate) fn toasts_model(toasts: Vec<ToastData>) -> ModelRc<ToastData> {
    ModelRc::new(VecModel::from(toasts))
}

pub(crate) fn toast_model(message: String, toast_type: &str, duration: i32) -> ModelRc<ToastData> {
    toasts_model(vec![ToastData {
        id: 0,
        message: message.into(),
        r#type: toast_type.into(),
        duration,
    }])
}
