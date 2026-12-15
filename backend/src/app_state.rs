use crate::db::DbPool;
use crate::storage::s3::S3Storage;
use crate::ai::router::AIRouter;
use crate::ai::embeddings::NeonAIGatewayEmbeddingProvider;
use std::sync::Arc;

pub struct AppState {
    pub pool: DbPool,
    pub s3: Arc<S3Storage>,
    pub ai_router: Arc<AIRouter>,
    pub jwt_secret: String,
    pub embedding_provider: Arc<NeonAIGatewayEmbeddingProvider>,
}
