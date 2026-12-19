-- Conversation metadata for the existing exchange-based chat history rows.
ALTER TABLE chat_history
    ADD COLUMN title TEXT NOT NULL DEFAULT 'New chat',
    ADD COLUMN updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    ADD COLUMN is_pinned BOOLEAN NOT NULL DEFAULT false;

UPDATE chat_history
SET title = CASE
        WHEN jsonb_typeof(messages) = 'array'
             AND jsonb_array_length(messages) > 0
             AND messages -> 0 ->> 'role' = 'user'
        THEN COALESCE(NULLIF(TRIM(LEFT(messages -> 0 ->> 'content', 80)), ''), 'New chat')
        ELSE 'New chat'
    END,
    updated_at = created_at;

CREATE INDEX chat_history_user_updated_idx
    ON chat_history (user_id, is_pinned DESC, updated_at DESC);