mod account;
mod auth;
mod chat;
mod conversations;

/// Token + profile payload returned by the auth, profile, and password endpoints.
/// Rust-only type: it never crosses into the UI (handlers copy fields into window properties).
#[derive(Clone, Debug)]
pub(crate) struct AuthResponse {
    pub(crate) token: String,
    pub(crate) username: String,
    pub(crate) is_premium: bool,
    pub(crate) email: String,
}

/// Payload returned by the chat endpoint. The assistant reply itself is read
/// back through the conversation-messages refresh, so it is not duplicated here.
#[derive(Clone, Debug)]
pub(crate) struct ChatResponse {
    pub(crate) conversation_id: String,
    pub(crate) daily_uploads: i32,
    pub(crate) total_uploads: i32,
}

pub(crate) fn auth_response_from(body: &serde_json::Value) -> AuthResponse {
    AuthResponse {
        token: body["token"].as_str().unwrap_or_default().to_string(),
        username: body["username"].as_str().unwrap_or_default().to_string(),
        is_premium: body["is_premium"].as_bool().unwrap_or(false),
        email: body["email"].as_str().unwrap_or_default().to_string(),
    }
}
