//! Request logging middleware for axum.
//!
//! Logs one line per request through [`tracing`]: status, method, response
//! time, client IP and URI.
//!
//! ```text
//! 10-12-2026 11:53:09  INFO [200] GET 0.52ms 192.168.1.175 /incidencias/24h
//! ```
//!
//! The IP is taken from the `x-forwarded-for` header when present, otherwise
//! from the socket address, which requires serving with
//! [`axum::extract::ConnectInfo`].
//!
//! # El subscriber es obligatorio
//!
//! Este crate solo *emite* eventos de `tracing`: si el binario no instala un
//! subscriber, no se imprime nada. [`init_logging`] lo instala (fecha local,
//! color solo en terminal, `RUST_LOG` como filtro):
//!
//! ```
//! use axum::{Router, routing::get};
//! use axum_request_logger::{LogConfig, RequestLogger};
//!
//! axum_request_logger::init_logging();
//!
//! let logger = RequestLogger::new(LogConfig::default());
//! let app: Router = Router::new()
//!     .route("/", get(|| async { "ok" }))
//!     .layer(logger.layer());
//! ```

use colored::Colorize;
use std::future::Future;
use std::pin::Pin;
use std::sync::Once;
use std::time::Instant;

use axum::middleware::FromFnLayer;
use axum::{extract::Request, middleware::Next, response::Response};

use time::{UtcOffset, macros::format_description};
use tracing_subscriber::{EnvFilter, fmt::time::OffsetTime};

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
        LogConfig {
            mode: LogMode::Full,
            slow_req_threshold_ms: Some(1000),
            colors_enabled: true,
        }
    }

    pub fn full() -> Self {
        LogConfig {
            mode: LogMode::Full,
            slow_req_threshold_ms: Some(1000),
            colors_enabled: true,
        }
    }

    pub fn minimal() -> Self {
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

/// Instala el subscriber global: fecha local, color solo en terminal y
/// `RUST_LOG` como filtro (por defecto `info`). Llámalo una sola vez al arrancar.
pub fn init_logging() {
    use std::io::IsTerminal;

    let timer = OffsetTime::new(
        UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC),
        format_description!("[day]-[month]-[year] [hour]:[minute]:[second]"),
    );
    let tty = std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    tracing_subscriber::fmt()
        .with_timer(timer)
        .with_target(false)
        .with_ansi(tty)
        // tracing escapa ANSI por defecto (anti log-injection); en terminal lo dejamos pasar
        .with_ansi_sanitization(!tty)
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();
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

// 5xx van como ERROR; el resto como INFO
fn emit_request_log(status: &axum::http::StatusCode, line: String) {
    if status.is_server_error() {
        tracing::error!(target: "request", "{line}");
    } else {
        tracing::info!(target: "request", "{line}");
    }
}

// Aviso único si nadie instaló un subscriber: sin él los eventos se descartan en silencio
fn check_subscriber() {
    static CHECKED: Once = Once::new();
    CHECKED.call_once(|| {
        if !tracing::dispatcher::has_been_set() {
            let msg = "axum-request-logger: no hay subscriber de tracing; llama a \
                       init_logging() al arrancar o no verás los logs";
            eprintln!("{msg}");
            debug_assert!(false, "{msg}");
        }
    });
}

async fn log_requests_with_config(req: Request, next: Next, config: LogConfig) -> Response {
    check_subscriber();
    let start = Instant::now();
    let method = req.method().clone();
    let uri = req.uri().clone();
    let ip = extract_ip(&req);
    let res = next.run(req).await;
    let status = res.status();
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;

    match config.mode {
        LogMode::Full => {
            emit_request_log(
                &status,
                format!(
                    "[{}] {} {} {} {}",
                    colorize_status(&status, config.colors_enabled),
                    colorize_method(&method, config.colors_enabled),
                    colorize_elapsed_time(elapsed_ms, config.colors_enabled),
                    ip,
                    uri
                ),
            );

            if let Some(threshold) = config.slow_req_threshold_ms {
                if elapsed_ms > threshold as f64 {
                    tracing::warn!(
                        target: "request",
                        "Request took {} which is longer than {}ms",
                        colorize_elapsed_time(elapsed_ms, config.colors_enabled),
                        threshold
                    );
                }
            }
        }
        LogMode::Minimal => {
            emit_request_log(
                &status,
                format!(
                    "[{}] {} {}",
                    colorize_status(&status, config.colors_enabled),
                    colorize_method(&method, config.colors_enabled),
                    uri
                ),
            );
        }
    }

    res
}
