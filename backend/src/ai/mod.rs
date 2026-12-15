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
    #[allow(dead_code)]
    #[error("Provider unavailable")]
    ProviderUnavailable,
    #[allow(dead_code)]
    #[error("Timeout")]
    Timeout,
    #[error("Rate limited")]
    RateLimited,
}

#[async_trait]
pub trait AIProvider: Send + Sync {
    async fn chat(&self, text: &str, images: &[Vec<u8>]) -> Result<String, AIError>;
}

pub mod groq;
pub mod router;
pub mod embeddings;
pub mod provider;
