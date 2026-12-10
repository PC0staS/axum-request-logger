//! API mínima para ver los logs en vivo.
//!
//! ```bash
//! cargo run --example preview
//! ```
//!
//! Y en otra terminal:
//!
//! ```bash
//! curl -s localhost:3000/                 # 200 -> verde
//! curl -s localhost:3000/incidencias/24h  # 200
//! curl -s localhost:3000/slow             # tarda 1.2s -> WARN de petición lenta
//! curl -s -o /dev/null -w '%{http_code}\n' localhost:3000/boom  # 500 -> rojo
//! curl -s -o /dev/null -w '%{http_code}\n' localhost:3000/nada  # 404 -> rojo
//! ```

use axum::{Router, http::StatusCode, routing::get};
use axum_request_logger::{LogConfig, RequestLogger};
use std::time::Duration;

#[tokio::main]
async fn main() {
    axum_request_logger::init_logging();

    // Prueba LogConfig::minimal() aquí si quieres comparar formatos.
    let logger = RequestLogger::new(LogConfig::default());
    let app: Router = Router::new()
        .route("/", get(|| async { "ok" }))
        .route("/incidencias/24h", get(|| async { "3" }))
        .route(
            "/slow",
            get(|| async {
                tokio::time::sleep(Duration::from_millis(1200)).await;
                "lento"
            }),
        )
        .route("/boom", get(|| async { StatusCode::INTERNAL_SERVER_ERROR }))
        .layer(logger.layer());

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000")
        .await
        .unwrap();
    println!("Escuchando en http://127.0.0.1:3000 — pruébalo con curl.");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await
    .unwrap();
}
