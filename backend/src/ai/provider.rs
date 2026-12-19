use async_trait::async_trait;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum AIError {
    #[error("Groq API error: {0}")]
    GroqError(String),
    #[error("Request error: {0}")]
    RequestError(String),
    #[error("Serialization error: {0}")]
    SerializationError(String),
    #[error("Rate limited")]
    RateLimited,
}

#[derive(Clone)]
pub struct AIImage {
    pub bytes: Vec<u8>,
    pub media_type: String,
}

#[async_trait]
pub trait AIProvider: Send + Sync {
    async fn chat(&self, text: &str, images: &[AIImage]) -> Result<String, AIError>;
}
