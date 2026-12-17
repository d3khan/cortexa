use crate::ai::provider::{AIError, AIProvider};
use async_trait::async_trait;

pub struct AIRouter {
    primary: Box<dyn AIProvider>,
    fallback: Box<dyn AIProvider>,
}

impl AIRouter {
    pub fn new(primary: Box<dyn AIProvider>, fallback: Box<dyn AIProvider>) -> Self {
        Self { primary, fallback }
    }
}

#[async_trait]
impl AIProvider for AIRouter {
    async fn chat(&self, text: &str, images: &[Vec<u8>]) -> Result<String, AIError> {
        match self.primary.chat(text, images).await {
            Ok(response) => Ok(response),
            Err(error) => {
                tracing::warn!(error = ?error, "Primary AI provider failed, trying fallback");
                self.fallback.chat(text, images).await
            }
        }
    }
}
