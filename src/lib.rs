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
}

impl LogConfig {
    pub fn default() -> Self {
        // Default configuration: Full logging
        // date, status, method, uri, elapsed time, and IP address
        LogConfig {
            mode: LogMode::Full,
            slow_req_threshold_ms: Some(1000), // 1000ms threshold for slow requests
        }
    }

    pub fn full() -> Self {
        // Full configuration: Log date, status, method, uri, elapsed time, and IP address
        LogConfig {
            mode: LogMode::Full,
            slow_req_threshold_ms: Some(1000), // 1000ms threshold for slow requests
        }
    }

    pub fn minimal() -> Self {
        // Minimal configuration: Only log date, method, uri, and status
        LogConfig {
            mode: LogMode::Minimal,
            slow_req_threshold_ms: None,
        }
    }

    pub fn build(mode: LogMode, slow_req_threshold_ms: Option<u64>) -> Self {
        LogConfig {
            mode,
            slow_req_threshold_ms,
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
fn colorize_status(status: &axum::http::StatusCode) -> String {
    let status_str = status.as_str();
    match status.as_u16() {
        200..=299 => status_str.green().to_string(),
        300..=399 => status_str.yellow().to_string(),
        400..=499 => status_str.red().to_string(),
        500..=599 => status_str.red().bold().to_string(),
        _ => status_str.normal().to_string(),
    }
}

// Devuelve el elapsed time en color
fn colorize_elapsed_time(elapsed_ms: f64) -> String {
    if elapsed_ms < 100.0 {
        format!("{:.2}ms", elapsed_ms).green().to_string()
    } else if elapsed_ms < 500.0 {
        format!("{:.2}ms", elapsed_ms).yellow().to_string()
    } else {
        format!("{:.2}ms", elapsed_ms).red().to_string()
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
                "{} [{}] {} {} ({:.2}ms) from {}",
                date,
                colorize_status(&status),
                method,
                uri,
                colorize_elapsed_time(elapsed_ms),
                ip
            );

            if let Some(threshold) = config.slow_req_threshold_ms {
                if elapsed_ms > threshold as f64 {
                    eprintln!(
                        "Warning: Request took {:.2}ms which is longer than {}ms",
                        colorize_elapsed_time(elapsed_ms),
                        threshold
                    );
                }
            }
        }
        LogMode::Minimal => {
            println!("{} [{}] {} {}", date, colorize_status(&status), method, uri);
        }
    }

    res
}
