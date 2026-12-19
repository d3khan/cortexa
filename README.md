# Cortexa - AI Chatbot Application

A production-ready, cross-platform AI chatbot application with a Rust (Axum) backend, a server-rendered web client, and a Rust (Slint) desktop frontend. Features AI chat with image support, conversations with pinning, RAG-based smart memory, daily upload limits, premium tiers, Paystack payment integration, guest-to-user history migration, account settings with secure deletion, and an admin dashboard.

## Web client vs. admin

- `/` — the responsive web chat client (vanilla JS + `fetch`/`FormData`/localStorage, served via `include_str!` from `backend/src/web/`). Same DeepSeek-style layout, themes, conversations, auth, and settings as the desktop app. It never redirects visitors to the admin login.
- `/admin` — a separate, server-rendered admin site with its own cookie authentication. Unauthenticated `/admin` redirects to `/admin/login`.
- `/admin/traffic` — legacy URL; redirects to `/admin/events`.

## Architecture

```
cortexa/
├── backend/                      # Rust Axum backend
│   ├── Cargo.toml
│   ├── .env / .env.example
│   ├── migrations/
│   │   ├── 001_initial.sql       # users, memories, chat_history (never edit)
│   │   └── 002_conversations.sql # conversation titles/pinning, indexes, backfill
│   └── src/
│       ├── main.rs               # Entry point, routes, auth/admin middleware
│       ├── app_state.rs          # Shared application state
│       ├── auth.rs               # JWT and password utilities
│       ├── ai/                   # Groq provider (text + vision), router, embeddings
│       ├── db/                   # Connection pool, migrations, queries
│       ├── storage/              # Neon Object Storage (S3-compatible)
│       ├── handlers/
│       │   ├── auth.rs           # Register (four fields) / login
│       │   ├── guest.rs          # Guest session creation
│       │   ├── chat.rs           # Chat endpoint (multipart text + image)
│       │   ├── conversations.rs  # Conversations CRUD + messages
│       │   ├── user.rs           # Status, profile, password, account deletion, memories
│       │   ├── payment.rs        # Paystack init + guest history migration
│       │   ├── webhook.rs        # Paystack webhook (HMAC verified)
│       │   ├── admin.rs          # Admin JSON APIs
│       │   ├── admin_html.rs     # Admin HTML pages + login
│       │   └── web.rs            # Web client served from /
│       ├── web/                  # index.html, app.css, app.js (web client)
│       └── models/               # Data structures
├── frontend/                     # Rust Slint desktop frontend
│   ├── Cargo.toml
│   ├── build.rs
│   └── src/
│       ├── main.rs               # Entry: runtime, window, wiring
│       ├── state.rs              # Persisted state (~/.cortexa/state.json, versioned)
│       ├── app.rs                # App struct + snapshot
│       ├── api_auth.rs           # Guest session, login, register
│       ├── api_account.rs        # Profile, password, delete account, sign out
│       ├── api_chat.rs           # Send message, image upload, payment
│       ├── api_conversations.rs  # Conversations API client
│       ├── startup.rs            # Initial state + background boot tasks
│       ├── support.rs            # UI/model/toast helpers
│       ├── handlers/             # Slint callback wiring (auth, account, chat, conversations, ui)
│       └── ui/
│           ├── MainWindow.slint  # Root window
│           ├── components/       # Theme, Controls, FormField, Toast, Types
│           ├── settings/         # AccountTab, AppearanceTab, DangerTab
│           └── *.slint           # Sidebar, ChatArea, InputArea, modals, StatusBar
├── scripts/                      # Development process scripts (PowerShell)
│   ├── start-backend.ps1
│   ├── start-frontend.ps1
│   ├── stop-dev.ps1
│   └── backend-logs.ps1
├── .gitignore
└── README.md
```

## Prerequisites

- Rust toolchain (rustup 1.75+)
- Windows PowerShell 5.1+ for the development scripts
- Neon account with PostgreSQL database and Object Storage
- Groq API key
- Paystack account (optional - placeholder keys included)

## Environment Variables

Create `backend/.env` from `backend/.env.example`:

| Variable | Purpose |
|----------|---------|
| `DATABASE_URL` | Neon Postgres connection string |
| `AWS_ENDPOINT_URL_S3`, `AWS_REGION`, `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `NEON_BUCKET_NAME` | Neon Object Storage |
| `GROQ_API_KEY` | Groq AI provider |
| `NEON_AI_GATEWAY_ENDPOINT`, `NEON_AI_GATEWAY_API_KEY` | Embeddings for smart memory |
| `JWT_SECRET` | Token signing |
| `PAYSTACK_PUBLIC_KEY`, `PAYSTACK_SECRET_KEY` | Payments |
| `PORT` (default 8080), `RUST_LOG` (default info) | Server |

## Running development

All commands run from the repository root in PowerShell:

```powershell
# Build + start the backend in a visible window; stdout/stderr stream to
# backend/backend.log and the process runs as cortexa-backend.exe
.\scripts\start-backend.ps1

# Start the desktop frontend from a visible terminal (process: cortexa-frontend.exe)
.\scripts\start-frontend.ps1

# Follow backend logs (last 50 lines, then live; Ctrl+C to stop)
.\scripts\backend-logs.ps1

# Stop backend + frontend (incl. child processes), tolerate already-stopped,
# then verify nothing listens on port 8080
.\scripts\stop-dev.ps1
```

Manual alternative:

```bash
cd backend && cargo run    # listens on http://0.0.0.0:8080
cd frontend && cargo run   # opens the Slint desktop window
```

Health check:

```bash
curl http://localhost:8080/health   # {"status":"ok"}
```

## Database migrations

```bash
cargo install sqlx-cli   # once
cd backend && sqlx migrate run
```

- `001_initial.sql` (applied, never edit): `users`, `user_memories` (pgvector, 1536 dimensions), `chat_history`, ivfflat index.
- `002_conversations.sql`: adds `title`, `updated_at`, `is_pinned` to `chat_history`, list-query indexes, and backfills `updated_at = created_at` with titles derived from the first user message. Each legacy exchange remains its own conversation.

## API endpoints

### Public

| Method | Path | Description |
|--------|------|-------------|
| GET | `/` | Web chat client |
| GET | `/app.css`, `/app.js`, `/favicon.ico` | Web client assets |
| GET | `/health` | Health check |
| POST | `/api/auth/register` | Register - four fields: `email`, `username`, `password`, `confirm_password` (plus optional `guest_id` and `conversations` for atomic guest migration) |
| POST | `/api/auth/login` | Login with email-or-username + password |
| POST | `/api/guest/session` | Create/refresh a guest session from `device_id` |
| POST | `/api/webhook/paystack` | Paystack webhook (signature verified) |

### User APIs (Bearer JWT)

| Method | Path | Description |
|--------|------|-------------|
| POST | `/api/chat` | Chat - multipart: `text`, optional `conversation_id`, optional `image` (JPEG/PNG/WebP, max 5 MiB) |
| GET | `/api/conversations` | Summaries, pinned first then `updated_at DESC` |
| POST | `/api/conversations` | Create an empty conversation |
| GET | `/api/conversations/{id}` | Conversation summary + messages |
| GET | `/api/conversations/{id}/messages` | Full ordered message array |
| PATCH | `/api/conversations/{id}` | Update `title` and/or `is_pinned` |
| DELETE | `/api/conversations/{id}` | Delete an owned conversation |
| GET | `/api/user/status` | Premium status + upload counters |
| GET | `/api/user/profile` | Current profile |
| PATCH | `/api/user/profile` | Update email/username - requires `current_password`; returns a fresh token |
| POST | `/api/user/password` | Change password - `current_password`, `new_password`, `confirm_password`; returns a fresh token |
| DELETE | `/api/user/account` | Delete account - requires `current_password` + `confirmation: "DELETE"` |
| GET | `/api/memories` | Vector similarity memory search |
| POST | `/api/initialize-payment` | Create Paystack checkout |
| POST | `/api/migrate-guest-history` | Migrate guest chat history |

Conversations are scoped by both conversation ID and authenticated user ID; missing or foreign conversations return 404. Password hashes and embeddings are never returned. A deleted user's old JWT is rejected with 401.

### Admin APIs (cookie auth)

| Method | Path | Description |
|--------|------|-------------|
| GET/POST | `/admin/login` | Admin login (sets `cortexa_admin` cookie), rate-limited |
| GET | `/admin` | Dashboard - stat cards link to drill-downs |
| GET | `/admin/stats/{metric}` | Drill-down page (whitelisted metrics only) |
| GET | `/admin/users/{id}` | User detail: account fields, counters, conversations, memories, events |
| POST | `/admin/users/{id}/delete` | Delete user (transactional cleanup) |
| GET | `/admin/events` | Usage events with type/user/UTC date filters + pagination |
| GET | `/api/admin/stats` | Aggregate statistics |
| GET | `/api/admin/stats/{metric}/items?limit=&offset=` | Drill-down items (message-element counts, UTC-day boundaries) |
| GET | `/api/admin/users` | User list - search by email OR username (ILIKE) |
| GET/DELETE | `/api/admin/users/{id}` | User detail / delete |
| GET | `/api/admin/events` | Usage events (JSON) |

## Features

### AI Chat
- Text model: `openai/gpt-oss-20b` (free developer-tier access; `llama-3.3-70b-versatile` is Enterprise-only on Groq and unreachable with standard keys)
- Vision model: `qwen/qwen3.8-27b`
- A single configured Groq provider is used; the router retains support for a genuinely different future provider.
- Images: real filename + MIME preserved end to end; uploaded to Neon Object Storage and deleted immediately after AI processing (on success and failure). Upload counters are compensated exactly once on storage/AI/history failure.
- Conversations: auto-titled from the first message, pin/unpin, rename, delete; desktop sidebar groups Pinned / Today / Previous 7 days / Previous 30 days / Older.

### Guest Mode
- Unregistered users can send up to 20 messages (server-authoritative; 429 `GUEST_LIMIT` beyond that).
- Guest image uploads are rejected with 403 and never increment counters.
- Registration migrates guest conversations atomically in one database transaction; on any failure nothing is committed and local drafts/sessions are preserved.

### Daily Upload Limits
- **Free Tier**: 3 image uploads per day
- **Premium Tier**: 15 image uploads per day
- Limits reset at midnight UTC; 429 response when exceeded.

### Account Settings
- Change email/username (current password required; fresh token returned).
- Change password (Argon2id, minimum 8 characters).
- Danger zone: type `DELETE` + current password for permanent deletion; conversations, memories, and usage events are removed transactionally.

### Smart Memory (RAG)
- pgvector with `text-embedding-3-small` via Neon AI Gateway
- Cosine similarity search for the top 5 relevant memories
- Background memory extraction every 7 messages

### Paystack Integration
- `/api/initialize-payment` creates a checkout session
- Webhook verifies HMAC SHA512 signature
- Successful charge upgrades the user to Premium

## Testing

```bash
cd backend

# Compile / lint / test
cargo check
cargo clippy
cargo test

# Health
curl http://localhost:8080/health

# Register (four-field payload)
curl -X POST http://localhost:8080/api/auth/register \
  -H "Content-Type: application/json" \
  -d '{"email":"test@example.com","username":"testuser","password":"password123","confirm_password":"password123"}'

# Login
curl -X POST http://localhost:8080/api/auth/login \
  -H "Content-Type: application/json" \
  -d '{"email":"test@example.com","password":"password123"}'

# Chat (requires JWT token)
curl -X POST http://localhost:8080/api/chat \
  -H "Authorization: Bearer <TOKEN>" \
  -F "text=Hello"

# Conversations
curl http://localhost:8080/api/conversations -H "Authorization: Bearer <TOKEN>"
```

Frontend:

```bash
cd frontend
cargo check && cargo run
```

## Deployment to Pxxl.app

1. Create a Pxxl.app account
2. Connect your GitHub repository
3. Add a Rust build environment
4. Set the environment variables listed above in the Pxxl dashboard
5. Deploy

## Security Notes

- JWT tokens are signed with HS256 using `JWT_SECRET`; protected user routes verify the token's user still exists (deleted users get 401)
- Passwords are hashed with Argon2id; password hashes and vector embeddings are never exposed in any API response
- Paystack webhooks are verified with HMAC SHA512
- API keys are never exposed to the frontend
- Admin HTML escapes all dynamic values; SQL uses bind parameters only (drill-down metrics are whitelisted)
- Images are deleted from S3 immediately after AI processing
- `.env`, `*.log`, and local runtime files are in `.gitignore` - never commit credentials

## License

MIT