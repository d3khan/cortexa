use crate::app_state::AppState;
use crate::auth::create_admin_token;
use crate::db::queries::{get_admin_stats, get_admin_user_detail, search_admin_events, search_admin_users};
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
:root{color-scheme:dark}*{box-sizing:border-box}body{margin:0;background:#121212;color:#EDEDED;font:14px/1.5 system-ui,-apple-system,Segoe UI,sans-serif}a{color:#C5A059;text-decoration:none}a:hover{text-decoration:underline}.top{display:flex;align-items:center;justify-content:space-between;padding:18px 28px;background:#191919;border-bottom:1px solid #2C2C2C}.brand{font-size:20px;font-weight:700;color:#C5A059}.wrap{max-width:1280px;margin:0 auto;padding:28px}.cards{display:grid;grid-template-columns:repeat(auto-fit,minmax(160px,1fr));gap:14px;margin-bottom:26px}.card{background:#1C1C1C;border:1px solid #2D2D2D;border-radius:10px;padding:18px}.card b{display:block;color:#C5A059;font-size:26px;margin-top:6px}.muted{color:#999}.panel{background:#1C1C1C;border:1px solid #2D2D2D;border-radius:10px;padding:20px;margin-top:18px}input,select{background:#121212;color:#EDEDED;border:1px solid #3A3A3A;border-radius:6px;padding:10px 12px}button,.btn{display:inline-block;background:#C5A059;color:#121212;border:0;border-radius:6px;padding:10px 16px;font-weight:600;cursor:pointer}table{width:100%;border-collapse:collapse;margin-top:14px}th,td{text-align:left;padding:11px 10px;border-bottom:1px solid #2A2A2A}th{color:#C5A059;font-size:12px;text-transform:uppercase;letter-spacing:.04em}tr:hover td{background:#202020}.badge{display:inline-block;padding:2px 8px;border-radius:12px;font-size:12px}.yes{background:#2E442E;color:#A5D6A7}.no{background:#3A2C2C;color:#AAA}.row{display:flex;gap:12px;flex-wrap:wrap;align-items:center}.login{max-width:380px;margin:10vh auto;background:#1C1C1C;padding:30px;border-radius:12px;border:1px solid #333}.login input{width:100%;margin:8px 0 16px}.login button{width:100%}.error{color:#EF9A9A;margin-bottom:12px}nav a{margin-left:18px}h1,h2{margin-top:0}code{color:#C5A059}
"#;

fn layout(title: &str, content: Markup) -> Markup {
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
                        a href="/admin" { "Dashboard" }
                        a href="/admin/traffic" { "Traffic" }
                    }
                }
                main class="wrap" { (content) }
            }
        }
    }
}

fn login_page(message: Option<&str>) -> Markup {
    layout("Sign in", html! {
        section class="login" {
            h1 { "Admin Sign In" }
            @if let Some(message) = message { p class="error" { (message) } }
            form method="post" action="/admin/login" {
                label for="username" { "Username" }
                input id="username" name="username" autocomplete="username" required;
                label for="password" { "Password" }
                input id="password" name="password" type="password" autocomplete="current-password" required;
                button type="submit" { "Sign In" }
            }
        }
    })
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
    if let Err((status, Json(body))) = allow_ip(&state, &key, 5, Duration::from_secs(60), "admin_login") {
        return (status, Html(layout("Rate limited", html! { section class="login" { p class="error" { (body.error) } } }).into_string())).into_response();
    }

    let expected_user = std::env::var("ADMIN_USERNAME").unwrap_or_else(|_| "admin".to_string());
    let expected_pass = std::env::var("ADMIN_PASSWORD").unwrap_or_default();
    if form.username != expected_user || form.password != expected_pass {
        return (StatusCode::UNAUTHORIZED, Html(login_page(Some("Invalid username or password")).into_string())).into_response();
    }

    let token = match create_admin_token(&expected_user, &state.jwt_secret) {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("Admin token creation failed: {}", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, Html(login_page(Some("Could not create session")).into_string())).into_response();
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

pub async fn dashboard(State(state): State<Arc<AppState>>) -> Result<Html<String>, ApiError> {
    let stats = get_admin_stats(&state.pool).await.map_err(|e| {
        tracing::error!("Dashboard stats error: {}", e);
        error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to load dashboard")
    })?;
    let users = search_admin_users(&state.pool, "", 25, 0).await.map_err(|e| {
        tracing::error!("Dashboard users error: {}", e);
        error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to load users")
    })?;
    Ok(Html(dashboard_page(&stats, &users).into_string()))
}

fn dashboard_page(stats: &AdminStatsResponse, users: &[AdminUserRow]) -> Markup {
    layout("Dashboard", html! {
        h1 { "Overview" }
        section class="cards" {
            (stat_card("Total users", stats.total_users))
            (stat_card("Premium users", stats.total_premium))
            (stat_card("Messages today", stats.messages_today))
            (stat_card("Total messages", stats.total_messages))
            (stat_card("Uploads today", stats.uploads_today))
            (stat_card("Total uploads", stats.total_uploads))
            (stat_card("Active guests", stats.active_guest_sessions))
            (stat_card("Events today", stats.events_today))
        }
        section class="panel" {
            div class="row" style="justify-content:space-between" {
                h2 { "Users" }
                input id="user-search" type="search" placeholder="Search email or username…" oninput="searchUsers(this.value)";
            }
            table {
                thead { tr { th { "Email" } th { "Username" } th { "Premium" } th { "Daily" } th { "Lifetime" } th { "Last active" } } }
                tbody id="users-body" { (user_rows(users)) }
            }
        }
        script { (USER_SEARCH_JS) }
    })
}

fn stat_card(label: &str, value: i64) -> Markup {
    html! { div class="card" { span class="muted" { (label) } b { (value) } } }
}

fn user_rows(users: &[AdminUserRow]) -> Markup {
    html! {
        @for user in users {
            tr {
                td { a href={"/admin/users/" (user.id)} { (user.email) } }
                td { (user.username) }
                td { @if user.is_premium { span class="badge yes" { "Premium" } } @else { span class="badge no" { "Free" } } }
                td { (user.daily_uploads) }
                td { (user.total_uploads) }
                td { (format_date(user.last_active)) }
            }
        }
    }
}

pub async fn user_detail(
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<Uuid>,
) -> Result<Html<String>, ApiError> {
    let detail = get_admin_user_detail(&state.pool, user_id).await.map_err(|e| {
        tracing::error!("User detail error: {}", e);
        error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to load user")
    })?;
    let Some(detail) = detail else {
        return Err(error(StatusCode::NOT_FOUND, "User not found"));
    };
    Ok(Html(user_detail_page(&detail).into_string()))
}

fn user_detail_page(detail: &AdminUserDetailResponse) -> Markup {
    let user = &detail.user;
    layout("User detail", html! {
        a href="/admin" { "← Back to users" }
        h1 { (user.username) }
        p class="muted" { (user.email) " · joined " (format_date(user.created_at)) }
        section class="cards" {
            (stat_card("Messages", detail.message_count))
            (stat_card("Daily uploads", user.daily_uploads as i64))
            (stat_card("Lifetime uploads", user.total_uploads as i64))
            (stat_card("Memories", detail.memory_count))
        }
        section class="panel" {
            h2 { "Account" }
            p { "Premium: " @if user.is_premium { strong { "Yes" } } @else { "No" } }
            p { "Last active: " (format_date(user.last_active)) }
        }
        section class="panel" {
            h2 { "Recent activity" }
            (events_table(&detail.recent_events))
        }
    })
}

pub async fn traffic(
    State(state): State<Arc<AppState>>,
    Query(query): Query<AdminEventsQuery>,
) -> Result<Html<String>, ApiError> {
    let from = parse_date(query.from.clone());
    let to = parse_date(query.to.clone());
    let events = search_admin_events(&state.pool, query.event.clone(), query.user_id, from, to, 200).await.map_err(|e| {
        tracing::error!("Traffic page error: {}", e);
        error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to load events")
    })?;
    Ok(Html(traffic_page(&query, &events).into_string()))
}

fn traffic_page(query: &AdminEventsQuery, events: &[AdminEventRow]) -> Markup {
    layout("Traffic", html! {
        h1 { "Usage events" }
        section class="panel" {
            form class="row" method="get" action="/admin/traffic" {
                input name="event" placeholder="Event type" value=(query.event.clone().unwrap_or_default());
                input name="user_id" placeholder="User UUID" value=(query.user_id.map(|u| u.to_string()).unwrap_or_default());
                input name="from" type="datetime-local" value=(query.from.clone().unwrap_or_default());
                input name="to" type="datetime-local" value=(query.to.clone().unwrap_or_default());
                button type="submit" { "Filter" }
                a class="btn" href="/admin/traffic" { "Clear" }
            }
            (events_table(events))
        }
    })
}

fn events_table(events: &[AdminEventRow]) -> Markup {
    html! {
        table {
            thead { tr { th { "Time" } th { "Event" } th { "User" } th { "Guest" } th { "Metadata" } } }
            tbody {
                @for event in events {
                    tr {
                        td { (format_date(event.created_at)) }
                        td { code { (event.event) } }
                        td { @if let Some(id) = event.user_id { a href={"/admin/users/" (id)} { (id) } } @else { "—" } }
                        td { @if let Some(id) = event.guest_id { (id) } @else { "—" } }
                        td { @if let Some(meta) = &event.meta { (meta.to_string()) } @else { "—" } }
                    }
                }
            }
        }
    }
}

fn format_date(value: Option<DateTime<Utc>>) -> String {
    value.map(|d| d.format("%Y-%m-%d %H:%M UTC").to_string()).unwrap_or_else(|| "—".to_string())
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

const USER_SEARCH_JS: &str = r#"
let searchTimer;
function searchUsers(value){clearTimeout(searchTimer);searchTimer=setTimeout(async()=>{const r=await fetch('/api/admin/users?search='+encodeURIComponent(value));if(!r.ok)return;const users=await r.json();document.getElementById('users-body').innerHTML=users.map(u=>`<tr><td><a href="/admin/users/${u.id}">${escapeHtml(u.email)}</a></td><td>${escapeHtml(u.username)}</td><td>${u.is_premium?'<span class="badge yes">Premium</span>':'<span class="badge no">Free</span>'}</td><td>${u.daily_uploads}</td><td>${u.total_uploads}</td><td>${u.last_active??'—'}</td></tr>`).join('');},200)}
function escapeHtml(s){return String(s).replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]))}
"#;
