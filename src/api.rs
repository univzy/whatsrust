use std::{env, sync::Arc};

use anyhow::{Result, anyhow, ensure};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Request, State, rejection::JsonRejection},
    http::{HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{
        IntoResponse, Response, Sse,
        sse::{Event, KeepAlive},
    },
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::json;
use subtle::ConstantTimeEq;
use tokio::net::TcpListener;
use tokio_stream::wrappers::BroadcastStream;
use tokio_util::sync::CancellationToken;
use whatsrust::{
    Client, ConnectionStatus, SendError, SendReceipt, TextMessage, protocol::futures::StreamExt,
};

const MAX_BODY_BYTES: usize = 32 * 1024;

#[derive(Clone)]
struct ApiState {
    client: Client,
    token: Arc<str>,
    stop: CancellationToken,
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum SendBody {
    Object { to: String, text: String },
}

pub fn token_from_env() -> Result<Arc<str>> {
    let token = env::var("WHATSRUST_API_TOKEN")
        .map_err(|_| anyhow!("set WHATSRUST_API_TOKEN before starting the API"))?;
    ensure!(
        (32..=128).contains(&token.len())
            && token
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte)),
        "WHATSRUST_API_TOKEN must contain 32 to 128 characters (A-Z, a-z, 0-9, -, _, ., ~)"
    );
    Ok(Arc::from(token))
}

pub async fn serve(
    listener: TcpListener,
    client: Client,
    token: Arc<str>,
    stop: CancellationToken,
) -> std::io::Result<()> {
    let app = router(ApiState {
        client,
        token,
        stop: stop.clone(),
    });
    axum::serve(listener, app)
        .with_graceful_shutdown(stop.cancelled_owned())
        .await
}

fn router(state: ApiState) -> Router {
    let protected = Router::new()
        .route("/v1/status", get(status))
        .route("/v1/messages", post(send))
        .route("/v1/events", get(events))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .route_layer(middleware::from_fn_with_state(state.clone(), authorize));

    Router::new()
        .route(
            "/healthz",
            get(|| async { Json(json!({ "status": "ok" })) }),
        )
        .merge(protected)
        .with_state(state)
}

async fn authorize(State(state): State<ApiState>, request: Request, next: Next) -> Response {
    let authorized = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split_once(' '))
        .is_some_and(|(scheme, token)| {
            scheme.eq_ignore_ascii_case("bearer")
                && bool::from(token.as_bytes().ct_eq(state.token.as_bytes()))
        });
    let mut response = if authorized {
        next.run(request).await
    } else {
        let mut response = ApiError(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "a valid Bearer token is required",
        )
        .into_response();
        response
            .headers_mut()
            .insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        response
    };
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

async fn status(State(state): State<ApiState>) -> Json<ConnectionStatus> {
    Json(state.client.status().await)
}

async fn send(
    State(state): State<ApiState>,
    request: Result<Json<SendBody>, JsonRejection>,
) -> Result<Json<SendReceipt>, ApiError> {
    let Json(SendBody::Object { to, text }) = request.map_err(|err| match err.status() {
        StatusCode::PAYLOAD_TOO_LARGE => ApiError(
            StatusCode::PAYLOAD_TOO_LARGE,
            "body_too_large",
            "JSON body exceeds 32 KiB",
        ),
        StatusCode::UNSUPPORTED_MEDIA_TYPE => ApiError(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "unsupported_media_type",
            "use Content-Type: application/json",
        ),
        _ => ApiError(
            StatusCode::BAD_REQUEST,
            "invalid_json",
            "expected a JSON object with string fields to and text",
        ),
    })?;
    state
        .client
        .send_text(TextMessage { to, text })
        .await
        .map(Json)
        .map_err(ApiError::from)
}

async fn events(State(state): State<ApiState>) -> impl IntoResponse {
    let stream = BroadcastStream::new(state.client.subscribe())
        .map(|result| match result {
            Ok(message) => Event::default()
                .event("message")
                .json_data(message.as_ref()),
            Err(tokio_stream::wrappers::errors::BroadcastStreamRecvError::Lagged(missed)) => {
                Event::default()
                    .event("gap")
                    .json_data(json!({ "missed": missed }))
            }
        })
        .take_until(state.stop.cancelled_owned());
    Sse::new(stream).keep_alive(KeepAlive::default())
}

struct ApiError(StatusCode, &'static str, &'static str);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1, "message": self.2 }))).into_response()
    }
}

impl From<SendError> for ApiError {
    fn from(error: SendError) -> Self {
        match error {
            SendError::InvalidRecipient(_) => Self(
                StatusCode::BAD_REQUEST,
                "invalid_recipient",
                "use an international phone number or a user, LID, or group JID",
            ),
            SendError::InvalidText => Self(
                StatusCode::BAD_REQUEST,
                "invalid_text",
                "text must contain a non-whitespace character and fit within 4096 UTF-8 bytes",
            ),
            SendError::NotReady => Self(
                StatusCode::SERVICE_UNAVAILABLE,
                "session_not_ready",
                "WhatsApp session is not ready",
            ),
            SendError::Protocol(_) => Self(
                StatusCode::BAD_GATEWAY,
                "send_failed",
                "WhatsApp send failed",
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use axum::body::{Body, to_bytes};
    use tower::ServiceExt;

    use super::*;
    use whatsrust::Session;

    const TOKEN: &str = "abcdefghijkl0123456789mnopqrstuvwxyz";

    #[tokio::test]
    async fn offline_routes_enforce_auth_validate_requests_and_close_sse() {
        let dir = tempfile::tempdir().unwrap();
        let session = Session::open(dir.path().join("api.db"), None, |_| {})
            .await
            .unwrap();
        let stop = CancellationToken::new();
        let app = router(ApiState {
            client: session.client(),
            token: Arc::from(TOKEN),
            stop: stop.clone(),
        });

        for (path, auth, expected) in [
            ("/healthz", None, StatusCode::OK),
            ("/v1/status", None, StatusCode::UNAUTHORIZED),
            (
                "/v1/events",
                Some("Bearer wrong".to_owned()),
                StatusCode::UNAUTHORIZED,
            ),
            (
                "/v1/status",
                Some(format!("bearer {TOKEN}")),
                StatusCode::OK,
            ),
        ] {
            let mut request = Request::builder().uri(path);
            if let Some(auth) = auth {
                request = request.header(header::AUTHORIZATION, auth);
            }
            let response = app
                .clone()
                .oneshot(request.body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), expected);
            if path == "/v1/status" && expected == StatusCode::OK {
                let body = to_bytes(response.into_body(), 1024).await.unwrap();
                assert_eq!(
                    serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
                    json!({ "connected": false, "logged_in": false, "ready": false })
                );
            }
        }

        for (body, expected) in [
            ("{".to_owned(), StatusCode::BAD_REQUEST),
            (
                r#"["628123456789","hi"]"#.to_owned(),
                StatusCode::BAD_REQUEST,
            ),
            (
                r#"{"to":"628123456789","to":"628123456780","text":"hi"}"#.to_owned(),
                StatusCode::BAD_REQUEST,
            ),
            (
                json!({"to": "status@broadcast", "text": "hi"}).to_string(),
                StatusCode::BAD_REQUEST,
            ),
            (
                json!({"to": "628123456789", "text": "hi", "extra": true}).to_string(),
                StatusCode::BAD_REQUEST,
            ),
            (
                json!({"to": "628123456789", "text": "hi"}).to_string(),
                StatusCode::SERVICE_UNAVAILABLE,
            ),
            (
                "x".repeat(MAX_BODY_BYTES + 1),
                StatusCode::PAYLOAD_TOO_LARGE,
            ),
        ] {
            let request = Request::builder()
                .method("POST")
                .uri("/v1/messages")
                .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body))
                .unwrap();
            assert_eq!(
                app.clone().oneshot(request).await.unwrap().status(),
                expected
            );
        }

        let request = Request::builder()
            .uri("/v1/events")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .body(Body::empty())
            .unwrap();
        let response = app.oneshot(request).await.unwrap();
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "text/event-stream"
        );
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        stop.cancel();
        let body = tokio::time::timeout(
            std::time::Duration::from_secs(1),
            to_bytes(response.into_body(), 1024),
        )
        .await;
        assert!(body.unwrap().unwrap().is_empty());
    }
}
