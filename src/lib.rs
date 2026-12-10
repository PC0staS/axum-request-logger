//! Request logging middleware for axum.
//!
//! Logs one line per request with date, status, method, response time,
//! client IP and URI:
//!
//! ```text
//! 10-12-2026 11:53:09 [200] GET 0.52ms 192.168.1.175 /incidencias/24h
//! ```
//!
//! The IP is taken from the `x-forwarded-for` header when present, otherwise
//! from the socket address, which requires serving with
//! [`axum::extract::ConnectInfo`].
//!
//! ```
//! use axum::{Router, routing::get};
//! use axum_request_logger::{LogConfig, RequestLogger};
//!
//! let logger = RequestLogger::new(LogConfig::default());
//! let app: Router = Router::new()
//!     .route("/", get(|| async { "ok" }))
//!     .layer(logger.layer());
//! ```



use colored::Colorize;
use std::future::Future;
use std::pin::Pin;
use std::time::Instant;

use axum::middleware::FromFnLayer;
use axum::{extract::Request, middleware::Next, response::Response};
use time::{OffsetDateTime, format_description};

pub type BoxFuture = Pin<Box<dyn Future<Output = Response> + Send>>;

#[derive(Clone, Debug)]
pub enum LogMode {
    Full,
    Minimal,
}

#[derive(Clone, Debug)]
pub struct LogConfig {
    pub mode: LogMode,
    pub slow_req_threshold_ms: Option<u64>,
    pub colors_enabled: bool,
}

impl LogConfig {
    pub fn default() -> Self {
        // Default configuration: Full logging
        // date, status, method, uri, elapsed time, and IP address
        LogConfig {
            mode: LogMode::Full,
            slow_req_threshold_ms: Some(1000), // 1000ms threshold for slow requests
            colors_enabled: true,
        }
    }

    pub fn full() -> Self {
        // Full configuration: Log date, status, method, uri, elapsed time, and IP address
        LogConfig {
            mode: LogMode::Full,
            slow_req_threshold_ms: Some(1000), // 1000ms threshold for slow requests
            colors_enabled: true,
        }
    }

    pub fn minimal() -> Self {
        // Minimal configuration: Only log date, method, uri, and status
        LogConfig {
            mode: LogMode::Minimal,
            slow_req_threshold_ms: None,
            colors_enabled: true,
        }
    }

    pub fn build(mode: LogMode, slow_req_threshold_ms: Option<u64>, colors_enabled: bool) -> Self {
        LogConfig {
            mode,
            slow_req_threshold_ms,
            colors_enabled,
        }
    }
}

pub struct RequestLogger {
    config: LogConfig,
}

impl RequestLogger {
    // Crea un nuevo RequestLogger con la  configuración proporcionada
    // logger = RequestLogger::new(LogConfig::default());
    pub fn new(config: LogConfig) -> Self {
        RequestLogger { config }
    }

    // Middleware listo para `Router::layer`. Devuelve el from_fn envuelto
    // .layer(logger.layer())
    pub fn layer(
        &self,
    ) -> FromFnLayer<impl Clone + Send + 'static + FnMut(Request, Next) -> BoxFuture, (), (Request,)>
    {
        let config = self.config.clone();
        axum::middleware::from_fn(move |req, next| {
            let config = config.clone();
            Box::pin(async move { log_requests_with_config(req, next, config).await }) as BoxFuture
        })
    }
}

// Obtener las direcciones IP, probamos primero con la cabecera "x-forwarded-for" y si no está presente, usamos la dirección IP del socket
fn extract_ip(req: &Request) -> String {
    req.headers()
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())
        .and_then(|first| first.split(',').next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| {
            req.extensions()
                .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
                .map(|info| info.0.ip().to_string())
                .unwrap_or_else(|| "unknown".to_string())
        })
}

// Devuelve el string de status con su color
fn colorize_status(status: &axum::http::StatusCode, colors_enabled: bool) -> String {
    let status_str = status.as_str();
    if !colors_enabled {
        return status_str.to_string();
    }
    match status.as_u16() {
        200..=299 => status_str.green().to_string(),
        300..=399 => status_str.yellow().to_string(),
        400..=499 => status_str.red().to_string(),
        500..=599 => status_str.red().bold().to_string(),
        _ => status_str.normal().to_string(),
    }
}

// Devuelve el elapsed time en color
fn colorize_elapsed_time(elapsed_ms: f64, colors_enabled: bool) -> String {
    if !colors_enabled {
        return format!("{:.2}ms", elapsed_ms);
    }
    if elapsed_ms < 100.0 {
        format!("{:.2}ms", elapsed_ms).green().to_string()
    } else if elapsed_ms < 1000.0 {
        format!("{:.2}ms", elapsed_ms).yellow().to_string()
    } else {
        format!("{:.2}ms", elapsed_ms).red().to_string()
    }
}

// Devuelve el método en color
fn colorize_method(method: &axum::http::Method, colors_enabled: bool) -> String {
    if !colors_enabled {
        return method.to_string();
    }
    match *method {
        axum::http::Method::GET => method.to_string().green().to_string(),
        axum::http::Method::POST => method.to_string().blue().to_string(),
        axum::http::Method::PUT => method.to_string().yellow().to_string(),
        axum::http::Method::DELETE => method.to_string().red().to_string(),
        _ => method.to_string().normal().to_string(),
    }
}

async fn log_requests_with_config(req: Request, next: Next, config: LogConfig) -> Response {
    let start = Instant::now();
    let date_format =
        format_description::parse_borrowed::<2>("[day]-[month]-[year] [hour]:[minute]:[second]")
            .unwrap();
    let date = OffsetDateTime::now_local()
        .unwrap_or_else(|_| OffsetDateTime::now_utc())
        .format(&date_format)
        .unwrap_or_else(|_| "unknown".to_string());
    let method = req.method().clone();
    let uri = req.uri().clone();
    let ip = extract_ip(&req);
    let res = next.run(req).await;
    let status = res.status().clone();
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;

    match config.mode {
        LogMode::Full => {
            println!(
                "{} [{}] {} {} {} {}",
                date,
                colorize_status(&status, config.colors_enabled),
                colorize_method(&method, config.colors_enabled),
                colorize_elapsed_time(elapsed_ms, config.colors_enabled),
                ip,
                uri
            );

            if let Some(threshold) = config.slow_req_threshold_ms {
                if elapsed_ms > threshold as f64 {
                    eprintln!(
                        "{}: Request took {} which is longer than {}ms",
                        "Warning".yellow().bold(),
                        colorize_elapsed_time(elapsed_ms, config.colors_enabled),
                        threshold
                    );
                }
            }
        }
        LogMode::Minimal => {
            println!(
                "{} [{}] {} {}",
                date,
                colorize_status(&status, config.colors_enabled),
                colorize_method(&method, config.colors_enabled),
                uri
            );
        }
    }

    res
}
