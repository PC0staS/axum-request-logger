use std::time::Instant;

use axum::{extract::Request, middleware::Next, response::Response};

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

async fn log_requests(req: Request, next: Next) -> Response {
    let start = Instant::now();
    let date = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let method = req.method().clone();
    let uri = req.uri().clone();
    let ip = extract_ip(&req);
    let res = next.run(req).await;
    println!(
        "{} [{}] {} {} ({:.2}ms) from {}",
        date,
        res.status().as_u16(),
        method,
        uri,
        start.elapsed().as_secs_f64() * 1000.0,
        ip
    );
    res
}
