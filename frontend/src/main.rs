#![allow(warnings)]

use std::sync::Arc;
use tokio::sync::Mutex;

slint::include_modules!();

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct AuthResponse {
    token: String,
    user_id: String,
    is_premium: bool,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct UserStatusResponse {
    is_premium: bool,
    daily_uploads: i32,
    daily_upload_limit: i32,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct ChatResponse {
    response: String,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct ErrorResponse {
    error: String,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct CheckoutResponse {
    checkout_url: String,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct MigrateGuestHistoryResponse {
    migrated: usize,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct MigrateGuestHistoryRequest {
    messages: Vec<GuestMessage>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct GuestMessage {
    role: String,
    content: String,
}

struct AppState {
    client: reqwest::Client,
    api_url: String,
    token: String,
    chat_messages: Vec<GuestMessage>,
    guest_message_count: i32,
    chat_display: String,
    is_dark_mode: bool,
    current_view: String,
}

impl AppState {
    fn new() -> Self {
        Self {
            client: reqwest::Client::new(),
            api_url: "http://localhost:8080".to_string(),
            token: String::new(),
            chat_messages: Vec::new(),
            guest_message_count: 0,
            chat_display: "Welcome, Guest! How can I help you today?\n".to_string(),
            is_dark_mode: false,
            current_view: "login".to_string(),
        }
    }

    async fn login(&mut self, email: String, password: String) -> Result<AuthResponse, String> {
        let resp = self.client
            .post(&format!("{}/api/auth/login", self.api_url))
            .json(&serde_json::json!({"email": email, "password": password}))
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if resp.status() == 200 {
            let body: AuthResponse = resp.json().await.map_err(|e| e.to_string())?;
            self.token = body.token.clone();
            Ok(body)
        } else {
            Err("Login failed".to_string())
        }
    }

    async fn register(&mut self, email: String, password: String) -> Result<AuthResponse, String> {
        let resp = self.client
            .post(&format!("{}/api/auth/register", self.api_url))
            .json(&serde_json::json!({"email": email, "password": password}))
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if resp.status() == 200 {
            let body: AuthResponse = resp.json().await.map_err(|e| e.to_string())?;
            self.token = body.token.clone();
            Ok(body)
        } else {
            Err("Registration failed".to_string())
        }
    }

    async fn send_message(&mut self, text: String, image_path: String) -> Result<String, String> {
        let mut form = reqwest::multipart::Form::new()
            .text("text", text);

        if !image_path.is_empty() {
            if let Ok(data) = tokio::fs::read(&image_path).await {
                let part = reqwest::multipart::Part::bytes(data)
                    .file_name("image.jpg");
                form = form.part("image", part);
            }
        }

        let token = self.token.clone();
        let resp = self.client
            .post(&format!("{}/api/chat", self.api_url))
            .header("Authorization", format!("Bearer {}", token))
            .multipart(form)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if resp.status() == 200 {
            let body: ChatResponse = resp.json().await.map_err(|e| e.to_string())?;
            Ok(body.response)
        } else if resp.status() == 429 {
            let body: ErrorResponse = resp.json().await.unwrap_or(ErrorResponse { error: "Limit reached".into() });
            Err(body.error)
        } else {
            Err("Chat failed".to_string())
        }
    }

    async fn fetch_status(&mut self) -> Result<UserStatusResponse, String> {
        let token = self.token.clone();
        let resp = self.client
            .get(&format!("{}/api/user/status", self.api_url))
            .header("Authorization", format!("Bearer {}", token))
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if resp.status() == 200 {
            resp.json::<UserStatusResponse>().await.map_err(|e| e.to_string())
        } else {
            Err("Status fetch failed".to_string())
        }
    }

    async fn initialize_payment(&mut self) -> Result<String, String> {
        let token = self.token.clone();
        let resp = self.client
            .post(&format!("{}/api/initialize-payment", self.api_url))
            .header("Authorization", format!("Bearer {}", token))
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if resp.status() == 200 {
            let body: CheckoutResponse = resp.json().await.map_err(|e| e.to_string())?;
            Ok(body.checkout_url)
        } else {
            Err("Payment init failed".to_string())
        }
    }

    fn add_guest_message(&mut self, role: String, content: String) -> i32 {
        if role == "user" {
            self.guest_message_count += 1;
        }
        self.chat_messages.push(GuestMessage { role, content });
        self.guest_message_count
    }

    fn get_guest_messages(&self) -> Vec<GuestMessage> {
        self.chat_messages.clone()
    }

    fn get_guest_count(&self) -> i32 {
        self.guest_message_count
    }

    fn clear_guest_messages(&mut self) {
        self.chat_messages.clear();
        self.guest_message_count = 0;
    }

    async fn migrate_guest_history(&mut self) -> Result<MigrateGuestHistoryResponse, String> {
        let messages = self.get_guest_messages();
        let token = self.token.clone();

        let resp = self.client
            .post(&format!("{}/api/migrate-guest-history", self.api_url))
            .header("Authorization", format!("Bearer {}", token))
            .json(&MigrateGuestHistoryRequest { messages })
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if resp.status() == 200 {
            let body: MigrateGuestHistoryResponse = resp.json().await.map_err(|e| e.to_string())?;
            self.clear_guest_messages();
            Ok(body)
        } else {
            Err("Guest migration failed".to_string())
        }
    }
}

fn main() {
    let window = MainWindow::new().unwrap();
    let state = Arc::new(Mutex::new(AppState::new()));

    // Login callback
    {
        let state = state.clone();
        window.on_login(move |email: slint::SharedString, password: slint::SharedString| -> slint::SharedString {
            let state = state.clone();
            let rt = tokio::runtime::Runtime::new().unwrap();
            let result = rt.block_on(async {
                let mut state = state.lock().await;
                state.login(email.to_string(), password.to_string()).await
            });
            match result {
                Ok(auth) => {
                    eprintln!("Login successful: premium={}", auth.is_premium);
                    let _ = rt.block_on(async {
                        let mut state = state.lock().await;
                        state.migrate_guest_history().await.ok();
                        state.fetch_status().await.ok();
                    });
                    "true".into()
                }
                Err(e) => {
                    eprintln!("Login error: {}", e);
                    "false".into()
                }
            }
        });
    }

    // Register callback
    {
        let state = state.clone();
        window.on_register(move |email: slint::SharedString, password: slint::SharedString| -> slint::SharedString {
            let state = state.clone();
            let rt = tokio::runtime::Runtime::new().unwrap();
            let result = rt.block_on(async {
                let mut state = state.lock().await;
                state.register(email.to_string(), password.to_string()).await
            });
            match result {
                Ok(auth) => {
                    eprintln!("Registration successful: premium={}", auth.is_premium);
                    let _ = rt.block_on(async {
                        let mut state = state.lock().await;
                        state.fetch_status().await.ok();
                    });
                    "true".into()
                }
                Err(e) => {
                    eprintln!("Registration error: {}", e);
                    "false".into()
                }
            }
        });
    }

    // Send message callback
    {
        let state = state.clone();
        window.on_sendMessage(move |text: slint::SharedString, image_path: slint::SharedString| -> slint::SharedString {
            let state = state.clone();
            let rt = tokio::runtime::Runtime::new().unwrap();
            let result = rt.block_on(async {
                let mut state = state.lock().await;

                let guest_count = state.get_guest_count();
                if guest_count >= 20 {
                    return "GUEST_LIMIT_REACHED".into();
                }

                let _ = state.add_guest_message("user".to_string(), text.to_string());

                match state.send_message(text.to_string(), image_path.to_string()).await {
                    Ok(response) => {
                        let _ = state.add_guest_message("assistant".to_string(), response.clone());
                        response.into()
                    }
                    Err(e) => {
                        eprintln!("Chat error: {}", e);
                        if e == "Limit reached" {
                            "DAILY_LIMIT_REACHED".into()
                        } else {
                            "ERROR".into()
                        }
                    }
                }
            });
            result
        });
    }

    // Initialize payment callback
    {
        let state = state.clone();
        window.on_initializePayment(move || -> slint::SharedString {
            let state = state.clone();
            let rt = tokio::runtime::Runtime::new().unwrap();
            let result = rt.block_on(async {
                let mut state = state.lock().await;
                state.initialize_payment().await
            });
            match result {
                Ok(url) => {
                    eprintln!("Checkout URL: {}", url);
                    let _ = opener::open(&url);
                    url.into()
                }
                Err(e) => {
                    eprintln!("Payment error: {}", e);
                    "".into()
                }
            }
        });
    }

    // Toggle theme callback
    {
        let state = state.clone();
        window.on_toggleTheme(move || -> slint::SharedString {
            let state = state.clone();
            let rt = tokio::runtime::Runtime::new().unwrap();
            let result = rt.block_on(async {
                let mut state = state.lock().await;
                state.is_dark_mode = !state.is_dark_mode;
                state.is_dark_mode
            });
            if result {
                "dark".into()
            } else {
                "light".into()
            }
        });
    }

    // Toggle auth view callback
    {
        let state = state.clone();
        window.on_toggleAuthView(move |view: slint::SharedString| -> slint::SharedString {
            let state = state.clone();
            let rt = tokio::runtime::Runtime::new().unwrap();
            let _ = rt.block_on(async {
                let mut state = state.lock().await;
                state.current_view = view.to_string();
            });
            view
        });
    }

    window.show().unwrap();

    slint::run_event_loop().unwrap();
}
