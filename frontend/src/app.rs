use crate::state::{AppSnapshot, AppState, StoredMessage};
use tokio::sync::Mutex;

pub(crate) struct App {
    pub(crate) client: reqwest::Client,
    pub(crate) api_url: String,
    pub(crate) state: Mutex<AppState>,
    pub(crate) send_lock: Mutex<()>,
}

impl App {
    pub(crate) fn new() -> Self {
        Self {
            client: reqwest::Client::new(),
            api_url: std::env::var("CORTEXA_API_URL")
                .unwrap_or_else(|_| "http://localhost:8080".to_string()),
            state: Mutex::new(AppState::load()),
            send_lock: Mutex::new(()),
        }
    }

    pub(crate) async fn snapshot(&self) -> AppSnapshot {
        let state = self.state.lock().await;
        let active_conv = state
            .guest_conversations
            .iter()
            .find(|c| Some(&c.id) == state.active_conversation_id.as_ref());
        let msgs = active_conv
            .map(|c| c.messages.iter().map(StoredMessage::to_slint).collect())
            .unwrap_or_default();

        AppSnapshot {
            token: state.token.clone().unwrap_or_default(),
            user_email: state.user_email.clone().unwrap_or_default(),
            username: state.username.clone().unwrap_or_default(),
            is_authenticated: state.is_authenticated,
            is_premium: state.is_premium,
            is_dark_mode: state.is_dark_mode,
            sidebar_collapsed: state.sidebar_collapsed,
            guest_id: state.guest_id.clone().unwrap_or_default(),
            guest_ready: state.guest_token.is_some(),
            guest_message_count: active_conv.map(|c| c.messages.len() as i32).unwrap_or(0),
            guest_limit_reached: active_conv.map(|c| c.messages.len() >= 20).unwrap_or(false),
            messages: msgs,
            conversations: state
                .guest_conversations
                .iter()
                .map(|c| c.to_summary())
                .collect(),
            active_conversation_id: state.active_conversation_id.clone().unwrap_or_default(),
            input_text: state.draft_text.clone().unwrap_or_default(),
            attachment_name: state.pending_image_name.clone().unwrap_or_default(),
            attachment_type: state.pending_image_type.clone().unwrap_or_default(),
            has_attachment: state.pending_image_bytes.is_some(),
            is_loading: false,
        }
    }

    pub(crate) async fn toggle_theme(&self) -> bool {
        let mut state = self.state.lock().await;
        state.is_dark_mode = !state.is_dark_mode;
        state.save();
        state.is_dark_mode
    }

    pub(crate) async fn toggle_sidebar(&self) -> bool {
        let mut state = self.state.lock().await;
        state.sidebar_collapsed = !state.sidebar_collapsed;
        state.save();
        state.sidebar_collapsed
    }
}
