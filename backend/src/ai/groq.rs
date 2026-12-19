use crate::ai::provider::{AIError, AIImage, AIProvider};
use base64::Engine;
use reqwest::Client;
use serde::{Deserialize, Serialize};

const TEXT_MODEL: &str = "openai/gpt-oss-20b";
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
    Text {
        r#type: String,
        text: String,
    },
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
}

#[async_trait::async_trait]
impl AIProvider for GroqProvider {
    async fn chat(&self, text: &str, images: &[AIImage]) -> Result<String, AIError> {
        let model = if images.is_empty() {
            TEXT_MODEL
        } else {
            VISION_MODEL
        };
        let mut content = vec![GroqContent::Text {
            r#type: "text".to_string(),
            text: text.to_string(),
        }];

        for image in images {
            let encoded = base64::engine::general_purpose::STANDARD.encode(&image.bytes);
            content.push(GroqContent::ImageUrl {
                r#type: "image_url".to_string(),
                image_url: GroqImageUrl {
                    url: format!("data:{};base64,{}", image.media_type, encoded),
                },
            });
        }

        let request = GroqRequest {
            model: model.to_string(),
            messages: vec![GroqMessage {
                role: "user".to_string(),
                content,
            }],
            temperature: 0.7,
        };

        let response = self
            .client
            .post(&self.base_url)
            .header("Authorization", format!("Bearer {}", self.api_key))
            .json(&request)
            .send()
            .await
            .map_err(|e| AIError::RequestError(e.to_string()))?;

        let status = response.status();
        if status.as_u16() == 429 {
            return Err(AIError::RateLimited);
        }
        if !status.is_success() {
            let body = response.text().await.unwrap_or_else(|_| status.to_string());
            return Err(AIError::GroqError(body));
        }

        let parsed: GroqResponse = response
            .json()
            .await
            .map_err(|e| AIError::SerializationError(e.to_string()))?;
        parsed
            .choices
            .into_iter()
            .next()
            .map(|c| c.message.content)
            .ok_or_else(|| AIError::GroqError("No response from Groq".to_string()))
    }
}
