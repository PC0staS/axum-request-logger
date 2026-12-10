# axum-request-logger

Middleware de log de peticiones para [axum](https://github.com/tokio-rs/axum).
Una línea por petición con estado, método, latencia, IP y URI, emitida con
`tracing`.

```text
10-12-2026 11:53:09  INFO [200] GET 0.52ms 192.168.1.175 /incidencias/24h
10-12-2026 11:53:10  WARN Request took 1201.43ms which is longer than 1000ms
```

## Instalación

```toml
axum-request-logger = { git = "https://github.com/PC0staS/axum-request-logger", tag = "v2.0.0" }
```

## Uso

```rust
use axum::{Router, routing::get};
use axum_request_logger::{LogConfig, RequestLogger};

axum_request_logger::init_logging();

let app: Router = Router::new()
    .route("/", get(|| async { "ok" }))
    .layer(RequestLogger::new(LogConfig::default()).layer());

let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();

// ConnectInfo es necesario para sacar la IP del socket:
axum::serve(
    listener,
    app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
)
.await
.unwrap();
```

El crate solo **emite** eventos de `tracing`: si no instalas un subscriber no se
imprime **nada**, sin error. `init_logging()` lo instala una vez al arrancar.

## `init_logging()`

Configura el subscriber global con:

- fecha **local** `dd-mm-yyyy hh:mm:ss` (si el offset local no se puede leer,
  cae a UTC);
- colores solo cuando stdout es una terminal y no está definido `NO_COLOR`;
- `RUST_LOG` como filtro, por defecto `info`;
- target `request` en todos los eventos, para apagarlos por separado:
  `RUST_LOG=info,request=off`.

Si quieres otro formato (JSON, otra fecha, enviar a un fichero), escribe tu
propio subscriber en el binario; `init_logging()` es solo el caso común.

Si nadie instala un subscriber, el primer request escribe un aviso por stderr
(no se puede detectar antes de emitir el primer evento). En builds `debug` ese
aviso además hace `panic`, para que lo veas al arrancar; en `release` solo
avisa y sigue.

## Configuración

```rust
LogConfig::default()                                  // Full, umbral 1000ms, color
LogConfig::minimal()                                  // sin latencia ni IP
LogConfig::build(LogMode::Full, Some(500), false)     // a mano
```

| Campo | Qué hace |
| --- | --- |
| `mode` | `Full` (estado, método, latencia, IP, URI) o `Minimal` (estado, método, URI) |
| `slow_req_threshold_ms` | Si la petición tarda más, emite un `WARN` aparte. `None` lo desactiva |
| `colors_enabled` | Pone ANSI dentro del mensaje. Ponlo en `false` si escribes a fichero |

## Ejemplo ejecutable

```bash
cargo run --example preview
```

Levanta una API en `127.0.0.1:3000` con rutas para ver 200, 500, 404 y una
petición lenta. Los `curl` están en la cabecera de
[examples/preview.rs](examples/preview.rs).

## Detalles

- **Niveles:** `INFO` para las peticiones normales, `ERROR` cuando la respuesta
  es 5xx (así `RUST_LOG=error` te deja solo los fallos del servidor), `WARN`
  para las peticiones lentas. Los 4xx siguen en `INFO`.
- **IP:** se usa el primer valor de `x-forwarded-for` si existe; si no, la IP
  del socket (requiere `ConnectInfo`); si no hay ninguna, `unknown`.
- **Peticiones lentas:** se emiten como `WARN` con target `request`, aparte de la
  línea de la petición.
- **No se registran** cuerpos ni cabeceras, a propósito: pueden llevar tokens y
  datos personales.
- **ANSI y ficheros:** el color se decide con `stdout.is_terminal()`. Redirigir
  a fichero, `journalctl` o `docker logs` (contenedor sin TTY) no es terminal,
  así que no hay ANSI. Si das TTY al contenedor (`docker run -t`, o
  `tty: true` en compose), sí habrá color. Para forzar logs limpios:
  `NO_COLOR=1` o `colors_enabled = false`.
