mod basic_auth;
mod login_request;
mod login_response;

use std::env;
use std::hint;
use std::net::SocketAddr;

use axum::Json;
use axum::Router;
use axum::http::HeaderMap;
use axum::http::StatusCode;
use axum::http::header::AUTHORIZATION;
use axum::routing::get;
use axum::routing::post;
use tokio::net::TcpListener;

use crate::login_response::LoginResponse;

#[inline(never)]
fn verify_login(username: String, password: String) -> LoginResponse {
    let expected_user = env::var("EXPECTED_USER").unwrap_or_else(|_| String::from("admin"));
    let expected_password = env::var("EXPECTED_PASSWORD").unwrap_or_default();
    let ok =
        !expected_password.is_empty() && username == expected_user && password == expected_password;
    let response = if ok {
        LoginResponse::success("session-tok-42")
    } else {
        LoginResponse::unauthorized()
    };
    hint::black_box(response)
}

async fn health() -> &'static str {
    "ok"
}

async fn login(headers: HeaderMap) -> (StatusCode, Json<LoginResponse>) {
    let Some(header_value) = headers.get(AUTHORIZATION).and_then(|val| val.to_str().ok()) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(LoginResponse::unauthorized()),
        );
    };
    let Some(req) = basic_auth::parse_basic_auth(header_value) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(LoginResponse::unauthorized()),
        );
    };

    let response = verify_login(req.username, req.password);
    let status = if response.ok {
        StatusCode::OK
    } else {
        StatusCode::UNAUTHORIZED
    };
    (status, Json(response))
}

fn parse_port_arg() -> u16 {
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--port"
            && let Some(raw) = args.next()
        {
            return raw.parse::<u16>().expect("--port must be a valid u16");
        }
        if let Some(raw) = arg.strip_prefix("--port=") {
            return raw.parse::<u16>().expect("--port must be a valid u16");
        }
    }
    0
}

#[tokio::main]
async fn main() {
    let port = parse_port_arg();
    let app = Router::new()
        .route("/health", get(health))
        .route("/login", post(login));

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = TcpListener::bind(addr)
        .await
        .expect("failed to bind TCP listener");
    axum::serve(listener, app)
        .await
        .expect("axum server exited with error");
}
