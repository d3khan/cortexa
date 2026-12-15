use crate::ai::provider::{AIError, AIProvider};
use base64::Engine;
use reqwest::Client;
use serde::{Deserialize, Serialize};

const TEXT_MODEL: &str = "llama-3.3-70b-versatile";
const VISION_MODEL: &str = "qwen/qwen3.8-27b";

#[derive(Clone)]
pub struct GroqProvider {
    client: Client,
    api_key: String,
    base_url: String,
}

#[derive(Serialize)]
struct GroqMessage {
    role: String,
    content: Vec<GroqContent>,
}

#[derive(Serialize)]
#[serde(untagged)]
enum GroqContent {
    Text { r#type: String, text: String },
    ImageUrl {
        r#type: String,
        image_url: GroqImageUrl,
    },
}

#[derive(Serialize)]
struct GroqImageUrl {
    url: String,
}

#[derive(Serialize)]
struct GroqRequest {
    model: String,
    messages: Vec<GroqMessage>,
    temperature: f32,
    max_tokens: Option<i32>,
}

#[derive(Deserialize)]
struct GroqResponse {
    choices: Vec<GroqChoice>,
}

#[derive(Deserialize)]
struct GroqChoice {
    message: GroqMessageResponse,
}

#[derive(Deserialize)]
struct GroqMessageResponse {
    content: String,
}

impl GroqProvider {
    pub fn new(api_key: String) -> Self {
        Self {
            client: Client::new(),
            api_key,
            base_url: "https://api.groq.com/openai/v1/chat/completions".to_string(),
        }
    }

    fn format_image_as_data_url(image_bytes: &[u8]) -> String {
        let encoded = base64::engine::general_purpose::STANDARD.encode(image_bytes);
        format!("data:image/jpeg;base64,{}", encoded)
    }
}

#[async_trait::async_trait]
impl AIProvider for GroqProvider {
    async fn chat(&self, text: &str, images: &[Vec<u8>]) -> Result<String, AIError> {
        let model = if images.is_empty() {
            TEXT_MODEL.to_string()
        } else {
            VISION_MODEL.to_string()
        };

        let mut content = Vec::new();

        content.push(GroqContent::Text {
            r#type: "text".to_string(),
            text: text.to_string(),
        });

        for image_bytes in images {
            let data_url = Self::format_image_as_data_url(image_bytes);
            content.push(GroqContent::ImageUrl {
                r#type: "image_url".to_string(),
                image_url: GroqImageUrl { url: data_url },
            });
        }

        let message = GroqMessage {
            role: "user".to_string(),
            content,
        };

        let request = GroqRequest {
            model,
            messages: vec![message],
            temperature: 0.7,
            max_tokens: None,
        };

        let response = self
            .client
            .post(&self.base_url)
            .header("Authorization", format!("Bearer {}", self.api_key))
            .header("Content-Type", "application/json")
            .json(&request)
            .send()
            .await
            .map_err(|e| AIError::RequestError(e.to_string()))?;

        let status = response.status();

        if status.is_client_error() {
            if status.as_u16() == 429 {
                return Err(AIError::RateLimited);
            }
            let error_text = response.text().await.unwrap_or_default();
            return Err(AIError::GroqError(error_text));
        }

        if status.is_server_error() {
            return Err(AIError::GroqError(format!("Server error: {}", status)));
        }

        let groq_response: GroqResponse = response
            .json()
            .await
            .map_err(|e| AIError::SerializationError(e.to_string()))?;

        groq_response
            .choices
            .into_iter()
            .next()
            .map(|c| c.message.content)
            .ok_or_else(|| AIError::GroqError("No response from Groq".to_string()))
    }
}
