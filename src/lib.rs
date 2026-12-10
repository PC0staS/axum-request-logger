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
}

impl LogConfig {
    pub fn default() -> Self {
        // Default configuration: Full logging
        // date, status, method, uri, elapsed time, and IP address
        LogConfig {
            mode: LogMode::Full,
        }
    }

    pub fn full() -> Self {
        // Full configuration: Log date, status, method, uri, elapsed time, and IP address
        LogConfig {
            mode: LogMode::Full,
        }
    }

    pub fn minimal() -> Self {
        // Minimal configuration: Only log date, method, uri, and status
        LogConfig {
            mode: LogMode::Minimal,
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
                date, status, method, uri, elapsed_ms, ip
            );
        }
        LogMode::Minimal => {
            println!("{} [{}] {} {}", date, status, method, uri);
        }
    }

    res
}
