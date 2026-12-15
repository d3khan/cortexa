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

    fn is_retryable(error: &AIError) -> bool {
        matches!(
            error,
            AIError::Timeout | AIError::RateLimited | AIError::ProviderUnavailable
        )
    }
}

#[async_trait]
impl AIProvider for AIRouter {
    async fn chat(&self, text: &str, images: &[Vec<u8>]) -> Result<String, AIError> {
        match self.primary.chat(text, images).await {
            Ok(response) => Ok(response),
            Err(e) if Self::is_retryable(&e) => {
                tracing::warn!(error = ?e, "Primary AI provider failed, trying fallback");
                self.fallback.chat(text, images).await
            }
            Err(e) => Err(e),
        }
    }
}
