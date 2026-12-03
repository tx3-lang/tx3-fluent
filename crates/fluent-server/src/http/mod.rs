//! The Streamable HTTP transport: the [`FluentHandler`] at `/mcp`, behind
//! [`auth`].
//!
//! | Route | Authenticated | Serves |
//! |---|---|---|
//! | `POST /mcp` | yes | MCP over Streamable HTTP, one [`FluentHandler`] per request |
//! | `GET /healthz` | no | `{"status": "ok", "version": …}` |
//! | `GET /.well-known/oauth-protected-resource` | no | RFC 9728 metadata, `oidc` mode only |
//! | `GET /metrics` | [`MetricsAccess`] | the [service measurements](crate::metrics) |
//!
//! With a [`Site`], its routes are served too.
//!
//! Requests are served without sessions: each one is authenticated, scoped
//! and limited on its own, so a restart is invisible to clients. `GET` and
//! `DELETE` on `/mcp` are `405`. A request body may be at most
//! [`MAX_BODY_BYTES`]. The `Host` header must name a loopback address, the
//! listen address or the public URL's host.

pub mod auth;

use std::future::Future;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use axum::extract::{ConnectInfo, State};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router, middleware};
use fluent_core::Config;
use http::{HeaderMap, HeaderValue, StatusCode, header};
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use serde_json::json;
use subtle::ConstantTimeEq;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

use crate::mcp::FluentHandler;
use crate::metrics::{self, Metrics};
use crate::site::Site;
use auth::{Authenticator, METADATA_PATH};

/// The largest request body accepted, in bytes.
pub const MAX_BODY_BYTES: usize = 256 * 1024;

/// A bound HTTP server, not yet serving.
pub struct HttpServer {
    listener: TcpListener,
    router: Router,
    cancel: CancellationToken,
    cutoff: Duration,
}

impl HttpServer {
    /// Binds `[server].listen` and builds the routes for `handler`.
    ///
    /// Fails before binding when `auth.mode = "none"` and the listen address
    /// is not loopback, when the authenticator cannot be built (see
    /// [`Authenticator::new`]), or when `server.metrics_token_env` names an
    /// unset variable.
    pub async fn bind(config: &Config, handler: FluentHandler) -> anyhow::Result<HttpServer> {
        HttpServer::bind_with_site(config, handler, None).await
    }

    /// Binds as [`HttpServer::bind`] does and also serves `site`'s routes
    /// when there is one.
    pub async fn bind_with_site(
        config: &Config,
        handler: FluentHandler,
        site: Option<Site>,
    ) -> anyhow::Result<HttpServer> {
        let listen = config.server.listen;
        let public_url = config.server.public_url.as_deref();
        let auth = Authenticator::new(&config.auth, public_url)?;
        if auth.is_open() && !listen.ip().is_loopback() {
            anyhow::bail!(
                "refusing to serve {listen} with auth.mode = \"none\": \
                 bind a loopback address or configure authentication"
            );
        }

        let metrics = MetricsAccess::new(config, &auth)?;
        let cancel = CancellationToken::new();
        let router = router(
            handler,
            auth,
            metrics,
            allowed_hosts(listen, public_url),
            cancel.clone(),
        );
        let router = match site {
            Some(site) => router.merge(site.router()),
            None => router,
        };
        let listener = TcpListener::bind(listen)
            .await
            .with_context(|| format!("binding {listen}"))?;
        Ok(HttpServer {
            listener,
            router,
            cancel,
            cutoff: Duration::from_secs(config.limits.global_cutoff_secs),
        })
    }

    /// The address actually bound, which differs from the configured one
    /// when that asked for port 0.
    pub fn local_addr(&self) -> std::io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    /// Serves until `shutdown` completes, then stops accepting requests and
    /// waits for those in flight; any still running after
    /// `limits.global_cutoff_secs` are cancelled.
    pub async fn run(
        self,
        shutdown: impl Future<Output = ()> + Send + 'static,
    ) -> anyhow::Result<()> {
        let cancel = self.cancel;
        let cutoff = self.cutoff;
        let app = self
            .router
            .into_make_service_with_connect_info::<SocketAddr>();
        axum::serve(self.listener, app)
            .with_graceful_shutdown(async move {
                shutdown.await;
                tokio::spawn(async move {
                    tokio::time::sleep(cutoff).await;
                    cancel.cancel();
                });
            })
            .await
            .context("serving HTTP")
    }
}

/// The routes: `/mcp` behind `auth`, `/metrics` behind `metrics`, then the
/// public ones. Installs the [metrics recorder](metrics::install). The
/// router must be served with `ConnectInfo<SocketAddr>`.
pub fn router(
    handler: FluentHandler,
    auth: Authenticator,
    metrics: MetricsAccess,
    allowed_hosts: Vec<String>,
    cancel: CancellationToken,
) -> Router {
    let auth = Arc::new(auth);
    let handler = Arc::new(handler);
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_allowed_hosts(allowed_hosts)
        .with_max_request_body_bytes(MAX_BODY_BYTES)
        .with_cancellation_token(cancel);
    let mcp = StreamableHttpService::new(
        move || Ok(handler.for_request()),
        Arc::new(NeverSessionManager::default()),
        config,
    );

    let protected = Router::new()
        .route_service("/mcp", mcp)
        // Only `/mcp`: an unknown path is `404`, not an authentication
        // challenge.
        .route_layer(middleware::from_fn_with_state(
            Arc::clone(&auth),
            auth::require_auth,
        ));
    Router::new()
        .route("/healthz", get(healthz))
        .route(METADATA_PATH, get(metadata))
        // RFC 9728 §3.1: the metadata of resource `/mcp` may also be looked
        // up with the resource's path appended.
        .route(&format!("{METADATA_PATH}/mcp"), get(metadata))
        .with_state(auth)
        .route("/metrics", get(serve_metrics).with_state(Arc::new(metrics)))
        .merge(protected)
}

/// Who may read `GET /metrics`: a direct loopback caller, or a caller
/// presenting `server.metrics_token_env`'s token or, in `token` mode, the
/// API token. A request carrying `Forwarded` or `X-Forwarded-For` came
/// through a proxy, so its loopback peer vouches for nobody.
pub struct MetricsAccess {
    tokens: Vec<Vec<u8>>,
    metrics: &'static Metrics,
}

impl MetricsAccess {
    /// The access rule `config` and `auth` imply; installs the recorder.
    ///
    /// Fails when `server.metrics_token_env` names an unset or empty
    /// variable.
    pub fn new(config: &Config, auth: &Authenticator) -> anyhow::Result<MetricsAccess> {
        let mut tokens = Vec::new();
        if let Some(secret) = &config.server.metrics_token_env {
            let token = secret.value().unwrap_or_default();
            anyhow::ensure!(
                !token.is_empty(),
                "server.metrics_token_env names {}, which is unset or empty",
                secret.var()
            );
            tokens.push(token.as_bytes().to_vec());
        }
        tokens.extend(auth.api_token().map(<[u8]>::to_vec));
        Ok(MetricsAccess {
            tokens,
            metrics: metrics::install(),
        })
    }

    fn allows(&self, peer: SocketAddr, headers: &HeaderMap) -> bool {
        let proxied =
            headers.contains_key(header::FORWARDED) || headers.contains_key("x-forwarded-for");
        if peer.ip().is_loopback() && !proxied {
            return true;
        }
        let Some(token) = headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(auth::bearer)
        else {
            return false;
        };
        self.tokens
            .iter()
            .any(|expected| bool::from(token.as_bytes().ct_eq(expected)))
    }
}

async fn serve_metrics(
    State(access): State<Arc<MetricsAccess>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if !access.allows(peer, &headers) {
        tracing::info!("metrics request rejected");
        return (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"))],
        )
            .into_response();
    }
    (
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/plain; version=0.0.4; charset=utf-8"),
        )],
        access.metrics.render(),
    )
        .into_response()
}

/// The `Host` values the MCP endpoint accepts: loopback names, the listen
/// address unless it is unspecified, and the public URL's host.
fn allowed_hosts(listen: SocketAddr, public_url: Option<&str>) -> Vec<String> {
    let mut hosts: Vec<String> = ["localhost", "127.0.0.1", "::1"]
        .into_iter()
        .map(String::from)
        .collect();
    if !listen.ip().is_unspecified() && !listen.ip().is_loopback() {
        hosts.push(listen.ip().to_string());
    }
    if let Some(host) = public_url.and_then(url_host) {
        hosts.push(host.to_string());
    }
    hosts
}

/// The host of an `http(s)://` URL, without port or brackets.
fn url_host(url: &str) -> Option<&str> {
    let rest = url.split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = match authority.strip_prefix('[') {
        Some(bracketed) => bracketed.split(']').next()?,
        None => authority.split(':').next()?,
    };
    (!host.is_empty()).then_some(host)
}

async fn healthz() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION") }))
}

async fn metadata(State(auth): State<Arc<Authenticator>>) -> Response {
    match auth.metadata() {
        Some(metadata) => Json(metadata.clone()).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Completes on SIGTERM or Ctrl-C.
pub async fn shutdown_signal() {
    let interrupt = async {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = interrupt => tracing::info!("interrupted; shutting down"),
        () = terminate => tracing::info!("SIGTERM received; shutting down"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_host_strips_scheme_port_and_path() {
        assert_eq!(url_host("https://fluent.tx3.land"), Some("fluent.tx3.land"));
        assert_eq!(url_host("http://example.com:8080/x"), Some("example.com"));
        assert_eq!(url_host("http://[::1]:80/"), Some("::1"));
        assert_eq!(url_host("fluent.tx3.land"), None);
    }

    #[test]
    fn allowed_hosts_add_the_listen_address_and_public_host() {
        let listen: SocketAddr = "10.0.0.5:8080".parse().unwrap();
        let hosts = allowed_hosts(listen, Some("https://fluent.tx3.land/"));
        assert!(hosts.contains(&"10.0.0.5".to_string()));
        assert!(hosts.contains(&"fluent.tx3.land".to_string()));

        let any: SocketAddr = "0.0.0.0:8080".parse().unwrap();
        assert!(!allowed_hosts(any, None).contains(&"0.0.0.0".to_string()));
    }
}
