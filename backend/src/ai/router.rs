use crate::ai::provider::{AIError, AIImage, AIProvider};
use async_trait::async_trait;

pub struct AIRouter {
    primary: Box<dyn AIProvider>,
    fallback: Option<Box<dyn AIProvider>>,
}

impl AIRouter {
    pub fn new(primary: Box<dyn AIProvider>) -> Self {
        Self {
            primary,
            fallback: None,
        }
    }

    /// Reserved for a genuinely different future provider; only one provider is configured today.
    #[allow(dead_code)]
    pub fn with_fallback(primary: Box<dyn AIProvider>, fallback: Box<dyn AIProvider>) -> Self {
        Self {
            primary,
            fallback: Some(fallback),
        }
    }
}

#[async_trait]
impl AIProvider for AIRouter {
    async fn chat(&self, text: &str, images: &[AIImage]) -> Result<String, AIError> {
        match self.primary.chat(text, images).await {
            Ok(response) => Ok(response),
            Err(error) => match &self.fallback {
                Some(fallback) => {
                    tracing::warn!(error = ?error, "Primary AI provider failed, trying fallback");
                    fallback.chat(text, images).await
                }
                None => {
                    tracing::warn!(error = ?error, "AI provider failed and no fallback is configured");
                    Err(error)
                }
            },
        }
    }
}
