use crate::app_state::AppState;
use crate::auth::create_admin_token;
use crate::db::queries::{
    admin_drilldown, delete_user_data, get_admin_stats, get_admin_user_detail, search_admin_events,
    search_admin_users,
};
use crate::handlers::admin::AdminEventsQuery;
use crate::handlers::{allow_ip, error, ip_key, ApiError};
use crate::models::{AdminEventRow, AdminStatsResponse, AdminUserDetailResponse, AdminUserRow};
use axum::extract::{ConnectInfo, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::{Form, Json};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use chrono::{DateTime, Utc};
use maud::{html, Markup, DOCTYPE};
use serde::Deserialize;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

const STYLE: &str = r#"
:root{color-scheme:dark;--bg:#0D0D0D;--surface:#171717;--card:#1F1F1F;--input:#2A2A2A;--border:#3A3A3A;--text:#ECECEC;--dim:#9B9B9B;--accent:#C5A059;--accent-text:#1A1A1A;--danger:#E5484D}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--text);font:15px/1.55 system-ui,-apple-system,'Segoe UI',sans-serif}
a{color:var(--accent);text-decoration:none}
a:hover{text-decoration:underline}
.top{display:flex;align-items:center;justify-content:space-between;padding:14px 28px;background:var(--surface);border-bottom:1px solid var(--border);position:sticky;top:0;z-index:5}
.brand{font-size:18px;font-weight:700;color:var(--accent);letter-spacing:.02em}
nav{display:flex;gap:6px}
nav a{color:var(--dim);padding:8px 14px;border-radius:8px;font-weight:600}
nav a:hover{color:var(--text);background:var(--card);text-decoration:none}
nav a.active{color:var(--accent-text);background:var(--accent)}
.wrap{max-width:1280px;margin:0 auto;padding:28px}
h1{font-size:26px;margin:0 0 6px}
h2{font-size:18px;margin:0}
.sub{color:var(--dim);margin:0 0 22px}
.cards{display:grid;grid-template-columns:repeat(auto-fit,minmax(200px,1fr));gap:14px;margin-bottom:26px}
a.card{display:block;background:var(--card);border:1px solid var(--border);border-radius:12px;padding:18px;color:var(--text);transition:border-color .15s,transform .15s}
a.card:hover{border-color:var(--accent);text-decoration:none;transform:translateY(-1px)}
a.card:focus-visible{outline:2px solid var(--accent);outline-offset:2px}
.card .label{display:block;color:var(--dim);font-size:13px;font-weight:600;text-transform:uppercase;letter-spacing:.05em}
.card b{display:block;color:var(--accent);font-size:28px;margin-top:8px}
.panel{background:var(--card);border:1px solid var(--border);border-radius:12px;padding:20px;margin-top:18px}
input,select{background:var(--input);color:var(--text);border:1px solid var(--border);border-radius:8px;padding:10px 12px;font:inherit}
input:focus,select:focus{outline:2px solid var(--accent);outline-offset:1px}
button,.btn{display:inline-block;background:var(--accent);color:var(--accent-text);border:0;border-radius:8px;padding:10px 16px;font:inherit;font-weight:600;cursor:pointer}
button:hover,.btn:hover{filter:brightness(1.08);text-decoration:none}
button.ghost{background:transparent;color:var(--dim);border:1px solid var(--border)}
button.danger{background:var(--danger);color:#fff}
table{width:100%;border-collapse:collapse;margin-top:14px}
th,td{text-align:left;padding:12px 10px;border-bottom:1px solid var(--border);vertical-align:top}
th{color:var(--accent);font-size:12px;text-transform:uppercase;letter-spacing:.05em;white-space:nowrap}
tbody tr{cursor:pointer}
tbody tr:hover td{background:#242424}
tbody tr:focus-visible{outline:2px solid var(--accent);outline-offset:-2px}
.badge{display:inline-block;padding:2px 10px;border-radius:12px;font-size:12px;font-weight:600}
.yes{background:#2E442E;color:#A5D6A7}
.no{background:#333;color:var(--dim)}
.row{display:flex;gap:12px;flex-wrap:wrap;align-items:center}
.login-shell{min-height:100vh;display:grid;place-items:center;padding:24px}
.login{width:100%;max-width:400px;background:var(--card);padding:32px;border-radius:14px;border:1px solid var(--border)}
.login h1{font-size:22px;margin-bottom:4px}
.login label{display:block;color:var(--dim);font-size:13px;font-weight:600;margin:14px 0 6px}
.login input{width:100%}
.login button{width:100%;margin-top:20px}
.error{color:#EF9A9A;margin:10px 0}
.notice{color:#A5D6A7;background:#22301F;border:1px solid #35502F;border-radius:8px;padding:10px 14px;margin:12px 0}
.muted{color:var(--dim)}
.empty{color:var(--dim);padding:18px 4px;text-align:center}
code{color:var(--accent);word-break:break-all}
details{margin-top:8px}
summary{cursor:pointer;color:var(--dim)}
.msg{padding:10px 12px;border-radius:10px;margin-top:8px;max-width:820px}
.msg.user{background:#2F2F2F}
.msg.assistant{background:var(--surface);border:1px solid var(--border)}
.msg .who{font-size:12px;font-weight:700;color:var(--accent);text-transform:uppercase;letter-spacing:.04em}
.pager{display:flex;gap:10px;align-items:center;margin-top:16px}
.kv{display:grid;grid-template-columns:repeat(auto-fit,minmax(240px,1fr));gap:12px;margin-top:10px}
.kv div{background:var(--surface);border:1px solid var(--border);border-radius:10px;padding:12px 14px}
.kv .k{display:block;color:var(--dim);font-size:12px;text-transform:uppercase;letter-spacing:.04em;font-weight:600}
.confirm-box{border:1px solid var(--danger);border-radius:10px;padding:16px;margin-top:12px}
"#;

fn layout(title: &str, content: Markup, active: &str) -> Markup {
    html! {
        (DOCTYPE)
        html {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width,initial-scale=1";
                title { (title) " · Cortexa Admin" }
                style { (STYLE) }
            }
            body {
                header class="top" {
                    a class="brand" href="/admin" { "Cortexa Admin" }
                    nav {
                        a class=(if active == "dashboard" { "active" } else { "" }) href="/admin" { "Dashboard" }
                        a class=(if active == "events" { "active" } else { "" }) href="/admin/events" { "Events" }
                    }
                }
                main class="wrap" { (content) }
            }
        }
    }
}

fn login_page(message: Option<&str>) -> Markup {
    html! {
        (DOCTYPE)
        html {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width,initial-scale=1";
                title { "Admin Sign In · Cortexa Admin" }
                style { (STYLE) }
            }
            body {
                div class="login-shell" {
                    section class="login" {
                        h1 { "Cortexa Admin" }
                        p class="muted" { "Sign in to manage users and usage." }
                        @if let Some(message) = message { p class="error" { (message) } }
                        form method="post" action="/admin/login" {
                            label for="username" { "Username" }
                            input id="username" name="username" autocomplete="username" required;
                            label for="password" { "Password" }
                            input id="password" name="password" type="password" autocomplete="current-password" required;
                            button type="submit" { "Sign In" }
                        }
                    }
                }
            }
        }
    }
}

pub async fn admin_login_get() -> Html<String> {
    Html(login_page(None).into_string())
}

#[derive(Deserialize)]
pub struct AdminLoginForm {
    username: String,
    password: String,
}

pub async fn admin_login_post(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    jar: CookieJar,
    Form(form): Form<AdminLoginForm>,
) -> Response {
    let key = ip_key(&headers, &ConnectInfo(addr));
    if let Err((status, Json(body))) =
        allow_ip(&state, &key, 5, Duration::from_secs(60), "admin_login")
    {
        return (
            status,
            Html(
                html! {
                    (DOCTYPE)
                    html { body { div class="login-shell" { section class="login" { p class="error" { (body.error) } a href="/admin/login" { "Back to sign in" } } } } }
                }
                .into_string(),
            ),
        )
            .into_response();
    }

    let expected_user = std::env::var("ADMIN_USERNAME").unwrap_or_else(|_| "admin".to_string());
    let expected_pass = std::env::var("ADMIN_PASSWORD").unwrap_or_default();
    if form.username != expected_user || form.password != expected_pass {
        return (
            StatusCode::UNAUTHORIZED,
            Html(login_page(Some("Invalid username or password")).into_string()),
        )
            .into_response();
    }

    let token = match create_admin_token(&expected_user, &state.jwt_secret) {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("Admin token creation failed: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Html(login_page(Some("Could not create session")).into_string()),
            )
                .into_response();
        }
    };
    let cookie = Cookie::build(("cortexa_admin", token))
        .path("/")
        .http_only(true)
        .same_site(SameSite::Lax)
        .secure(false)
        .build();
    (jar.add(cookie), Redirect::to("/admin")).into_response()
}

pub async fn dashboard(
    State(state): State<Arc<AppState>>,
    Query(query): Query<DashboardQuery>,
) -> Result<Html<String>, ApiError> {
    let stats = get_admin_stats(&state.pool).await.map_err(|e| {
        tracing::error!("Dashboard stats error: {}", e);
        error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to load dashboard",
        )
    })?;
    let search = query.search.clone().unwrap_or_default();
    let users = search_admin_users(&state.pool, &search, 25, 0)
        .await
        .map_err(|e| {
            tracing::error!("Dashboard users error: {}", e);
            error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to load users")
        })?;
    Ok(Html(
        dashboard_page(&stats, &users, query.search.as_deref().unwrap_or("")).into_string(),
    ))
}

#[derive(Deserialize)]
pub struct DashboardQuery {
    pub search: Option<String>,
}

fn stat_card(metric: &str, label: &str, value: i64) -> Markup {
    html! {
        a class="card" href={(format!("/admin/stats/{}", metric))} {
            span class="label" { (label) }
            b { (value) }
        }
    }
}

fn dashboard_page(stats: &AdminStatsResponse, users: &[AdminUserRow], search: &str) -> Markup {
    html! {
        h1 { "Overview" }
        p class="sub" { "Platform usage at a glance. Select a card to see exactly which records contribute to each number." }
        section class="cards" {
            (stat_card("total-users", "Total users", stats.total_users))
            (stat_card("total-premium", "Premium users", stats.total_premium))
            (stat_card("messages-today", "Messages today", stats.messages_today))
            (stat_card("total-messages", "Total messages", stats.total_messages))
            (stat_card("uploads-today", "Uploads today", stats.uploads_today))
            (stat_card("total-uploads", "Total uploads", stats.total_uploads))
            (stat_card("active-guests", "Active guests", stats.active_guest_sessions))
            (stat_card("events-today", "Events today", stats.events_today))
        }
        section class="panel" {
            div class="row" style="justify-content:space-between" {
                div {
                    h2 { "Users" }
                    p class="sub" style="margin:4px 0 0" { "Daily upload counters reset at midnight UTC." }
                }
                form class="row" method="get" action="/admin" {
                    input id="user-search" name="search" type="search" placeholder="Search email or username…" value=(search);
                    button type="submit" { "Search" }
                }
            }
            table {
                thead { tr {
                    th { "Email address" }
                    th { "Username" }
                    th { "Subscription plan" }
                    th { "Image uploads today" }
                    th { "Image uploads (lifetime)" }
                    th { "Last active (UTC)" }
                    th { "Registered (UTC)" }
                } }
                tbody id="users-body" {
                    @if users.is_empty() {
                        tr { td colspan="7" class="empty" { "No users found." } }
                    }
                    @for user in users { (user_row(user)) }
                }
            }
        }
        script { (ROW_JS) }
    }
}

fn user_row(user: &AdminUserRow) -> Markup {
    html! {
        tr tabindex="0" data-href={(format!("/admin/users/{}", user.id))} {
            td { (user.email) }
            td { (user.username) }
            td { @if user.is_premium { span class="badge yes" { "Premium" } } @else { span class="badge no" { "Free" } } }
            td { (user.daily_uploads) }
            td { (user.total_uploads) }
            td { (format_date(user.last_active)) }
            td { (format_date(user.created_at)) }
        }
    }
}

const ROW_JS: &str = r#"
document.querySelectorAll('tbody tr[data-href]').forEach(function(row){
  row.addEventListener('click', function(){ window.location.href = row.dataset.href; });
  row.addEventListener('keydown', function(e){
    if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); window.location.href = row.dataset.href; }
  });
});
"#;

pub async fn user_detail(
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<Uuid>,
) -> Result<Html<String>, ApiError> {
    let detail = get_admin_user_detail(&state.pool, user_id)
        .await
        .map_err(|e| {
            tracing::error!("User detail error: {}", e);
            error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to load user")
        })?;
    let Some(detail) = detail else {
        return Err(error(StatusCode::NOT_FOUND, "User not found"));
    };
    Ok(Html(user_detail_page(&detail).into_string()))
}

fn format_messages(conversations: &[crate::models::AdminConversation]) -> Markup {
    html! {
        @for conversation in conversations {
            div class="panel" style="margin-top:12px" {
                div class="row" style="justify-content:space-between" {
                    h2 { (conversation.title) }
                    span class="muted" {
                        @if conversation.is_pinned { "Pinned · " }
                        (format_date(Some(conversation.updated_at)))
                    }
                }
                @for message in conversation_messages(&conversation.messages) {
                    div class=(if message.role == "user" { "msg user" } else { "msg assistant" }) {
                        div class="who" { (if message.role == "user" { "User" } else { "Cortexa" }) }
                        div { (message.content) }
                    }
                }
            }
        }
    }
}

fn conversation_messages(value: &serde_json::Value) -> Vec<crate::models::ChatMessage> {
    serde_json::from_value::<Vec<crate::models::ChatMessage>>(value.clone()).unwrap_or_default()
}

fn user_detail_page(detail: &AdminUserDetailResponse) -> Markup {
    let user = &detail.user;
    layout(
        "User detail",
        html! {
            a href="/admin" { "← Back to users" }
            h1 style="margin-top:10px" { (user.username) }
            p class="sub" { (user.email) " · joined " (format_date(user.created_at)) }
            section class="cards" {
                (stat_card("messages-today", "Messages", detail.message_count))
                (stat_card("uploads-today", "Daily uploads", user.daily_uploads as i64))
                (stat_card("total-uploads", "Lifetime uploads", user.total_uploads as i64))
                (stat_card("active-guests", "Memories", detail.memory_count))
            }
            section class="panel" {
                h2 { "Account" }
                div class="kv" {
                    div { span class="k" { "User ID" } code { (user.id) } }
                    div { span class="k" { "Plan" } @if user.is_premium { span class="badge yes" { "Premium" } } @else { span class="badge no" { "Free" } } }
                    div { span class="k" { "Premium expires" } (format_date(user.premium_expires_at)) }
                    div { span class="k" { "Last active (UTC)" } (format_date(user.last_active)) }
                    div { span class="k" { "Registered (UTC)" } (format_date(user.created_at)) }
                    div { span class="k" { "Counter reset (UTC)" } (user.last_reset.to_string()) }
                }
                div class="confirm-box" {
                    strong { "Danger zone" }
                    p class="muted" style="margin:6px 0 12px" {
                        "Permanently deletes this account with all conversations, memories, and usage events. This cannot be undone."
                    }
                    form method="post" action={(format!("/admin/users/{}/delete", user.id))} onsubmit="return confirm('Delete this account and all of its data? This cannot be undone.');" {
                        button class="danger" type="submit" { "Delete account" }
                    }
                }
            }
            section class="panel" {
                h2 { "Conversations and messages" }
                @if detail.conversations.is_empty() {
                    p class="empty" { "No conversations yet." }
                }
                (format_messages(&detail.conversations))
            }
            section class="panel" {
                h2 { "Stored memories" }
                @if detail.memories.is_empty() {
                    p class="empty" { "No memories stored yet." }
                }
                table {
                    thead { tr { th { "Fact" } th { "Category" } th { "Created (UTC)" } } }
                    tbody {
                        @for memory in &detail.memories {
                            tr {
                                td { (memory.fact) }
                                td { (memory.category.as_deref().unwrap_or("—")) }
                                td { (format_date(Some(memory.created_at))) }
                            }
                        }
                    }
                }
            }
            section class="panel" {
                h2 { "Recent activity" }
                (events_table(&detail.recent_events))
            }
        },
        "dashboard",
    )
}

pub async fn traffic_redirect() -> Redirect {
    Redirect::to("/admin/events")
}

pub async fn events(
    State(state): State<Arc<AppState>>,
    Query(query): Query<AdminEventsQuery>,
) -> Result<Html<String>, ApiError> {
    let from = parse_date(query.from.clone());
    let to = parse_date(query.to.clone());
    let limit = query.limit.unwrap_or(50).clamp(1, 500);
    let offset = query.offset.unwrap_or(0).max(0);
    let events = search_admin_events(
        &state.pool,
        query.event.clone(),
        query.user_id,
        from,
        to,
        limit,
        offset,
    )
    .await
    .map_err(|e| {
        tracing::error!("Events page error: {}", e);
        error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to load events")
    })?;
    Ok(Html(
        events_page(&query, &events, limit, offset).into_string(),
    ))
}

fn events_query_string(query: &AdminEventsQuery, offset: i64) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(event) = &query.event {
        if !event.is_empty() {
            parts.push(format!("event={}", urlencode(event)));
        }
    }
    if let Some(user_id) = query.user_id {
        parts.push(format!("user_id={}", user_id));
    }
    if let Some(from) = &query.from {
        if !from.is_empty() {
            parts.push(format!("from={}", urlencode(from)));
        }
    }
    if let Some(to) = &query.to {
        if !to.is_empty() {
            parts.push(format!("to={}", urlencode(to)));
        }
    }
    if offset > 0 {
        parts.push(format!("offset={}", offset));
    }
    parts.join("&")
}

fn urlencode(value: &str) -> String {
    value
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{:02X}", b)
            }
        })
        .collect()
}

fn events_page(
    query: &AdminEventsQuery,
    events: &[AdminEventRow],
    limit: i64,
    offset: i64,
) -> Markup {
    let base = events_query_string(query, offset.saturating_sub(50usize as i64));
    let next = events_query_string(query, offset + limit);
    let has_prev = offset > 0;
    let has_next = events.len() as i64 >= limit;
    layout(
        "Events",
        html! {
            h1 { "Events" }
            p class="sub" { "Usage events across the platform, filterable by type, user, and UTC time range." }
            section class="panel" {
                form class="row" method="get" action="/admin/events" {
                    input name="event" placeholder="Event type (chat, upload, register…)" value=(query.event.clone().unwrap_or_default());
                    input name="user_id" placeholder="User UUID" value=(query.user_id.map(|u| u.to_string()).unwrap_or_default());
                    label class="muted" { "From" }
                    input name="from" type="datetime-local" value=(query.from.clone().unwrap_or_default());
                    label class="muted" { "To" }
                    input name="to" type="datetime-local" value=(query.to.clone().unwrap_or_default());
                    button type="submit" { "Filter" }
                    a class="btn ghost" href="/admin/events" { "Clear" }
                }
                @if events.is_empty() {
                    p class="empty" { "No events match the current filters." }
                } @else {
                    (events_table(events))
                    div class="pager" {
                        @if has_prev { a class="btn ghost" href={(format!("/admin/events?{}", base))} { "Previous 50" } }
                        span class="muted" { (format!("Showing {} event(s), offset {}", events.len(), offset)) }
                        @if has_next { a class="btn ghost" href={(format!("/admin/events?{}", next))} { "Next 50" } }
                    }
                }
            }
        },
        "events",
    )
}

fn events_table(events: &[AdminEventRow]) -> Markup {
    html! {
        table {
            thead { tr { th { "Time (UTC)" } th { "Event" } th { "User" } th { "Guest" } th { "Details" } } }
            tbody {
                @for event in events {
                    tr style="cursor:default" {
                        td { (format_date(event.created_at)) }
                        td { code { (event.event) } }
                        td {
                            @if let Some(id) = event.user_id {
                                a href={(format!("/admin/users/{}", id))} { (id.to_string().chars().take(8).collect::<String>()) }
                            } @else { "—" }
                        }
                        td { @if let Some(id) = event.guest_id { (id.to_string().chars().take(8).collect::<String>()) } @else { "—" } }
                        td {
                            @if let Some(meta) = &event.meta {
                                details {
                                    summary { "View" }
                                    code { (serde_json::to_string_pretty(meta).unwrap_or_else(|_| meta.to_string())) }
                                }
                            } @else { "—" }
                        }
                    }
                }
            }
        }
    }
}

pub async fn drilldown_page(
    State(state): State<Arc<AppState>>,
    Path(metric): Path<String>,
    Query(query): Query<crate::handlers::admin::DrilldownQuery>,
) -> Result<Html<String>, ApiError> {
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let offset = query.offset.unwrap_or(0).max(0);
    let data = admin_drilldown(&state.pool, &metric, limit, offset)
        .await
        .map_err(|e| {
            tracing::error!("Drilldown page error: {}", e);
            error(StatusCode::NOT_FOUND, "Unknown metric")
        })?;
    Ok(Html(drilldown_page_markup(&data).into_string()))
}

fn drilldown_page_markup(data: &crate::models::AdminDrilldownResponse) -> Markup {
    let prev_offset = data.offset.saturating_sub(data.limit);
    let next_offset = data.offset + data.limit;
    layout(
        &data.title,
        html! {
            a href="/admin" { "← Back to dashboard" }
            h1 style="margin-top:10px" { (data.title.as_str()) }
            p class="sub" { (data.description.as_str()) " Total: " b { (data.total) } }
            section class="panel" {
                @if data.items.is_empty() {
                    p class="empty" { "No contributing records." }
                } @else {
                    table {
                        thead {
                            tr {
                                @for key in drilldown_keys(&data.items[0]) {
                                    th { (key.replace('_', " ").to_uppercase()) }
                                }
                            }
                        }
                        tbody {
                            @for item in &data.items {
                                tr style="cursor:default" {
                                    @for value in drilldown_values(item) {
                                        td { (value) }
                                    }
                                }
                            }
                        }
                    }
                    div class="pager" {
                        @if data.offset > 0 {
                            a class="btn ghost" href={(format!("/admin/stats/{}?offset={}", data.metric, prev_offset))} { "Previous" }
                        }
                        span class="muted" { (format!("Showing {} of {}", data.items.len(), data.total)) }
                        @if next_offset < data.total {
                            a class="btn ghost" href={(format!("/admin/stats/{}?offset={}", data.metric, next_offset))} { "Next" }
                        }
                    }
                }
            }
        },
        "dashboard",
    )
}

fn drilldown_keys(item: &serde_json::Value) -> Vec<String> {
    item.as_object()
        .map(|obj| obj.keys().cloned().collect())
        .unwrap_or_default()
}

fn drilldown_values(item: &serde_json::Value) -> Vec<String> {
    item.as_object()
        .map(|obj| {
            obj.values()
                .map(|value| match value {
                    serde_json::Value::String(s) => s.clone(),
                    serde_json::Value::Null => "—".to_string(),
                    other => other.to_string(),
                })
                .collect()
        })
        .unwrap_or_default()
}

pub async fn admin_delete_user_form(
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<Uuid>,
) -> Result<Redirect, ApiError> {
    let deleted = delete_user_data(&state.pool, user_id).await.map_err(|e| {
        tracing::error!("Admin user delete error: {}", e);
        error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to delete user")
    })?;
    if !deleted {
        return Err(error(StatusCode::NOT_FOUND, "User not found"));
    }
    Ok(Redirect::to("/admin?deleted=1"))
}

fn format_date(value: Option<DateTime<Utc>>) -> String {
    value
        .map(|d| d.format("%Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_else(|| "—".to_string())
}

fn parse_date(value: Option<String>) -> Option<DateTime<Utc>> {
    let value = value?;
    if let Ok(date) = DateTime::parse_from_rfc3339(&value) {
        return Some(date.with_timezone(&Utc));
    }
    chrono::NaiveDateTime::parse_from_str(&value, "%Y-%m-%dT%H:%M")
        .ok()
        .map(|date| date.and_utc())
}
