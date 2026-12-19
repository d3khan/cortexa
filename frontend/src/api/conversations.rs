use crate::app::App;
use crate::state::{StoredConversation, StoredMessage};
use crate::support::api_error;
use crate::{ConversationSummary, Message};
use uuid::Uuid;

impl App {
    pub(crate) async fn load_conversations(&self) -> Result<Vec<ConversationSummary>, String> {
        let token = self.state.lock().await.token.clone();
        let Some(token) = token else {
            return Err("Not authenticated".to_string());
        };
        let resp = self
            .client
            .get(format!("{}/api/conversations", self.api_url))
            .bearer_auth(token)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| e.to_string())?;
        if status != 200 {
            return Err(api_error(status, &text));
        }
        let body: Vec<serde_json::Value> =
            serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(body
            .into_iter()
            .map(|v| ConversationSummary {
                id: v["id"].as_str().unwrap_or_default().into(),
                title: v["title"].as_str().unwrap_or_default().into(),
                is_pinned: v["is_pinned"].as_bool().unwrap_or(false),
                created_at: v["created_at"].as_str().unwrap_or_default().into(),
                updated_at: v["updated_at"].as_str().unwrap_or_default().into(),
                message_count: v["message_count"].as_i64().unwrap_or(0) as i32,
            })
            .collect())
    }

    pub(crate) async fn load_conversation(
        &self,
        conversation_id: String,
    ) -> Result<Vec<Message>, String> {
        let token = self.state.lock().await.token.clone();
        let Some(token) = token else {
            return Err("Not authenticated".to_string());
        };
        let resp = self
            .client
            .get(format!(
                "{}/api/conversations/{}/messages",
                self.api_url, conversation_id
            ))
            .bearer_auth(token)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| e.to_string())?;
        if status != 200 {
            return Err(api_error(status, &text));
        }
        let body: Vec<serde_json::Value> =
            serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(body
            .into_iter()
            .map(|v| Message {
                role: v["role"].as_str().unwrap_or_default().into(),
                text: v["content"].as_str().unwrap_or_default().into(),
                created_at: v["created_at"].as_str().unwrap_or_default().into(),
                attachment_name: v["attachment_name"].as_str().unwrap_or_default().into(),
                attachment_type: v["attachment_type"].as_str().unwrap_or_default().into(),
            })
            .collect())
    }

    pub(crate) async fn new_conversation(&self) -> Result<String, String> {
        let token = self.state.lock().await.token.clone();
        let Some(token) = token else {
            // For guest, create a local conversation
            let mut state = self.state.lock().await;
            let conv = StoredConversation {
                id: Uuid::new_v4().to_string(),
                title: "New chat".to_string(),
                is_pinned: false,
                created_at: chrono::Utc::now().to_rfc3339(),
                updated_at: chrono::Utc::now().to_rfc3339(),
                messages: vec![],
            };
            state.guest_conversations.insert(0, conv.clone());
            state.active_conversation_id = Some(conv.id.clone());
            state.save();
            return Ok(conv.id);
        };
        let resp = self
            .client
            .post(format!("{}/api/conversations", self.api_url))
            .bearer_auth(token)
            .json(&serde_json::json!({}))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| e.to_string())?;
        if status != 200 {
            return Err(api_error(status, &text));
        }
        let body: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(body["id"].as_str().unwrap_or_default().to_string())
    }

    pub(crate) async fn select_conversation(&self, conversation_id: String) -> Result<(), String> {
        let mut state = self.state.lock().await;
        state.active_conversation_id = Some(conversation_id.clone());
        state.draft_text = None;
        state.save();

        if state.is_authenticated {
            drop(state);
            let messages = self.load_conversation(conversation_id.clone()).await?;
            let mut state = self.state.lock().await;
            // Update the conversation's messages in local cache
            if let Some(conv) = state
                .guest_conversations
                .iter_mut()
                .find(|c| c.id == conversation_id)
            {
                conv.messages = messages
                    .iter()
                    .map(|m| StoredMessage {
                        role: m.role.to_string(),
                        content: m.text.to_string(),
                        created_at: if m.created_at.is_empty() {
                            None
                        } else {
                            Some(m.created_at.to_string())
                        },
                        attachment_name: if m.attachment_name.is_empty() {
                            None
                        } else {
                            Some(m.attachment_name.to_string())
                        },
                        attachment_type: if m.attachment_type.is_empty() {
                            None
                        } else {
                            Some(m.attachment_type.to_string())
                        },
                    })
                    .collect();
            }
            state.save();
        }
        Ok(())
    }

    pub(crate) async fn rename_conversation(
        &self,
        conversation_id: String,
        title: String,
    ) -> Result<(), String> {
        let token = self.state.lock().await.token.clone();
        if let Some(token) = token {
            let resp = self
                .client
                .patch(format!(
                    "{}/api/conversations/{}",
                    self.api_url, conversation_id
                ))
                .bearer_auth(token)
                .json(&serde_json::json!({ "title": title }))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let status = resp.status();
            let text = resp.text().await.map_err(|e| e.to_string())?;
            if status != 200 {
                return Err(api_error(status, &text));
            }
        }
        let mut state = self.state.lock().await;
        if let Some(conv) = state
            .guest_conversations
            .iter_mut()
            .find(|c| c.id == conversation_id)
        {
            conv.title = title;
            conv.updated_at = chrono::Utc::now().to_rfc3339();
        }
        state.save();
        Ok(())
    }

    pub(crate) async fn toggle_pin(&self, conversation_id: String) -> Result<(), String> {
        let token = self.state.lock().await.token.clone();
        let current_pinned = self
            .state
            .lock()
            .await
            .guest_conversations
            .iter()
            .find(|c| c.id == conversation_id)
            .map(|c| c.is_pinned)
            .unwrap_or(false);
        let new_pinned = !current_pinned;

        if let Some(token) = token {
            let resp = self
                .client
                .patch(format!(
                    "{}/api/conversations/{}",
                    self.api_url, conversation_id
                ))
                .bearer_auth(token)
                .json(&serde_json::json!({ "is_pinned": new_pinned }))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let status = resp.status();
            let text = resp.text().await.map_err(|e| e.to_string())?;
            if status != 200 {
                return Err(api_error(status, &text));
            }
        }
        let mut state = self.state.lock().await;
        if let Some(conv) = state
            .guest_conversations
            .iter_mut()
            .find(|c| c.id == conversation_id)
        {
            conv.is_pinned = new_pinned;
            conv.updated_at = chrono::Utc::now().to_rfc3339();
        }
        state.save();
        Ok(())
    }

    pub(crate) async fn delete_conversation(&self, conversation_id: String) -> Result<(), String> {
        let token = self.state.lock().await.token.clone();
        if let Some(token) = token {
            let resp = self
                .client
                .delete(format!(
                    "{}/api/conversations/{}",
                    self.api_url, conversation_id
                ))
                .bearer_auth(token)
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let status = resp.status();
            if status != 200 && status != 204 {
                let text = resp.text().await.map_err(|e| e.to_string())?;
                return Err(api_error(status, &text));
            }
        }
        let mut state = self.state.lock().await;
        state
            .guest_conversations
            .retain(|c| c.id != conversation_id);
        if state.active_conversation_id.as_ref() == Some(&conversation_id) {
            state.active_conversation_id = None;
            state.draft_text = None;
        }
        state.save();
        Ok(())
    }

    pub(crate) async fn search_conversations(&self, _query: String) {
        // Local search for now - the UI filters conversations locally based on searchText
    }
}
