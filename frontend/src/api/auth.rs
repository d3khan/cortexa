use crate::app::App;
use crate::support::api_error;

use super::{auth_response_from, AuthResponse};

impl App {
    pub(crate) async fn ensure_guest_session(&self) -> Result<String, String> {
        let token = {
            let state = self.state.lock().await;
            state.guest_token.clone()
        };
        if let Some(token) = token {
            return Ok(token);
        }
        let device_id = self.state.lock().await.device_id.clone();
        let resp = self
            .client
            .post(format!("{}/api/guest/session", self.api_url))
            .json(&serde_json::json!({ "device_id": device_id }))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| e.to_string())?;
        if status != 200 {
            return Err(api_error(status, &text));
        }
        let body: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let token = body["token"].as_str().unwrap_or_default().to_string();
        let guest_id = body["guest_id"].as_str().unwrap_or_default().to_string();
        if token.is_empty() {
            return Err("Backend returned an empty guest token".to_string());
        }
        let mut state = self.state.lock().await;
        state.guest_token = Some(token.clone());
        state.guest_id = (!guest_id.is_empty()).then_some(guest_id);
        state.save();
        Ok(token)
    }

    pub(crate) async fn login(
        &self,
        email_or_username: String,
        password: String,
    ) -> Result<AuthResponse, String> {
        let resp = self
            .client
            .post(format!("{}/api/auth/login", self.api_url))
            .json(&serde_json::json!({ "email": email_or_username, "password": password }))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| e.to_string())?;
        if status != 200 {
            return Err(api_error(status, &text));
        }
        let body: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(auth_response_from(&body))
    }

    pub(crate) async fn register(
        &self,
        email: String,
        username: String,
        password: String,
        confirm_password: String,
    ) -> Result<AuthResponse, String> {
        if password != confirm_password {
            return Err("Passwords do not match".to_string());
        }
        if password.len() < 8 {
            return Err("Password must be at least 8 characters".to_string());
        }

        let (guest_id, guest_conversations) = {
            let state = self.state.lock().await;
            (state.guest_id.clone(), state.guest_conversations.clone())
        };

        let conversations_json =
            serde_json::to_value(&guest_conversations).map_err(|e| e.to_string())?;

        let mut request = serde_json::json!({
            "email": email,
            "username": username,
            "password": password,
            "confirm_password": confirm_password,
        });
        if let Some(guest_id) = guest_id {
            request["guest_id"] = serde_json::Value::String(guest_id);
        }
        if !guest_conversations.is_empty() {
            request["conversations"] = conversations_json;
        }

        let resp = self
            .client
            .post(format!("{}/api/auth/register", self.api_url))
            .json(&request)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| e.to_string())?;
        if status != 200 {
            return Err(api_error(status, &text));
        }
        let body: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(auth_response_from(&body))
    }
}
