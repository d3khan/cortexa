# Cortexa: DeepSeek-style chat, reliable messaging, accounts, web client, and admin rebuild

## Execution contract

- Implement directly; do not stop for approvals or print files instead of writing them. Before editing any existing file, read that entire file again. Write complete files when a rewrite is required; do not guess missing context.
- The clean `main` checkout at commit `64574e3` is the source of truth. The handoff overstates current progress: there is no `002` migration, web client, conversations API, settings, or account deletion. Slint resolves to **1.19.1** in `frontend/Cargo.lock`.
- Do not read or print `backend/.env`; never commit credentials. Do not edit applied `001_initial.sql`; add `002_conversations.sql`. Do not change Paystack, deployment, Android, or video support in this task.
- Use the supplied screenshot descriptions only; do not look for deleted images. Match DeepSeek's layout and restraint, not its branding.
- Keep the build warning-free from Cortexa code. Do not add `#![allow(warnings)]`, do not use synchronous Slint callback return values, and do not start duplicate desktop UI work in `ChatWindow.slint`.
- Every test server must be stopped before completion. Logs must remain available at `backend/backend.log`; prove port 8080 is free before the final report.
- Before deployment, separately rotate the previously exposed Neon, S3, Groq, and JWT credentials. That rotation and Pxxl deployment are out of scope here.

## Confirmed root causes

- `frontend/src/ui/components/InputArea.slint` uses a single-line `TextInput`, has no Enter handler, cannot newline, and clears a separate binding rather than a reliable two-way editor binding.
- `frontend/src/main.rs` labels every picked file `image.jpg`/`image/jpeg`; `backend/src/ai/groq.rs` also emits every data URL as JPEG. PNG/WebP requests are therefore mislabeled.
- `backend/src/handlers/chat.rs` increments upload counters before fallible storage and AI calls and never refunds failed attempts. The send UI also rejects image-only messages.
- `AuthModal.slint` has unlabeled inputs, only three signup fields, and a fixed light secondary-button background with light text in dark mode.
- `ChatArea.slint` renders user text in gold instead of the primary readable text color. Errors are routed through `chatDisplay` or the attachment label rather than a visible toast.
- `MainWindow.slint` has no sidebar, conversations, or settings. `ChatWindow.slint` is unused by `build.rs` and is an obsolete, conflicting implementation.
- `backend/src/main.rs` has no `/` route. `/admin/login` is correctly outside admin middleware, so preserve that exemption while adding routes.
- `admin_html.rs` always renders navigation, calls Events “Traffic,” uses non-clickable stat cards and email-only links, and lacks delete/drill-down/pagination. Its search is debounce-only, with no submit button, Enter flow, empty state, or request-error state.
- The current `chat_history` row is an exchange containing a JSON array, not a conversation. Conversation counts based on row counts will become wrong after conversations are introduced.

## 1. Add a coherent design system and remove the obsolete UI

**Files:** new `frontend/src/ui/components/Theme.slint`, `Controls.slint`, `FormField.slint`, `Toast.slint`; rewrite `Types.slint`, `MainWindow.slint`, `StatusBar.slint`, `InputArea.slint`, `ChatArea.slint`, `AuthModal.slint`, `GuestLimitModal.slint`, `LimitModal.slint`; delete unused `ChatWindow.slint`.

- Create one global `Theme` with `dark` defaulting to true and these semantic colors:
  - Dark: background `#0D0D0D`, sidebar `#171717`, card `#1F1F1F`, input `#2A2A2A`, border `#3A3A3A`, text `#ECECEC`, dim `#9B9B9B`, user bubble `#2F2F2F`.
  - Light: background `#FFFFFF`, sidebar `#F7F7F8`, card `#FFFFFF`, input `#F4F4F4`, border `#E3E3E3`, text `#1A1A1A`, dim `#6B6B6B`, user bubble `#F0E8D8`.
  - Both: accent `#C5A059`, text on accent `#1A1A1A`, danger `#E5484D`. Body and message text always use `Theme.text`; never use accent for long message text.
- Build custom `ActionButton`, `SecondaryButton`, `IconButton`, and `LinkButton` from `Rectangle` + `Text`/`Path` + `TouchArea`: 8px radius, visible hover/pressed/focus states, disabled state at 40% opacity, minimum 36–40px click targets. Do not use std-widgets `Button` or emojis; use vector `Path` icons for send, attach, collapse, close, and chevrons.
- Build a reusable labeled `FormField`: visible label, readable placeholder, theme-aware border/focus, password support, two-way `text`, and an `accepted` callback. Slint 1.19.1 `LineEdit` supports labels via surrounding `Text`, `placeholder-text`, `input-type`, `accepted(string)`, and `key-pressed`; use it rather than inventing widgets.
- Replace every hard-coded palette reference with semantic theme values. Use 15–16px body text and `Theme.dim` only for secondary hints, never error text. Errors use danger/high-contrast text in a toast or inline form error.
- Rewrite auth as a centered card with a dimmed overlay and explicit fields:
  - Sign in: **Email or username**, **Password**.
  - Create account: **Email address**, **Username**, **Password**, **Confirm password** (exactly four inputs).
  - Add client-side required/match validation, readable inline errors, in-flight disabling, Enter submission, and a transparent/custom link-style view switch. Clear passwords when switching views, but preserve email/username.
- Replace permanent/faint error lines with top-center toasts that auto-hide after four seconds. Keep actionable backend messages; do not leak raw stack traces or credentials.

## 2. Rebuild the desktop shell as the DeepSeek-style layout

**Files:** new `Sidebar.slint`, `SettingsModal.slint`; rewrite `MainWindow.slint`, `StatusBar.slint`, `ChatArea.slint`, `InputArea.slint`, `Types.slint`; rewrite `frontend/src/main.rs` to supply the models/callbacks.

- Use a collapsible left sidebar, animated between 260px and 0px, with its state persisted. Include product name, New chat, local conversation search, conversation list, and a bottom account row.
- Group conversations as **Pinned**, **Today**, **Previous 7 days**, **Previous 30 days**, and **Older** so old records never disappear. Support select, rename, pin/unpin, and delete. Show active, hover, and keyboard-focus states.
- Guest account row opens sign-in. Registered account row opens a small menu with Settings, Upgrade, and Sign out. Signing out must not silently merge guest and account histories.
- Main area:
  - Empty state with a random greeting using the registered username (Guest when unauthenticated).
  - Assistant messages full-width/left aligned; user messages in a right-aligned restrained bubble, both wrapped and readable.
  - Auto-scroll with `ListView.ensure-row-visible(last, ScrollBehavior.instant)` after messages change.
  - Bottom composer centered at max-width 760px, multiline from one to six lines, paperclip, subtle “Memory on” pill, circular accent send button, attachment chip with X, and hint `Enter to send · Shift+Enter for a new line`.
- Use a real `TextEdit` with two-way `text <=> root.input_text`. Its documented `key-pressed(KeyEvent) -> EventResult` runs before normal editing: plain Enter invokes the same send function and returns `accept`; Shift+Enter returns `reject` so the newline is inserted. The send button and Enter must call one shared validation/send path.
- Can-send means non-whitespace text **or** one attachment. Guests clicking attach get a toast before any file dialog opens. Registered users may choose one JPG/JPEG/PNG/WebP up to 5 MiB; validate extension and actual MIME/type on both client and server.
- On send, immediately clear the editor and attachment chip, preserve a local draft snapshot, disable duplicate sends, show the user message plus a pending assistant indicator, and restore the draft/chip with a toast if the request fails. Never leave the sent text stuck in the composer and never silently discard a failed draft.
- Settings must contain:
  - Account: change email, change username, change password; all require current password.
  - Appearance: dark/light theme.
  - Danger zone: type `DELETE` and enter current password to permanently delete the account.
- Add callbacks for conversations, settings updates, attachment removal, toast dismissal, sign out, and account deletion; do not overload `chatDisplay` or `imageFilePath` as error channels.

## 3. Introduce conversations without destructive schema changes

**Files:** new `backend/migrations/002_conversations.sql`; rewrite `backend/src/models/structs.rs`, `backend/src/db/queries.rs`, `backend/src/handlers/chat.rs`, `backend/src/handlers/auth.rs`; new `backend/src/handlers/conversations.rs`; update `handlers/mod.rs`, `main.rs`, and desktop state in `frontend/src/main.rs`.

- In `002_conversations.sql`, add to `chat_history`: `title TEXT NOT NULL DEFAULT 'New chat'`, `updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()`, and `is_pinned BOOLEAN NOT NULL DEFAULT false`; index `(user_id, is_pinned, updated_at DESC)` or equivalent list-query indexes.
- Backfill `updated_at = created_at` and derive a useful title from the first user message, falling back to `New chat`. Keep each existing exchange as its own legacy conversation rather than risking a destructive merge.
- Keep the existing JSONB message array to minimize schema churn. New message objects contain `role`, `content`, `created_at`, and optional `attachment_name`/`attachment_type`; never store image bytes or a deleted S3 URL. All SQL that counts messages must use JSON array elements/length, not conversation row counts.
- Registered conversation API, all scoped by both conversation ID and authenticated user ID:
  - `GET /api/conversations` — summaries ordered pinned first, then `updated_at DESC`.
  - `POST /api/conversations` — create an empty conversation when explicitly requested.
  - `GET /api/conversations/{id}/messages` — full ordered message array.
  - `PATCH /api/conversations/{id}` — validate and update title and/or pinned state.
  - `DELETE /api/conversations/{id}` — delete only an owned conversation.
  - `POST /api/chat` accepts optional multipart `conversation_id`; if absent, create a conversation with the first successful exchange. Append the user/assistant pair and update title/timestamp atomically. Auto-title from the first text, or attachment name/`Image chat` for image-only chats. Return `conversation_id` and title with the AI response.
  - Return 404 for missing or another user's conversation; never allow cross-user reads/updates/deletes.
- Desktop local state must use versioned, serde-defaulted structures so existing `state.json` still loads. Separate `guest_conversations` from registered account/cache data; include device ID, theme, sidebar state, active IDs, and pending attachment only in memory.
- Guest conversations remain local JSON with the same titles/messages/pinning behavior. The server-side 20-message limit remains authoritative; do not display upload counters.
- Registered New chat starts an empty draft; first successful send creates/selects the server conversation. Refresh summaries after success. Load the active account's conversations after login/startup and handle network errors with a toast rather than wiping local state.

## 4. Make guest-to-account migration atomic and preserve drafts on failure

**Files:** `frontend/src/main.rs`, new web client state code, `backend/src/handlers/auth.rs`, `backend/src/db/queries.rs`, `backend/src/models/structs.rs`.

- Registration sends email, username, password, confirm password, guest ID, and the guest conversation collection. Backend rejects password mismatch with 400 and validates the same email/username/password rules as profile updates.
- In one database transaction: create the user, insert every supplied guest conversation and message, reassociate that guest's usage events, and record registration. Any failure rolls back everything.
- Do not clear local guest conversations until the registration response confirms the transaction committed. On network/validation/server failure, retain the guest session, messages, current draft, and attachment so retry is safe. After success, clear only the migrated guest data and load the new account's server conversations.
- Login to an existing account switches to that account's conversations; it must not run `guest_limit_reset()` or claim that guest history was migrated. Sign out may restore the still-local guest workspace, but must never mix it with the registered account cache.

## 5. Fix image chat and upload accounting end to end

**Files:** `frontend/src/main.rs`, `backend/src/ai/provider.rs`, `backend/src/ai/router.rs`, `backend/src/ai/groq.rs`, `backend/src/handlers/chat.rs`, `backend/src/db/queries.rs`, `backend/src/storage/s3.rs` only if needed for cleanup/error handling.

- Preserve the selected file's real filename and MIME type through the desktop multipart request. Send exactly one `POST /api/chat` multipart request containing text, optional conversation ID, and optional image.
- Introduce a typed AI image input carrying bytes and media type instead of `Vec<u8>` alone. Build the Groq data URL with the actual `image/jpeg`, `image/png`, or `image/webp` MIME type. The current `qwen/qwen3.8-27b` vision ID is valid per Groq's official vision documentation; keep it.
- Align the text model with the agreed handoff: `llama-3.3-70b-versatile`, and update README references. Do not invoke the same Groq provider twice as a fake fallback; retain router support for a genuinely different future provider, but use one configured provider now.
- Server-side: reject unsupported MIME, empty images, more than one image, and images over 5 MiB with clear 4xx errors. Configure an explicit multipart body limit slightly above 5 MiB. For image-only input, use a neutral vision prompt such as `Describe the attached image.` while preserving the attachment name in displayed history.
- Keep S3 upload → AI processing → immediate delete. Use a matching file extension in the temporary key, attempt deletion after both success and failure, and log cleanup failure without exposing secrets.
- Reserve quota atomically with `SELECT ... FOR UPDATE` to prevent concurrent overuse, but compensate exactly once on every storage/AI/history failure. Only completed uploads may remain in `daily_uploads`/`total_uploads` and receive an `upload` usage event. Return counters only after success. Prefer this compensating reservation over holding a database transaction/row lock during external API calls.
- Guest image attempts remain 403 and must not increment guest message count or upload counters. Successful text-only chat must not change upload counters.

## 6. Add account settings and secure deletion APIs

**Files:** rewrite `backend/src/handlers/user.rs`; update `auth.rs`, `db/queries.rs`, `models/structs.rs`, `main.rs`, desktop `SettingsModal.slint`/callbacks, and equivalent web settings.

- `PATCH /api/user/profile`: optional new email/username plus required current password. Require at least one change, trim/validate values, verify password, enforce uniqueness, update atomically, log the change, and return a fresh token plus current user profile.
- `POST /api/user/password`: current password, new password, confirm password. Verify current password, require match and minimum length 8, hash with Argon2id, update, and return a fresh token. Do not return password hashes in any response.
- `DELETE /api/user/account`: require current password and JSON confirmation exactly `DELETE`. Verify, then transactionally delete the user's usage events and user row; existing foreign keys cascade to conversations/messages and memories. Object Storage should contain no retained images because processed uploads are deleted.
- `DELETE /api/admin/users/{id}`: admin-only equivalent with the same transactional cleanup. Return 404 for an unknown user. Never expose `password_hash` or vector embeddings in admin/user APIs.
- Ensure a deleted user's old JWT cannot continue chatting or reading data: protected user handlers/middleware must verify that the token's user still exists and return 401 when it does not.
- Frontend deletion clears registered tokens/account cache only after success and returns to a clean guest workspace. Wrong password/confirmation leaves the account and local state untouched.

## 7. Serve the web application from `/`

**Files:** new `backend/src/handlers/web.rs`, `backend/src/web/index.html`, `backend/src/web/app.css`, `backend/src/web/app.js`; update `backend/src/main.rs`.

- Serve `GET /` as the web chat application and `GET /app.css`/`GET /app.js` with correct MIME/cache headers using `include_str!`; no Slint WASM, Node runtime, external CDN, or second backend.
- Reproduce the same responsive DeepSeek-style layout, palette, dark/light themes, collapsible sidebar, conversation grouping/actions, greeting, messages, attachment chip, toasts, auth views, and settings as desktop.
- Use vanilla JS `fetch`, `FormData`, and localStorage for device ID, user/guest tokens, theme, sidebar state, and guest conversations. Use a `<textarea>`: Enter without Shift prevents default and sends; Shift+Enter retains native newline behavior. Buttons must be real semantic `<button>` elements.
- Mirror desktop send semantics: one multipart request, real file MIME, immediate clear with failure restoration, in-flight lock, guest attach block, registered image-only support, and visible response/error states.
- Render user/AI content with `textContent` or safe DOM creation, not unsanitized `innerHTML`. Validate auth/profile inputs and use the same migration/delete contracts as desktop.
- `/admin` remains a separate server-rendered admin site; unauthenticated `/admin` redirects to `/admin/login`. `/` must never redirect visitors to admin login.

## 8. Rebuild and polish admin

**Files:** rewrite `backend/src/handlers/admin_html.rs`, `backend/src/handlers/admin.rs`; update `backend/src/db/queries.rs`, `models/structs.rs`, `main.rs`.

- Use a shared admin design system matching the app's charcoal/gold language: max-width content, clear headings/descriptions, spacious cards/panels, responsive tables, styled inputs/buttons/badges/pagination, and hover/active/focus states.
- Login is a centered standalone card with no Dashboard/Events navigation. Preserve GET/POST `/admin/login` as middleware-exempt and rate-limited. After authentication, show Dashboard/Events nav with active states.
- Rename `/admin/traffic` to `/admin/events`; keep the old URL only as a redirect. Add event type, user UUID, UTC from/to filters, Clear, and page-size/offset pagination with Previous/Next and result counts.
- Dashboard stat cards are links to `/admin/stats/{metric}` with title, value, short definition, and hover/focus affordance. Implement JSON drill-downs at `GET /api/admin/stats/{metric}/items?limit=&offset=` using a whitelist, never arbitrary SQL metric names.
- Drill-down definitions must exactly match card queries and all daily boundaries must be UTC:
  - Total/premium users → contributing user rows.
  - Messages today/total messages → individual JSON message elements, with role, excerpt, owner, conversation ID, and timestamp (legacy fallback to row timestamp). Do not count conversation rows as messages.
  - Uploads today/total uploads → per-user contribution rows, including the number contributed; use the same UTC/reset and successful-upload rules as the cards.
  - Active guests → define the label/description precisely as guest sessions with at least one message unless a real last-active metric is added; list those sessions.
  - Events today → the actual usage event rows for the current UTC day.
- Users table headers: **Email address**, **Username**, **Subscription plan**, **Image uploads today**, **Image uploads (lifetime)**, **Last active (UTC)**, **Registered (UTC)**. Add `Daily counters reset at midnight UTC` near the table.
- Make the entire row clickable and keyboard activable (`tabindex`, Enter), with hover/focus styling; remove the email-only-only navigation dependency. Search by email OR username with ILIKE, a visible Search button, Enter submission, and debounced live results. Handle stale responses, loading, errors, and `No users found`.
- User detail must show every non-secret record held: full account fields/timestamps/plan expiry, counters, conversations with their messages, memory facts/categories/timestamps (not embeddings), and paginated usage events. Add a prominent danger-zone Delete account action requiring explicit confirmation, then return to Dashboard with a success message.
- Escape all dynamic HTML/JS values. Do not interpolate raw message content, metadata, usernames, or email addresses into markup.

## 9. Add user-controlled development processes and update documentation

**Files:** new `scripts/start-backend.ps1`, `scripts/start-frontend.ps1`, `scripts/stop-dev.ps1`, `scripts/backend-logs.ps1`; update `.gitignore` and `README.md`.

- `start-backend.ps1`: build/start in a visible PowerShell window, write combined stdout/stderr to `backend/backend.log` while allowing live viewing, and identify the actual process so it can be stopped. Do not leave an unmanaged hidden terminal.
- `start-frontend.ps1`: run the desktop app from a visible terminal with clear startup errors.
- `stop-dev.ps1`: stop `cortexa-backend.exe` and `cortexa-frontend.exe` (including child processes), tolerate already-stopped processes, and verify nothing is listening on port 8080.
- `backend-logs.ps1`: show the last 50 lines and follow `backend/backend.log`. Ignore `*.log` and any local PID/runtime files in `.gitignore`.
- README must document `/` versus `/admin`, the four-field registration payload, conversation/profile/password/delete APIs, admin drill-downs/events, visible start/log/stop commands, and correct model names. Remove stale Traffic and three-field examples.

## 10. Validation and completion gate

Run formatting, `cargo check`, `cargo test`, and Clippy for both crates; Cortexa code must produce no warnings. Apply migrations to the development database without editing `001` or resetting user data. Use unique test accounts and clean them up.

### Automated/API checks

1. `/health` and `/` return 200; `/` contains the web client. Unauthenticated `/admin` redirects to `/admin/login`; login HTML has no Dashboard/Events nav; valid login sets the cookie and opens `/admin`.
2. Signup with mismatched confirmation returns 400; valid four-field signup succeeds. Duplicate email/username returns 409. Register with multiple guest conversations commits all of them; an induced failure commits none.
3. Guest text chat returns 200. Set a disposable guest to `message_count=19`: next text chat returns count 20 and the following one returns 429 `GUEST_LIMIT`. Guest image chat returns 403 without count changes.
4. Create/list/load/rename/pin/delete conversations; verify ordering, auto-title, message append, updated timestamps, and that user B cannot access user A's conversation.
5. Signed-in text chat and multipart image chat return 200 for JPEG, PNG, and WebP, including image-with-text and image-only requests. Verify real MIME reaches the AI request and temporary S3 cleanup is attempted.
6. After a successful image response, daily/lifetime counters increase exactly once. Force storage failure and AI failure separately: response is a useful error, counters and successful-upload events are unchanged after compensation, and the client draft/attachment is restored.
7. Profile wrong-password/uniqueness/validation failures work; valid email/username updates return a fresh token. Password mismatch/wrong current password fail; new password works and old password no longer logs in.
8. Self-delete requires exact confirmation and correct password. Admin delete works. After either, the user, conversations, memories, and associated usage events are gone and the old token receives 401.
9. Admin search matches case-insensitive partial email and username. Each stat card's number equals the aggregate of its drill-down rows across pages, including message-element counts and UTC-day filters. Events filters and pagination return consistent subsets.
10. Verify no unauthenticated admin API succeeds, non-admin JWTs cannot access admin APIs, and no admin response contains `password_hash` or embeddings.

### Manual desktop/web checklist

- Plain Enter sends; Shift+Enter inserts a newline; click and Enter follow the identical path. Composer and chip clear immediately, focus remains usable, duplicate sends are blocked, and failed sends restore the draft.
- Guest attach produces a readable toast; registered attach/send works; attachment removal works; long/multiline messages wrap and auto-scroll correctly.
- Both themes have readable body, placeholder, hint, error, button, and modal text. No white-on-white controls, gold message bodies, or faint permanent error lines.
- Sidebar collapse survives restart; New chat, search, grouping, selection, rename, pin, delete, sign out, settings, theme, and account deletion work. Signup shows exactly four fields and validates confirmation.
- `/` provides the same core behavior in a current browser at desktop and narrow widths. `/admin` login has no nav; stat cards and entire user rows are clickable; Search button/Enter/live search work; Events and user-detail pages are polished and usable.
- Run `scripts/stop-dev.ps1`, then confirm no Cortexa processes and no listener on port 8080. Final report must list files changed, commands/tests and results, `backend/backend.log`, any external-service limitation, and the manual checklist status. Do not claim an unrun image/upload or browser test passed.
