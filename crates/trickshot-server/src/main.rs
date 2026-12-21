//! trickshot — fast screenshot-as-API backed by an always-warm headless Chrome
//! driven over the DevTools Protocol (CDP).

mod chrome;
mod config;
mod egress;
mod error;
mod handlers;
mod keys;
mod rate_limit;
mod socks;
mod ssrf;
mod tunnel;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::routing::get;
use clap::Parser;
use notify::event::EventKind;
use notify::{RecursiveMode, Watcher};
use tower_http::trace::TraceLayer;
use tracing_subscriber::prelude::*;
use tracing_subscriber::{EnvFilter, fmt};

use crate::chrome::{Chrome, ChromeConfig};
use crate::config::{Cli, Cmd, Config};
use crate::egress::EgressGuard;
use crate::keys::{KeyStore, Role};
use crate::rate_limit::RateLimiter;
use crate::tunnel::TunnelRegistry;

/// Shared application state handed to every handler.
pub struct AppState {
    pub config: Config,
    pub chrome: Arc<Chrome>,
    pub keys: Arc<KeyStore>,
    pub tunnels: Arc<TunnelRegistry>,
    _egress: EgressGuard,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::registry()
        .with(log_filter(std::env::var(EnvFilter::DEFAULT_ENV).ok().as_deref()))
        .with(fmt::layer())
        .init();

    let cli = Cli::parse();
    match cli.cmd {
        Some(Cmd::Keys { cmd }) => {
            // Key management runs without booting Chrome. Resolve the file from
            // the same flag/env the server uses.
            keys::run(&cmd, &cli.serve.keys_file)?;
            Ok(())
        }
        Some(Cmd::Serve(config)) => serve(config).await,
        None => serve(cli.serve).await,
    }
}

/// chromiumoxide's generated CDP schema lags Chromium, so every message it cannot
/// decode is a WARN while renders still succeed. The quiet directive goes first so
/// a `RUST_LOG` directive for the same target replaces it.
const QUIET_CDP: &str = "chromiumoxide::handler=error";

fn log_filter(rust_log: Option<&str>) -> EnvFilter {
    let user = rust_log.filter(|s| !s.trim().is_empty()).unwrap_or("info");
    EnvFilter::try_new(format!("{QUIET_CDP},{user}"))
        .unwrap_or_else(|_| EnvFilter::new(format!("{QUIET_CDP},info")))
}

async fn serve(config: Config) -> anyhow::Result<()> {
    tracing::info!(bind = %config.bind, "starting trickshot");

    let tunnels = TunnelRegistry::new();
    let keys = setup_keys(&config, &tunnels)?;

    let egress = EgressGuard::start(egress::policy(config.allow_private_targets)).await?;
    let chrome_cfg = ChromeConfig {
        bin: config.chrome_bin.clone(),
        width: config.default_width,
        height: config.default_height,
        max_concurrency: config.chrome_max_concurrency,
        sandbox: !config.chrome_no_sandbox,
        egress_proxy: egress.proxy_server(),
    };
    let chrome = Chrome::start(&chrome_cfg).await?;

    let bind = config.bind.clone();
    let state = Arc::new(AppState { config, chrome, keys, tunnels, _egress: egress });

    let app = build_router(state);

    let listener = tokio::net::TcpListener::bind(&bind).await?;
    tracing::info!(addr = %bind, "listening");
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await?;
    Ok(())
}

/// Load the key store, bootstrap the first admin key if needed, and start its
/// hot-reload tasks.
fn setup_keys(config: &Config, tunnels: &Arc<TunnelRegistry>) -> anyhow::Result<Arc<KeyStore>> {
    let keys = KeyStore::load(config.keys_file.clone())?;
    bootstrap_admin(&keys, config)?;
    if !keys.has_enabled_keys() {
        tracing::warn!(
            path = %config.keys_file.display(),
            "no enabled api keys — /shot will reject every request"
        );
    }
    spawn_key_reloaders(keys.clone(), tunnels.clone());
    Ok(keys)
}

/// Ensure at least one enabled `admin` key exists so remote `ts` management
/// works with no `kubectl exec`. If `TRICKSHOT_BOOTSTRAP_ADMIN_KEY` is set, seed
/// it; otherwise mint one and log a one-time secret. No-op once an admin key
/// already exists.
fn bootstrap_admin(keys: &Arc<KeyStore>, config: &Config) -> anyhow::Result<()> {
    if keys.has_admin_key() {
        return Ok(());
    }
    if let Some(secret) = &config.bootstrap_admin_key {
        let info = keys.create_with_secret("bootstrap", Role::Admin, secret)?;
        tracing::info!(key_id = %info.id, "seeded bootstrap admin key from TRICKSHOT_BOOTSTRAP_ADMIN_KEY");
    } else {
        let (info, secret) = keys.create("bootstrap", Role::Admin)?;
        tracing::warn!(
            key_id = %info.id,
            "no admin key found and TRICKSHOT_BOOTSTRAP_ADMIN_KEY unset — minted a one-time \
             bootstrap admin key. Save this secret now (shown once): {secret}"
        );
    }
    Ok(())
}

/// Whether a notify event should trigger a key-store reload: it must touch the
/// keys file itself (we watch the parent dir, so unrelated siblings churn too)
/// and be a create/modify/remove — access/metadata-only noise is ignored.
fn is_relevant_key_event(event: &notify::Event, keys_path: &std::path::Path) -> bool {
    let touches_keys_file = event.paths.iter().any(|p| p == keys_path);
    let meaningful =
        matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_));
    touches_keys_file && meaningful
}

/// Reload the key store, then close tunnels whose key was revoked.
async fn reload_keys(keys: &KeyStore, tunnels: &TunnelRegistry, source: &str) {
    match keys.reload() {
        Ok(()) => tunnels.retain_owners(|k| keys.is_enabled(k)).await,
        Err(e) => tracing::warn!(error = %e, source, "key reload failed"),
    }
}

/// Hot-reload the key store on SIGHUP and on file modification, so the CLI can
/// add/revoke keys without restarting the server.
fn spawn_key_reloaders(keys: Arc<KeyStore>, tunnels: Arc<TunnelRegistry>) {
    // SIGHUP → reload.
    let sighup_keys = keys.clone();
    let sighup_tunnels = tunnels.clone();
    tokio::spawn(async move {
        let mut sig = match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::hangup()) {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!(error = %e, "cannot install SIGHUP handler; reload via signal disabled");
                return;
            }
        };
        while sig.recv().await.is_some() {
            reload_keys(&sighup_keys, &sighup_tunnels, "sighup").await;
        }
    });

    // File-modification watch (best-effort) → reload via a debounced channel.
    // We watch the parent directory (so rename-into-place / atomic saves are
    // seen) but only forward events that touch the keys file itself with a
    // meaningful kind — k8s-mounted dirs emit a steady stream of unrelated fs
    // events that would otherwise drive a reload every ~200ms.
    let keys_path = keys.path().to_path_buf();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<()>();
    let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(event) = res
            && is_relevant_key_event(&event, &keys_path)
        {
            let _ = tx.send(());
        }
    });
    match watcher {
        Ok(mut watcher) => {
            // Watch the parent dir so rename-into-place (atomic save) is seen.
            let target = keys
                .path()
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map_or_else(|| keys.path().to_path_buf(), std::path::Path::to_path_buf);
            if let Err(e) = watcher.watch(&target, RecursiveMode::NonRecursive) {
                tracing::warn!(error = %e, "cannot watch keys file; file-change reload disabled");
                return;
            }
            tokio::spawn(async move {
                // Keep the watcher alive for the task's lifetime.
                let _watcher = watcher;
                while rx.recv().await.is_some() {
                    // Debounce a burst of fs events.
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    while rx.try_recv().is_ok() {}
                    reload_keys(&keys, &tunnels, "watch").await;
                }
            });
        }
        Err(e) => {
            tracing::warn!(error = %e, "cannot create file watcher; file-change reload disabled");
        }
    }
}

fn build_router(state: Arc<AppState>) -> Router {
    use axum::routing::{delete, post};

    let authed = Router::new()
        .route("/shot", get(handlers::shot))
        .route("/tunnel", get(handlers::tunnel))
        // Auth guard on /shot and /tunnel; /health stays open.
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            handlers::require_api_key,
        ));

    // Admin key-management API: require_api_key (401) then require_admin (403).
    let admin = Router::new()
        .route("/admin/keys", post(handlers::admin_create_key).get(handlers::admin_list_keys))
        .route("/admin/keys/{id}", delete(handlers::admin_delete_key))
        .route("/admin/keys/{id}/disable", post(handlers::admin_disable_key))
        .route("/admin/keys/{id}/enable", post(handlers::admin_enable_key))
        .route("/admin/keys/{id}/role", post(handlers::admin_set_role))
        .route_layer(axum::middleware::from_fn(handlers::require_admin))
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            handlers::require_api_key,
        ));

    let limiter = Arc::new(RateLimiter::new(
        state.config.rate_limit_per_sec,
        state.config.rate_limit_burst,
        state.config.trust_x_forwarded_for,
    ));

    protect(authed.merge(admin), limiter)
        .route("/health", get(handlers::health))
        .route("/healthz", get(handlers::health))
        .route("/version", get(handlers::version))
        // Per-request access log; enable with `tower_http=debug` in RUST_LOG.
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

const MAX_BODY_BYTES: usize = 64 * 1024;

/// Rate-limit and body-cap every route of `router`.
fn protect<S: Clone + Send + Sync + 'static>(
    router: Router<S>,
    limiter: Arc<RateLimiter>,
) -> Router<S> {
    router
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(axum::middleware::from_fn_with_state(limiter, rate_limit::enforce))
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode, header};
    use axum::routing::post;
    use tower::ServiceExt;

    use super::*;

    fn cdp_levels_logged(rust_log: Option<&str>) -> Vec<tracing::Level> {
        use std::sync::Mutex;
        use tracing_subscriber::layer::Context;

        struct Capture(Arc<Mutex<Vec<tracing::Level>>>);
        impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Capture {
            fn on_event(&self, ev: &tracing::Event<'_>, _: Context<'_, S>) {
                if ev.metadata().target() == "chromiumoxide::handler" {
                    self.0.lock().unwrap().push(*ev.metadata().level());
                }
            }
        }

        let seen = Arc::new(Mutex::new(Vec::new()));
        let sub =
            tracing_subscriber::registry().with(log_filter(rust_log)).with(Capture(seen.clone()));
        tracing::subscriber::with_default(sub, || {
            tracing::warn!(target: "chromiumoxide::handler", "WS Invalid message");
            tracing::error!(target: "chromiumoxide::handler", "boom");
        });
        Arc::try_unwrap(seen).unwrap().into_inner().unwrap()
    }

    #[test]
    fn cdp_handler_warnings_are_dropped_unless_rust_log_targets_them() {
        use tracing::Level;
        assert_eq!(cdp_levels_logged(None), [Level::ERROR]);
        assert_eq!(cdp_levels_logged(Some("info")), [Level::ERROR]);
        assert_eq!(cdp_levels_logged(Some("debug")), [Level::ERROR]);
        assert_eq!(cdp_levels_logged(Some("not a = filter!!")), [Level::ERROR]);
        assert_eq!(
            cdp_levels_logged(Some("info,chromiumoxide::handler=warn")),
            [Level::WARN, Level::ERROR]
        );
        assert_eq!(cdp_levels_logged(Some("chromiumoxide::handler=off")), [Level::ERROR; 0]);
    }

    fn app(per_sec: u32, burst: u32) -> Router {
        let limited = Router::new()
            .route("/shot", get(|| async { "png" }))
            .route("/admin/keys", post(|body: String| async move { body.len().to_string() }));
        protect(limited, Arc::new(RateLimiter::new(per_sec, burst, true)))
            .route("/health", get(|| async { "ok" }))
            .route("/version", get(handlers::version))
    }

    fn get_from(path: &str, client: &str) -> Request<Body> {
        Request::get(path).header("x-forwarded-for", client).body(Body::empty()).unwrap()
    }

    async fn status(app: &Router, req: Request<Body>) -> StatusCode {
        app.clone().oneshot(req).await.unwrap().status()
    }

    #[tokio::test(start_paused = true)]
    async fn limited_routes_answer_429_per_forwarded_client_and_refill() {
        let app = app(1, 2);
        let a = "198.51.100.1, 203.0.113.7";
        assert_eq!(status(&app, get_from("/shot", a)).await, StatusCode::OK);
        assert_eq!(status(&app, get_from("/shot", a)).await, StatusCode::OK);
        let resp = app.clone().oneshot(get_from("/shot", a)).await.unwrap();
        assert_eq!(resp.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(resp.headers()[header::RETRY_AFTER], "1");

        assert_eq!(status(&app, get_from("/shot", "203.0.113.8")).await, StatusCode::OK);
        assert_eq!(status(&app, get_from("/health", a)).await, StatusCode::OK);
        assert_eq!(status(&app, get_from("/version", a)).await, StatusCode::OK);

        tokio::time::advance(Duration::from_secs(1)).await;
        assert_eq!(status(&app, get_from("/shot", a)).await, StatusCode::OK);
    }

    #[tokio::test]
    async fn zero_rate_disables_the_limit() {
        let app = app(0, 1);
        for _ in 0..5 {
            assert_eq!(status(&app, get_from("/shot", "203.0.113.7")).await, StatusCode::OK);
        }
    }

    #[tokio::test]
    async fn oversized_request_body_is_rejected() {
        let app = app(0, 1);
        let post =
            |len: usize| Request::post("/admin/keys").body(Body::from(vec![b'x'; len])).unwrap();
        assert_eq!(status(&app, post(MAX_BODY_BYTES)).await, StatusCode::OK);
        assert_eq!(status(&app, post(MAX_BODY_BYTES + 1)).await, StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn version_reports_the_crate_version() {
        let resp = app(0, 1).oneshot(get_from("/version", "203.0.113.7")).await.unwrap();
        let body = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v, serde_json::json!({ "version": env!("CARGO_PKG_VERSION") }));
    }
}
