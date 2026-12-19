use crate::app::App;
use crate::support::api_error;

use super::{auth_response_from, AuthResponse};

impl App {
    pub(crate) async fn sign_out(&self) {
        let mut state = self.state.lock().await;
        state.token = None;
        state.user_email = None;
        state.username = None;
        state.is_authenticated = false;
        state.is_premium = false;
        // Keep guest conversations and guest token
        state.save();
    }

    pub(crate) async fn update_profile(
        &self,
        current_password: String,
        new_email: String,
        new_username: String,
    ) -> Result<AuthResponse, String> {
        let email = new_email.trim().to_string();
        let username = new_username.trim().to_string();
        if email.is_empty() && username.is_empty() {
            return Err("At least one field must be changed".to_string());
        }
        let token = self.state.lock().await.token.clone();
        let Some(token) = token else {
            return Err("Not authenticated".to_string());
        };
        let mut payload = serde_json::json!({ "current_password": current_password });
        if !email.is_empty() {
            payload["email"] = serde_json::Value::String(email);
        }
        if !username.is_empty() {
            payload["username"] = serde_json::Value::String(username);
        }
        let resp = self
            .client
            .patch(format!("{}/api/user/profile", self.api_url))
            .bearer_auth(token)
            .json(&payload)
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

    pub(crate) async fn change_password(
        &self,
        current_password: String,
        new_password: String,
        confirm_password: String,
    ) -> Result<AuthResponse, String> {
        if new_password.len() < 8 {
            return Err("Password must be at least 8 characters".to_string());
        }
        if new_password != confirm_password {
            return Err("Passwords do not match".to_string());
        }
        let token = self.state.lock().await.token.clone();
        let Some(token) = token else {
            return Err("Not authenticated".to_string());
        };
        let resp = self
            .client
            .post(format!("{}/api/user/password", self.api_url))
            .bearer_auth(token)
            .json(&serde_json::json!({
                "current_password": current_password,
                "new_password": new_password,
                "confirm_password": confirm_password,
            }))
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

    pub(crate) async fn delete_account(
        &self,
        password: String,
        confirmation: String,
    ) -> Result<(), String> {
        if confirmation != "DELETE" {
            return Err("Must type exactly 'DELETE'".to_string());
        }
        let token = self.state.lock().await.token.clone();
        let Some(token) = token else {
            return Err("Not authenticated".to_string());
        };
        let resp = self
            .client
            .delete(format!("{}/api/user/account", self.api_url))
            .bearer_auth(token)
            .json(
                &serde_json::json!({ "current_password": password, "confirmation": confirmation }),
            )
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| e.to_string())?;
        if status != 200 && status != 204 {
            return Err(api_error(status, &text));
        }
        // Clear all auth state
        let mut state = self.state.lock().await;
        state.token = None;
        state.user_email = None;
        state.username = None;
        state.is_authenticated = false;
        state.is_premium = false;
        state.guest_token = None;
        state.guest_id = None;
        state.guest_conversations.clear();
        state.active_conversation_id = None;
        state.save();
        Ok(())
    }
}
