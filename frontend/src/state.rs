use crate::{ConversationSummary, Message};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use uuid::Uuid;

pub(crate) const STATE_DIR: &str = ".cortexa";
pub(crate) const STATE_FILE: &str = "state.json";
pub(crate) const STATE_VERSION: u32 = 2;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct StoredMessage {
    pub(crate) role: String,
    pub(crate) content: String,
    pub(crate) created_at: Option<String>,
    pub(crate) attachment_name: Option<String>,
    pub(crate) attachment_type: Option<String>,
}

impl StoredMessage {
    pub(crate) fn to_slint(&self) -> Message {
        Message {
            role: self.role.clone().into(),
            text: self.content.clone().into(),
            created_at: self.created_at.clone().unwrap_or_default().into(),
            attachment_name: self.attachment_name.clone().unwrap_or_default().into(),
            attachment_type: self.attachment_type.clone().unwrap_or_default().into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct StoredConversation {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) is_pinned: bool,
    pub(crate) created_at: String,
    pub(crate) updated_at: String,
    pub(crate) messages: Vec<StoredMessage>,
}

impl StoredConversation {
    pub(crate) fn to_summary(&self) -> ConversationSummary {
        ConversationSummary {
            id: self.id.clone().into(),
            title: self.title.clone().into(),
            is_pinned: self.is_pinned,
            created_at: self.created_at.clone().into(),
            updated_at: self.updated_at.clone().into(),
            message_count: self.messages.len() as i32,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct AppState {
    pub(crate) version: u32,
    pub(crate) device_id: String,
    pub(crate) token: Option<String>,
    pub(crate) user_email: Option<String>,
    pub(crate) username: Option<String>,
    pub(crate) is_authenticated: bool,
    pub(crate) is_premium: bool,
    pub(crate) guest_token: Option<String>,
    pub(crate) guest_id: Option<String>,
    pub(crate) guest_conversations: Vec<StoredConversation>,
    pub(crate) active_conversation_id: Option<String>,
    pub(crate) is_dark_mode: bool,
    pub(crate) sidebar_collapsed: bool,
    #[serde(skip)]
    pub(crate) pending_image_bytes: Option<Vec<u8>>,
    #[serde(skip)]
    pub(crate) pending_image_name: Option<String>,
    #[serde(skip)]
    pub(crate) pending_image_type: Option<String>,
    #[serde(skip)]
    pub(crate) draft_text: Option<String>,
}

impl AppState {
    pub(crate) fn state_dir() -> PathBuf {
        dirs::home_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join(STATE_DIR)
    }

    pub(crate) fn state_path() -> PathBuf {
        Self::state_dir().join(STATE_FILE)
    }

    pub(crate) fn load() -> Self {
        if let Ok(data) = std::fs::read_to_string(Self::state_path()) {
            if let Ok(mut state) = serde_json::from_str::<AppState>(&data) {
                if state.version < STATE_VERSION {
                    Self::migrate_legacy_messages(&mut state, &data);
                    state.version = STATE_VERSION;
                    if state.username.is_none() {
                        state.username = state.user_email.clone();
                    }
                    state.save();
                }
                return state;
            }
        }
        Self::default()
    }

    /// Convert a legacy version 1 `messages` array into a single stored conversation.
    fn migrate_legacy_messages(state: &mut AppState, data: &str) {
        if !state.guest_conversations.is_empty() {
            return;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(data) else {
            return;
        };
        let Some(messages) = value.get("messages").cloned() else {
            return;
        };
        let Ok(stored) = serde_json::from_value::<Vec<StoredMessage>>(messages) else {
            return;
        };
        if stored.is_empty() {
            return;
        }
        state.guest_conversations = vec![StoredConversation {
            id: Uuid::new_v4().to_string(),
            title: "Previous Chat".to_string(),
            is_pinned: false,
            created_at: chrono::Utc::now().to_rfc3339(),
            updated_at: chrono::Utc::now().to_rfc3339(),
            messages: stored,
        }];
    }

    pub(crate) fn save(&self) {
        if let Err(e) = std::fs::create_dir_all(Self::state_dir()) {
            tracing::warn!("failed to create state dir: {}", e);
            return;
        }
        match serde_json::to_string_pretty(self) {
            Ok(json) => {
                if let Err(e) = std::fs::write(Self::state_path(), json) {
                    tracing::warn!("failed to save state: {}", e);
                }
            }
            Err(e) => tracing::warn!("failed to serialize state: {}", e),
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            version: STATE_VERSION,
            device_id: Uuid::new_v4().to_string(),
            token: None,
            user_email: None,
            username: None,
            is_authenticated: false,
            is_premium: false,
            guest_token: None,
            guest_id: None,
            guest_conversations: vec![],
            active_conversation_id: None,
            is_dark_mode: true,
            sidebar_collapsed: false,
            pending_image_bytes: None,
            pending_image_name: None,
            pending_image_type: None,
            draft_text: None,
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct AppSnapshot {
    pub(crate) token: String,
    pub(crate) user_email: String,
    pub(crate) username: String,
    pub(crate) is_authenticated: bool,
    pub(crate) is_premium: bool,
    pub(crate) is_dark_mode: bool,
    pub(crate) sidebar_collapsed: bool,
    pub(crate) guest_id: String,
    pub(crate) guest_ready: bool,
    pub(crate) guest_message_count: i32,
    pub(crate) guest_limit_reached: bool,
    pub(crate) messages: Vec<Message>,
    pub(crate) conversations: Vec<ConversationSummary>,
    pub(crate) active_conversation_id: String,
    pub(crate) input_text: String,
    pub(crate) attachment_name: String,
    pub(crate) attachment_type: String,
    pub(crate) has_attachment: bool,
    pub(crate) is_loading: bool,
}
