use crate::app::App;
use crate::support::{conversations_model, messages_model, toast_model, update_ui};
use crate::MainWindow;
use slint::Weak;
use std::sync::Arc;

/// Select a conversation, refresh its messages, and reset the composer state.
async fn select_and_show(app: &App, weak: &Weak<MainWindow>, conv_id: String) {
    if let Err(e) = app.select_conversation(conv_id.clone()).await {
        update_ui(weak, move |window| {
            window.set_toasts(toast_model(
                format!("Failed to load conversation: {}", e),
                "error",
                4000,
            ));
        });
        return;
    }
    let snapshot = app.snapshot().await;
    update_ui(weak, move |window| {
        window.set_activeConversationId(conv_id.into());
        window.set_messages(messages_model(snapshot.messages));
        window.set_inputText("".into());
        window.set_attachmentName("".into());
        window.set_attachmentType("".into());
        window.set_hasAttachment(false);
    });
}

pub(crate) fn register(window: &MainWindow, app: &Arc<App>, weak: &Weak<MainWindow>) {
    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_newConversation(move || {
            let app = app.clone();
            let weak = weak.clone();
            tokio::spawn(async move {
                match app.new_conversation().await {
                    Ok(conv_id) => {
                        update_ui(&weak, move |window| {
                            window.set_activeConversationId(conv_id.into());
                            window.set_messages(messages_model(vec![]));
                            window.set_inputText("".into());
                            window.set_attachmentName("".into());
                            window.set_attachmentType("".into());
                            window.set_hasAttachment(false);
                        });
                        if let Ok(conversations) = app.load_conversations().await {
                            update_ui(&weak, move |window| {
                                window.set_conversations(conversations_model(conversations));
                            });
                        }
                    }
                    Err(e) => update_ui(&weak, move |window| {
                        window.set_toasts(toast_model(
                            format!("Failed to create conversation: {}", e),
                            "error",
                            4000,
                        ));
                    }),
                }
            });
        });
    }

    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_selectConversation(move |conversation_id| {
            let app = app.clone();
            let weak = weak.clone();
            let conv_id = conversation_id.to_string();
            tokio::spawn(async move {
                select_and_show(&app, &weak, conv_id).await;
            });
        });
    }

    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_loadConversation(move |conversation_id| {
            let app = app.clone();
            let weak = weak.clone();
            let conv_id = conversation_id.to_string();
            tokio::spawn(async move {
                select_and_show(&app, &weak, conv_id).await;
            });
        });
    }

    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_renameConversation(move |conversation_id, title| {
            let app = app.clone();
            let weak = weak.clone();
            let conv_id = conversation_id.to_string();
            let new_title = title.to_string();
            tokio::spawn(async move {
                if let Err(e) = app.rename_conversation(conv_id, new_title).await {
                    update_ui(&weak, move |window| {
                        window.set_toasts(toast_model(
                            format!("Failed to rename: {}", e),
                            "error",
                            4000,
                        ));
                    });
                } else if let Ok(conversations) = app.load_conversations().await {
                    update_ui(&weak, move |window| {
                        window.set_conversations(conversations_model(conversations));
                    });
                }
            });
        });
    }

    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_togglePin(move |conversation_id| {
            let app = app.clone();
            let weak = weak.clone();
            let conv_id = conversation_id.to_string();
            tokio::spawn(async move {
                if let Err(e) = app.toggle_pin(conv_id).await {
                    update_ui(&weak, move |window| {
                        window.set_toasts(toast_model(
                            format!("Failed to toggle pin: {}", e),
                            "error",
                            4000,
                        ));
                    });
                } else if let Ok(conversations) = app.load_conversations().await {
                    update_ui(&weak, move |window| {
                        window.set_conversations(conversations_model(conversations));
                    });
                }
            });
        });
    }

    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_deleteConversation(move |conversation_id| {
            let app = app.clone();
            let weak = weak.clone();
            let conv_id = conversation_id.to_string();
            tokio::spawn(async move {
                if let Err(e) = app.delete_conversation(conv_id).await {
                    update_ui(&weak, move |window| {
                        window.set_toasts(toast_model(
                            format!("Failed to delete: {}", e),
                            "error",
                            4000,
                        ));
                    });
                } else if let Ok(conversations) = app.load_conversations().await {
                    update_ui(&weak, move |window| {
                        window.set_conversations(conversations_model(conversations));
                    });
                }
            });
        });
    }

    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_loadConversations(move || {
            let app = app.clone();
            let weak = weak.clone();
            tokio::spawn(async move {
                match app.load_conversations().await {
                    Ok(conversations) => update_ui(&weak, move |window| {
                        window.set_conversations(conversations_model(conversations));
                    }),
                    Err(e) => update_ui(&weak, move |window| {
                        window.set_toasts(toast_model(
                            format!("Failed to load conversations: {}", e),
                            "error",
                            4000,
                        ));
                    }),
                }
            });
        });
    }

    {
        let app = app.clone();
        window.on_searchConversations(move |text| {
            let app = app.clone();
            let query = text.to_string();
            // Local search handled by UI filtering
            tokio::spawn(async move {
                app.search_conversations(query).await;
            });
        });
    }
}
