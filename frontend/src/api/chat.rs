use crate::app::App;
use crate::support::api_error;
use std::path::PathBuf;

use super::ChatResponse;

impl App {
    pub(crate) async fn send_message(&self, text: String) -> Result<ChatResponse, String> {
        // Prevent duplicate sends
        let _guard = self.send_lock.lock().await;

        let (token, conversation_id, pending_image) = {
            let mut state = self.state.lock().await;
            let token = state.token.clone().or_else(|| state.guest_token.clone());
            let conv_id = state.active_conversation_id.clone();
            let img_bytes = state.pending_image_bytes.take();
            let img_name = state.pending_image_name.take();
            let img_type = state.pending_image_type.take();
            // Save draft for potential restoration
            state.draft_text = Some(text.clone());
            state.save();
            (token, conv_id, (img_bytes, img_name, img_type))
        };

        let Some(token) = token else {
            return Err("Please sign in or wait for your guest session to be ready.".to_string());
        };

        let can_send = !text.trim().is_empty() || pending_image.0.is_some();
        if !can_send {
            return Err("Nothing to send".to_string());
        }

        let mut form = reqwest::multipart::Form::new().text("text", text.clone());
        if let Some(conversation_id) = conversation_id {
            form = form.text("conversation_id", conversation_id);
        }
        if let (Some(bytes), Some(name), Some(mime)) = &pending_image {
            let part = reqwest::multipart::Part::bytes(bytes.clone())
                .file_name(name.clone())
                .mime_str(mime)
                .map_err(|e| format!("Invalid MIME type: {}", e))?;
            form = form.part("image", part);
        }

        let resp = self
            .client
            .post(format!("{}/api/chat", self.api_url))
            .bearer_auth(token)
            .multipart(form)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        let status = resp.status();
        let body_text = resp.text().await.map_err(|e| e.to_string())?;

        if status != 200 {
            // Restore draft on failure
            let mut state = self.state.lock().await;
            state.draft_text = Some(text);
            state.pending_image_bytes = pending_image.0;
            state.pending_image_name = pending_image.1;
            state.pending_image_type = pending_image.2;
            state.save();
            return Err(api_error(status, &body_text));
        }

        let body: serde_json::Value =
            serde_json::from_str(&body_text).map_err(|e| e.to_string())?;
        let response = ChatResponse {
            conversation_id: body["conversation_id"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            daily_uploads: body["daily_uploads"].as_i64().unwrap_or(0) as i32,
            total_uploads: body["total_uploads"].as_i64().unwrap_or(0) as i32,
        };

        // Update local state on success; the conversation list is refreshed from the server
        let mut state = self.state.lock().await;
        state.draft_text = None;
        state.save();

        Ok(response)
    }

    pub(crate) async fn upload_image(&self, path: PathBuf) -> Result<(String, String), String> {
        let is_auth = self.state.lock().await.token.is_some();
        if !is_auth {
            return Err("Sign in to upload images".to_string());
        }
        let bytes = tokio::fs::read(&path).await.map_err(|e| e.to_string())?;
        if bytes.len() > 5 * 1024 * 1024 {
            return Err("Image must be 5MB or smaller".to_string());
        }
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let mime = mime_guess::from_path(&path)
            .first_or_octet_stream()
            .to_string();
        if !matches!(mime.as_str(), "image/jpeg" | "image/png" | "image/webp") {
            return Err("Only JPEG, PNG, and WebP images are allowed".to_string());
        }
        let mut state = self.state.lock().await;
        state.pending_image_bytes = Some(bytes);
        state.pending_image_name = Some(name.clone());
        state.pending_image_type = Some(mime.clone());
        state.save();
        Ok((name, mime))
    }

    pub(crate) async fn remove_attachment(&self) {
        let mut state = self.state.lock().await;
        state.pending_image_bytes = None;
        state.pending_image_name = None;
        state.pending_image_type = None;
        state.save();
    }

    pub(crate) async fn initialize_payment(&self) -> Result<String, String> {
        let token = self.state.lock().await.token.clone();
        let Some(token) = token else {
            return Err("Sign in to upgrade to Premium".to_string());
        };
        let resp = self
            .client
            .post(format!("{}/api/initialize-payment", self.api_url))
            .bearer_auth(token)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| e.to_string())?;
        if status != 200 {
            return Err(api_error(status, &text));
        }
        let body: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(body["checkout_url"]
            .as_str()
            .unwrap_or_default()
            .to_string())
    }
}
