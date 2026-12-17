# Cortexa - AI Chatbot Application

A production-ready, cross-platform AI chatbot application with a Rust (Axum) backend and Rust (Slint) frontend. Features AI chat with image support, RAG-based smart memory, daily upload limits, premium tiers, Paystack payment integration, and guest-to-user chat history migration.

## Architecture

```
cortexa/
├── backend/              # Rust Axum backend
│   ├── Cargo.toml
│   ├── .env
│   ├── .env.example
│   ├── migrations/
│   │   └── 001_initial.sql
│   └── src/
│       ├── main.rs           # Entry point, /health endpoint, server setup
│       ├── app_state.rs      # Shared application state
│       ├── auth.rs           # JWT and password utilities
│       ├── ai/
│       │   ├── mod.rs        # AI module exports
│       │   ├── provider.rs   # AIProvider trait + AIError
│       │   ├── groq.rs       # GroqProvider (text + vision models)
│       │   ├── router.rs     # AIRouter with fallback logic
│       │   └── embeddings.rs # Neon AI Gateway embeddings
│       ├── db/
│       │   ├── mod.rs        # Connection pool, migrations
│       │   └── queries.rs    # All SQLx queries (incl. guest migration)
│       ├── storage/
│       │   ├── mod.rs
│       │   └── s3.rs         # Neon Object Storage (S3-compatible)
│       ├── handlers/
│       │   ├── mod.rs
│       │   ├── auth.rs       # Register/Login handlers
│       │   ├── guest.rs      # Guest session creation
│       │   ├── chat.rs       # Chat endpoint with daily limits
│       │   ├── webhook.rs    # Paystack webhook (HMAC verified)
│       │   ├── user.rs       # User status & memory search
│       │   ├── payment.rs    # Payment init + guest history migration
│       │   ├── admin.rs      # Admin JSON APIs
│       │   └── admin_html.rs # Admin HTML pages + login
│       └── models/
│           ├── mod.rs
│           └── structs.rs    # Data structures (incl. health, guest migration)
├── frontend/             # Rust Slint frontend
│   ├── Cargo.toml
│   ├── build.rs
│   └── src/
│       ├── main.rs           # Slint event loop + API client (tokio::spawn)
│       └── ui/
│           ├── MainWindow.slint  # Root window (imports components)
│           └── components/       # AuthModal, ChatArea, InputArea, StatusBar, modals, Types
├── .gitignore
└── README.md
```

## Prerequisites

- Rust toolchain (rustup 1.75+)
- Neon account with PostgreSQL database and Object Storage
- Groq API key
- Paystack account (optional - placeholder keys included)

## Environment Variables

Create `backend/.env` from `backend/.env.example`:

## Backend Setup

### 1. Configure environment

```bash
cd cortexa/backend
cp .env.example .env
# Edit .env with your credentials
```

### 2. Run database migration

Ensure you have `sqlx-cli` installed:

```bash
cargo install sqlx-cli
sqlx migrate run
```

This creates:
- `users` table with authentication and subscription fields
- `user_memories` table with pgvector embeddings (1536 dimensions)
- `chat_history` table for conversation storage
- `ivfflat` index for vector similarity search

### 3. Start the backend

```bash
cargo run
```

The server will listen on `http://0.0.0.0:8080`.

### 4. Health check

```bash
curl http://localhost:8080/health
# Returns: {"status":"ok"}
```

## Frontend Setup

```bash
cd cortexa/frontend
cargo run
```

The Slint desktop window will open at 800x600 (resizable).

## API Endpoints

| Method | Path | Auth | Description |
|--------|------|------|-------------|
| GET | `/health` | No | Health check |
| POST | `/api/auth/register` | No | Register new user |
| POST | `/api/auth/login` | No | Login and get JWT |
| POST | `/api/guest/session` | No | Create/refresh a guest session from `device_id` |
| POST | `/api/chat` | Yes | Chat with AI (multipart: text + optional image) |
| GET | `/api/user/status` | Yes | User status (premium, daily uploads) |
| GET | `/api/memories` | Yes | Vector similarity memory search |
| POST | `/api/initialize-payment` | Yes | Create Paystack checkout |
| POST | `/api/migrate-guest-history` | Yes | Migrate guest chat history to user account |
| POST | `/api/webhook/paystack` | No | Paystack webhook (signature verified) |
| POST | `/admin/login` | No | Admin login (sets `cortexa_admin` cookie) |
| GET | `/admin` | Admin | Admin dashboard (HTML) |
| GET | `/admin/users/:id` | Admin | Admin user detail (HTML) |
| GET | `/admin/traffic` | Admin | Admin traffic view (HTML) |
| GET | `/api/admin/stats` | Admin | Usage statistics (JSON) |
| GET | `/api/admin/users` | Admin | List users (JSON) |
| GET | `/api/admin/users/:id` | Admin | User detail (JSON) |
| GET | `/api/admin/events` | Admin | Usage events (JSON) |

## Features

### AI Chat
- Text-only: `openai/gpt-oss-20b` model
- With images: `qwen/qwen3.8-27b` vision model
- Images uploaded to Neon Object Storage, deleted after AI processing
- Automatic fallback to secondary Groq provider on failure

### Daily Upload Limits
- **Free Tier**: 3 image uploads per day
- **Premium Tier**: 15 image uploads per day
- Limits reset at midnight UTC
- 429 response when limit exceeded

### Guest Mode
- Unregistered users can send up to 20 messages
- On the 21st message, input is disabled and a modal appears: "Register to save your chat history"
- After registering, guest history is migrated to the user's account via `POST /api/migrate-guest-history`

### Smart Memory (RAG)
- pgvector with `text-embedding-3-small` via Neon AI Gateway
- Cosine similarity search for the top 5 relevant memories
- Background memory extraction every 7 messages

### Paystack Integration
- `/api/initialize-payment` creates a checkout session
- Webhook verifies HMAC SHA512 signature
- Successful charge upgrades user to Premium

## Testing

### Backend

```bash
# Check compilation
cargo check

# Run tests
cargo test

# Test health endpoint
curl http://localhost:8080/health

# Test registration
curl -X POST http://localhost:8080/api/auth/register \
  -H "Content-Type: application/json" \
  -d '{"email":"test@example.com","username":"testuser","password":"password123"}'

# Test login
curl -X POST http://localhost:8080/api/auth/login \
  -H "Content-Type: application/json" \
  -d '{"email":"test@example.com","password":"password123"}'

# Test chat (requires JWT token)
curl -X POST http://localhost:8080/api/chat \
  -H "Authorization: Bearer <TOKEN>" \
  -F "text=Hello"

# Test Paystack webhook locally
curl -X POST http://localhost:8080/api/webhook/paystack \
  -H "Content-Type: application/json" \
  -d '{
    "event": "charge.success",
    "data": {
      "metadata": {
        "user_id": "<USER_UUID>"
      }
    }
  }'
```

### Frontend

```bash
cargo check
cargo run
```

## Deployment to Pxxl.app

1. Create a Pxxl.app account
2. Connect your GitHub repository
3. Add a Rust build environment
4. Set environment variables in the Pxxl dashboard:
   - `DATABASE_URL`
   - `NEON_BUCKET_NAME`
   - `AWS_ENDPOINT_URL_S3`
   - `AWS_ACCESS_KEY_ID`
   - `AWS_SECRET_ACCESS_KEY`
   - `AWS_REGION`
   - `GROQ_API_KEY`
   - `PAYSTACK_PUBLIC_KEY`
   - `PAYSTACK_SECRET_KEY`
   - `JWT_SECRET`
   - `PORT`
   - `RUST_LOG`
5. Deploy

## Project Structure

```
cortexa/
├── backend/
│   ├── Cargo.toml
│   ├── .env
│   ├── .env.example
│   ├── migrations/
│   │   └── 001_initial.sql
│   └── src/
│       ├── main.rs          # Entry point, /health, server setup
│       ├── app_state.rs     # Shared application state
│       ├── auth.rs          # JWT and password utilities
│       ├── ai/
│       │   ├── mod.rs
│       │   ├── provider.rs  # AIProvider trait + AIError
│       │   ├── groq.rs      # GroqProvider implementation
│       │   ├── router.rs    # AIRouter with fallback
│       │   └── embeddings.rs # Neon AI Gateway embeddings
│       ├── db/
│       │   ├── mod.rs       # Connection pool
│       │   └── queries.rs   # SQLx database queries
│       ├── storage/
│       │   ├── mod.rs
│       │   └── s3.rs        # Neon Object Storage client
│       ├── handlers/
│       │   ├── mod.rs
│       │   ├── auth.rs      # Register/Login handlers
│       │   ├── guest.rs     # Guest session creation
│       │   ├── chat.rs      # Chat endpoint
│       │   ├── webhook.rs   # Paystack webhook
│       │   ├── user.rs      # User status & memories
│       │   ├── payment.rs   # Payment init + guest migration
│       │   ├── admin.rs     # Admin JSON APIs
│       │   └── admin_html.rs # Admin HTML pages + login
│       └── models/
│           ├── mod.rs
│           └── structs.rs   # Data structures
├── frontend/
│   ├── Cargo.toml
│   ├── build.rs
│   └── src/
│       ├── main.rs          # Slint event loop + API client
│       └── ui/
│           ├── MainWindow.slint  # Root window (imports components)
│           └── components/       # AuthModal, ChatArea, InputArea, StatusBar, modals, Types
├── .gitignore
└── README.md
```

## Security Notes

- JWT tokens are signed with HS256 using `JWT_SECRET`
- Passwords are hashed with Argon2id
- Paystack webhooks are verified with HMAC SHA512
- API keys are never exposed to the frontend
- Images are deleted from S3 immediately after AI processing
- `.env` is in `.gitignore` - never commit credentials

## License

MIT