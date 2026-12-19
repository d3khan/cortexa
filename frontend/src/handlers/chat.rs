use crate::app::App;
use crate::support::{conversations_model, messages_model, toast_model, update_ui};
use crate::MainWindow;
use slint::Weak;
use std::sync::Arc;

pub(crate) fn register(window: &MainWindow, app: &Arc<App>, weak: &Weak<MainWindow>) {
    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_sendMessage(move |text| {
            let app = app.clone();
            let weak = weak.clone();
            let text = text.to_string();
            if text.trim().is_empty() {
                return;
            }
            update_ui(&weak, |window| window.set_isLoading(true));
            tokio::spawn(async move {
                let result = app.send_message(text).await;
                match result {
                    Ok(chat_response) => {
                        let conversation_id = chat_response.conversation_id.to_string();
                        let uploads = (chat_response.daily_uploads, chat_response.total_uploads);
                        // Refresh conversations and load the active one
                        let (conversations, messages) =
                            if let Ok(conversations) = app.load_conversations().await {
                                let _ = app
                                    .select_conversation(chat_response.conversation_id.clone())
                                    .await;
                                let messages = app
                                    .load_conversation(chat_response.conversation_id.clone())
                                    .await
                                    .ok();
                                (Some(conversations), messages)
                            } else {
                                (None, None)
                            };
                        update_ui(&weak, move |window| {
                            window.set_isLoading(false);
                            // Clear input and attachment
                            window.set_inputText("".into());
                            window.set_attachmentName("".into());
                            window.set_attachmentType("".into());
                            window.set_hasAttachment(false);
                            if let Some(conversations) = conversations {
                                window.set_conversations(conversations_model(conversations));
                            }
                            if let Some(messages) = messages {
                                window.set_activeConversationId(conversation_id.into());
                                window.set_messages(messages_model(messages));
                            }
                            // Show upload counters if applicable
                            if uploads.0 > 0 || uploads.1 > 0 {
                                window.set_toasts(toast_model(
                                    format!("Uploads: {} today, {} total", uploads.0, uploads.1),
                                    "info",
                                    3000,
                                ));
                            }
                        });
                    }
                    Err(e) => {
                        // Draft and attachment are already restored by send_message on failure
                        let snapshot = app.snapshot().await;
                        update_ui(&weak, move |window| {
                            window.set_isLoading(false);
                            window.set_toasts(toast_model(format!("Error: {}", e), "error", 4000));
                            window.set_inputText(snapshot.input_text.into());
                            window.set_attachmentName(snapshot.attachment_name.into());
                            window.set_attachmentType(snapshot.attachment_type.into());
                            window.set_hasAttachment(snapshot.has_attachment);
                        });
                    }
                }
            });
        });
    }

    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_uploadImage(move || {
            let app = app.clone();
            let weak = weak.clone();
            tokio::spawn(async move {
                let dialog = rfd::AsyncFileDialog::new()
                    .add_filter("Images", &["jpg", "jpeg", "png", "webp"]);
                if let Some(file) = dialog.pick_file().await {
                    match app.upload_image(file.path().to_path_buf()).await {
                        Ok((name, mime)) => {
                            update_ui(&weak, move |window| {
                                window.set_attachmentName(name.into());
                                window.set_attachmentType(mime.into());
                                window.set_hasAttachment(true);
                            });
                        }
                        Err(e) => update_ui(&weak, move |window| {
                            window.set_toasts(toast_model(
                                format!("Upload error: {}", e),
                                "error",
                                4000,
                            ));
                        }),
                    }
                }
            });
        });
    }

    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_removeAttachment(move || {
            let app = app.clone();
            let weak = weak.clone();
            tokio::spawn(async move {
                app.remove_attachment().await;
                update_ui(&weak, move |window| {
                    window.set_attachmentName("".into());
                    window.set_attachmentType("".into());
                    window.set_hasAttachment(false);
                });
            });
        });
    }
}
