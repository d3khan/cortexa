use crate::ai::embeddings::NeonAIGatewayEmbeddingProvider;
use crate::ai::router::AIRouter;
use crate::db::DbPool;
use crate::storage::s3::S3Storage;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Default)]
pub struct RateLimiter {
    buckets: Mutex<HashMap<String, Vec<Instant>>>,
}

impl RateLimiter {
    pub fn new() -> Self {
        Self {
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// Returns true if the action is allowed under max/window, and records the hit.
    pub fn check(&self, key: &str, max: usize, window: std::time::Duration) -> bool {
        let now = Instant::now();
        let mut buckets = match self.buckets.lock() {
            Ok(b) => b,
            Err(_) => return true,
        };
        let entry = buckets.entry(key.to_string()).or_insert_with(Vec::new);
        entry.retain(|t| now.duration_since(*t) < window);
        if entry.len() >= max {
            return false;
        }
        entry.push(now);
        true
    }
}

pub struct AppState {
    pub pool: DbPool,
    pub s3: Arc<S3Storage>,
    pub ai_router: Arc<AIRouter>,
    pub jwt_secret: String,
    pub embedding_provider: Arc<NeonAIGatewayEmbeddingProvider>,
    pub rate: Arc<RateLimiter>,
}
