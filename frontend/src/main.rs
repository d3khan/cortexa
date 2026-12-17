use serde::{Deserialize, Serialize};
use slint::{ModelRc, VecModel, Weak};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Mutex;

slint::include_modules!();

const STATE_DIR: &str = ".cortexa";
const STATE_FILE: &str = "state.json";

#[derive(Clone, Debug, Serialize, Deserialize)]
struct StoredMessage {
    role: String,
    content: String,
}

impl StoredMessage {
    fn to_slint(&self) -> Message {
        Message {
            role: self.role.clone().into(),
            text: self.content.clone().into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct AppState {
    device_id: String,
    token: Option<String>,
    user_email: Option<String>,
    is_authenticated: bool,
    guest_token: Option<String>,
    guest_id: Option<String>,
    messages: Vec<StoredMessage>,
    guest_message_count: i32,
    is_dark_mode: bool,
    #[serde(skip)]
    pending_image_bytes: Option<Vec<u8>>,
    #[serde(skip)]
    pending_image_name: Option<String>,
}

impl AppState {
    fn state_dir() -> PathBuf {
        dirs::home_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join(STATE_DIR)
    }

    fn state_path() -> PathBuf {
        Self::state_dir().join(STATE_FILE)
    }

    fn load() -> Self {
        if let Ok(data) = std::fs::read_to_string(Self::state_path()) {
            if let Ok(state) = serde_json::from_str::<AppState>(&data) {
                return state;
            }
        }
        Self {
            device_id: uuid::Uuid::new_v4().to_string(),
            token: None,
            user_email: None,
            is_authenticated: false,
            guest_token: None,
            guest_id: None,
            messages: vec![],
            guest_message_count: 0,
            is_dark_mode: false,
            pending_image_bytes: None,
            pending_image_name: None,
        }
    }

    fn save(&self) {
        if let Err(e) = std::fs::create_dir_all(Self::state_dir()) {
            tracing::warn!("failed to create state dir: {}", e);
            return;
        }
        match serde_json::to_string_pretty(self) {
            Ok(json) => {
                if let Err(e) = std::fs::write(Self::state_path(), json) {
                    tracing::warn!("failed to save state: {}", e);
                }
            }
            Err(e) => tracing::warn!("failed to serialize state: {}", e),
        }
    }
}

#[derive(Clone, Default)]
struct AppSnapshot {
    token: String,
    user_email: String,
    is_authenticated: bool,
    messages: Vec<Message>,
    guest_message_count: i32,
    is_dark_mode: bool,
    pending_image_name: Option<String>,
    guest_id: Option<String>,
}

struct App {
    client: reqwest::Client,
    api_url: String,
    state: Mutex<AppState>,
}

impl App {
    fn new() -> Self {
        Self {
            client: reqwest::Client::new(),
            api_url: std::env::var("CORTEXA_API_URL").unwrap_or_else(|_| "http://localhost:8080".to_string()),
            state: Mutex::new(AppState::load()),
        }
    }

    async fn snapshot(&self) -> AppSnapshot {
        let state = self.state.lock().await;
        AppSnapshot {
            token: state.token.clone().or_else(|| state.guest_token.clone()).unwrap_or_default(),
            user_email: state.user_email.clone().unwrap_or_default(),
            is_authenticated: state.is_authenticated,
            messages: state.messages.iter().map(StoredMessage::to_slint).collect(),
            guest_message_count: state.guest_message_count,
            is_dark_mode: state.is_dark_mode,
            pending_image_name: state.pending_image_name.clone(),
            guest_id: state.guest_id.clone(),
        }
    }

    async fn ensure_guest_session(&self) -> Result<String, String> {
        if let Some(token) = self.state.lock().await.guest_token.clone() {
            return Ok(token);
        }
        let device_id = self.state.lock().await.device_id.clone();
        let resp = self
            .client
            .post(format!("{}/api/guest/session", self.api_url))
            .json(&serde_json::json!({ "device_id": device_id }))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| e.to_string())?;
        if status != 200 {
            return Err(api_error(status, &text));
        }
        let body: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let token = body["token"].as_str().unwrap_or_default().to_string();
        let guest_id = body["guest_id"].as_str().unwrap_or_default().to_string();
        if token.is_empty() {
            return Err("Backend returned an empty guest token".to_string());
        }
        let mut state = self.state.lock().await;
        state.guest_token = Some(token.clone());
        state.guest_id = (!guest_id.is_empty()).then_some(guest_id);
        state.save();
        Ok(token)
    }

    async fn login(&self, email: String, password: String) -> Result<String, String> {
        let resp = self
            .client
            .post(format!("{}/api/auth/login", self.api_url))
            .json(&serde_json::json!({ "email": email, "password": password }))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| e.to_string())?;
        if status != 200 {
            return Err(api_error(status, &text));
        }
        let body: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let token = body["token"].as_str().unwrap_or_default().to_string();
        let username = body["username"].as_str().unwrap_or("user").to_string();
        let mut state = self.state.lock().await;
        state.token = Some(token);
        state.user_email = Some(username.clone());
        state.is_authenticated = true;
        state.guest_limit_reset();
        state.save();
        Ok(welcome_message(&username))
    }

    async fn register(&self, email: String, username: String, password: String) -> Result<String, String> {
        let (guest_id, messages) = {
            let state = self.state.lock().await;
            (state.guest_id.clone(), state.messages.clone())
        };
        let mut request = serde_json::json!({
            "email": email,
            "username": username,
            "password": password,
        });
        if let Some(guest_id) = guest_id {
            request["guest_id"] = serde_json::Value::String(guest_id);
        }
        if !messages.is_empty() {
            request["messages"] = serde_json::to_value(&messages).map_err(|e| e.to_string())?;
        }

        let resp = self
            .client
            .post(format!("{}/api/auth/register", self.api_url))
            .json(&request)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| e.to_string())?;
        if status != 200 {
            return Err(api_error(status, &text));
        }
        let body: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let token = body["token"].as_str().unwrap_or_default().to_string();
        let username = body["username"].as_str().unwrap_or("user").to_string();
        let mut state = self.state.lock().await;
        state.token = Some(token);
        state.user_email = Some(username.clone());
        state.is_authenticated = true;
        state.guest_token = None;
        state.guest_id = None;
        state.guest_limit_reset();
        state.save();
        Ok(welcome_message(&username))
    }

    async fn send_message(&self, text: String) -> Result<(), String> {
        let token = {
            let state = self.state.lock().await;
            state.token.clone().or_else(|| state.guest_token.clone())
        };
        let Some(token) = token else {
            return Err("Please sign in or wait for your guest session to be ready.".to_string());
        };
        let pending_image = self.state.lock().await.pending_image_bytes.clone();
        let mut form = reqwest::multipart::Form::new().text("text", text.clone());
        if let Some(bytes) = pending_image {
            let part = reqwest::multipart::Part::bytes(bytes)
                .file_name("image.jpg")
                .mime_str("image/jpeg")
                .expect("image/jpeg is a valid MIME type");
            form = form.part("image", part);
        }

        let resp = self
            .client
            .post(format!("{}/api/chat", self.api_url))
            .bearer_auth(token)
            .multipart(form)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = resp.status();
        let body_text = resp.text().await.map_err(|e| e.to_string())?;
        if status != 200 {
            return Err(api_error(status, &body_text));
        }
        let body: serde_json::Value = serde_json::from_str(&body_text).map_err(|e| e.to_string())?;
        let response = body["response"].as_str().unwrap_or_default().to_string();
        let guest_count = body["guest_count"].as_i64().unwrap_or(0) as i32;

        let mut state = self.state.lock().await;
        state.messages.push(StoredMessage { role: "user".to_string(), content: text });
        state.messages.push(StoredMessage { role: "assistant".to_string(), content: response });
        if state.token.is_none() {
            state.guest_message_count = guest_count;
        }
        state.pending_image_bytes = None;
        state.pending_image_name = None;
        state.save();
        Ok(())
    }

    async fn upload_image(&self, path: PathBuf) -> Result<String, String> {
        if self.state.lock().await.token.is_none() {
            return Err("Sign in to upload images".to_string());
        }
        let bytes = tokio::fs::read(&path).await.map_err(|e| e.to_string())?;
        if bytes.len() > 5 * 1024 * 1024 {
            return Err("Image must be 5MB or smaller".to_string());
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        let mut state = self.state.lock().await;
        state.pending_image_bytes = Some(bytes);
        state.pending_image_name = Some(name.clone());
        Ok(name)
    }

    async fn initialize_payment(&self) -> Result<String, String> {
        let token = self.state.lock().await.token.clone();
        let Some(token) = token else {
            return Err("Sign in to upgrade to Premium".to_string());
        };
        let resp = self
            .client
            .post(format!("{}/api/initialize-payment", self.api_url))
            .bearer_auth(token)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| e.to_string())?;
        if status != 200 {
            return Err(api_error(status, &text));
        }
        let body: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(body["checkout_url"].as_str().unwrap_or_default().to_string())
    }

    async fn toggle_theme(&self) -> bool {
        let mut state = self.state.lock().await;
        state.is_dark_mode = !state.is_dark_mode;
        state.save();
        state.is_dark_mode
    }
}

impl AppState {
    fn guest_limit_reset(&mut self) {
        self.messages.clear();
        self.guest_message_count = 0;
        self.pending_image_bytes = None;
        self.pending_image_name = None;
    }
}

fn api_error(status: reqwest::StatusCode, body: &str) -> String {
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(body) {
        if let Some(error) = value["error"].as_str() {
            return error.to_string();
        }
    }
    if body.trim().is_empty() {
        format!("Request failed with status {}", status)
    } else {
        format!("{} ({})", body.trim(), status)
    }
}

fn welcome_message(username: &str) -> String {
    let variants = [
        format!("Welcome back, {}! How can I help you today?", username),
        format!("Great to see you, {}! What would you like to explore?", username),
        format!("Hello {}! Ready when you are.", username),
    ];
    let index = username.bytes().map(|b| b as usize).sum::<usize>() % variants.len();
    variants[index].clone()
}

fn update_ui(weak: &Weak<MainWindow>, f: impl FnOnce(MainWindow) + Send + 'static) {
    let weak = weak.clone();
    if let Err(e) = weak.upgrade_in_event_loop(f) {
        tracing::warn!("failed to update Slint UI: {}", e);
    }
}

fn messages_model(messages: Vec<Message>) -> ModelRc<Message> {
    ModelRc::new(VecModel::from(messages))
}

fn main() {
    let runtime = tokio::runtime::Runtime::new().expect("failed to create Tokio runtime");
    let _runtime_guard = runtime.enter();

    let window = MainWindow::new().expect("failed to create Slint window");
    let app = Arc::new(App::new());
    let weak = window.as_weak();

    let snapshot = runtime.block_on(app.snapshot());
    window.set_token(snapshot.token.into());
    window.set_userEmail(if snapshot.is_authenticated && !snapshot.user_email.is_empty() {
        snapshot.user_email.into()
    } else {
        "Guest".into()
    });
    window.set_isAuthenticated(snapshot.is_authenticated);
    window.set_isDarkMode(snapshot.is_dark_mode);
    window.set_guestMessageCount(snapshot.guest_message_count);
    window.set_imageFilePath(snapshot.pending_image_name.unwrap_or_default().into());
    window.set_messages(messages_model(snapshot.messages));
    window.set_guestId(snapshot.guest_id.unwrap_or_default().into());

    // Ensure guest sessions are created once at startup.
    {
        let app = app.clone();
        let weak = weak.clone();
        tokio::spawn(async move {
            match app.ensure_guest_session().await {
                Ok(_) => {
                    let snapshot = app.snapshot().await;
                    update_ui(&weak, move |window| {
                        window.set_guestReady(true);
                        window.set_guestId(snapshot.guest_id.unwrap_or_default().into());
                        window.set_guestMessageCount(snapshot.guest_message_count);
                    });
                }
                Err(e) => update_ui(&weak, move |window| {
                    window.set_chatDisplay(format!("Guest session error: {}", e).into());
                }),
            }
        });
    }

    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_login(move |email, password| {
            let app = app.clone();
            let weak = weak.clone();
            tokio::spawn(async move {
                match app.login(email.to_string(), password.to_string()).await {
                    Ok(welcome) => {
                        let snapshot = app.snapshot().await;
                        update_ui(&weak, move |window| {
                            window.set_isAuthenticated(true);
                            window.set_showLogin(false);
                            window.set_userEmail(snapshot.user_email.into());
                            window.set_guestMessageCount(0);
                            window.set_guestLimitReached(false);
                            window.set_chatDisplay(welcome.clone().into());
                            window.set_messages(messages_model(vec![Message { role: "assistant".into(), text: welcome.into() }]));
                        });
                    }
                    Err(e) => update_ui(&weak, move |window| {
                        window.set_chatDisplay(format!("Login error: {}", e).into());
                    }),
                }
            });
        });
    }

    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_register(move |email, username, password| {
            let app = app.clone();
            let weak = weak.clone();
            tokio::spawn(async move {
                match app.register(email.to_string(), username.to_string(), password.to_string()).await {
                    Ok(welcome) => {
                        let snapshot = app.snapshot().await;
                        update_ui(&weak, move |window| {
                            window.set_isAuthenticated(true);
                            window.set_showLogin(false);
                            window.set_userEmail(snapshot.user_email.into());
                            window.set_guestMessageCount(0);
                            window.set_guestLimitReached(false);
                            window.set_chatDisplay(welcome.clone().into());
                            window.set_messages(messages_model(vec![Message { role: "assistant".into(), text: welcome.into() }]));
                        });
                    }
                    Err(e) => update_ui(&weak, move |window| {
                        window.set_chatDisplay(format!("Registration error: {}", e).into());
                    }),
                }
            });
        });
    }

    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_sendMessage(move |text, _image_path| {
            let app = app.clone();
            let weak = weak.clone();
            update_ui(&weak, |window| window.set_isLoading(true));
            tokio::spawn(async move {
                let result = app.send_message(text.to_string()).await;
                let snapshot = app.snapshot().await;
                update_ui(&weak, move |window| {
                    window.set_isLoading(false);
                    match result {
                        Ok(()) => {
                            window.set_messages(messages_model(snapshot.messages));
                            window.set_guestMessageCount(snapshot.guest_message_count);
                            window.set_inputText("".into());
                            window.set_imageFilePath("".into());
                            if snapshot.guest_message_count >= 20 && !snapshot.is_authenticated {
                                window.set_guestLimitReached(true);
                            }
                        }
                        Err(e) => window.set_chatDisplay(format!("Error: {}", e).into()),
                    }
                });
            });
        });
    }

    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_initializePayment(move || {
            let app = app.clone();
            let weak = weak.clone();
            tokio::spawn(async move {
                match app.initialize_payment().await {
                    Ok(url) => {
                        if let Err(e) = opener::open(&url) {
                            tracing::warn!("failed to open checkout URL: {}", e);
                        }
                    }
                    Err(e) => update_ui(&weak, move |window| {
                        window.set_chatDisplay(format!("Payment error: {}", e).into());
                    }),
                }
            });
        });
    }

    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_toggleTheme(move || {
            let app = app.clone();
            let weak = weak.clone();
            tokio::spawn(async move {
                let is_dark = app.toggle_theme().await;
                update_ui(&weak, move |window| window.set_isDarkMode(is_dark));
            });
        });
    }

    {
        let weak = weak.clone();
        window.on_toggleAuthView(move |view| {
            update_ui(&weak, move |window| window.set_currentView(view));
        });
    }

    {
        let app = app.clone();
        let weak = weak.clone();
        window.on_uploadImage(move || {
            let app = app.clone();
            let weak = weak.clone();
            tokio::spawn(async move {
                let dialog = rfd::AsyncFileDialog::new().add_filter("Images", &["jpg", "jpeg", "png", "webp"]);
                if let Some(path) = dialog.pick_file().await {
                    match app.upload_image(path.path().to_path_buf()).await {
                        Ok(name) => update_ui(&weak, move |window| window.set_imageFilePath(name.into())),
                        Err(e) => update_ui(&weak, move |window| window.set_imageFilePath(format!("Error: {}", e).into())),
                    }
                }
            });
        });
    }

    window.show().expect("failed to show Slint window");
    slint::run_event_loop().expect("Slint event loop failed");
}
