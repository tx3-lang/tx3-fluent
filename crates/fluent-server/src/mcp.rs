//! The MCP server: the catalog's tools, listed and called over any rmcp
//! transport.
//!
//! [`FluentHandler`] implements [`ServerHandler`] by hand, because its tools
//! come from the registrations loaded at startup rather than from code.
//! `tools/list` returns the [`ToolDescriptor`]s the request's [`ToolScope`]
//! can see, which [`Scoping`] chooses from the request's own principal;
//! `tools/call` dispatches by name:
//!
//! - a transaction tool → [`Engine::prepare`];
//! - `fluent_get_skill` → the registration's skill, as a [`SkillResult`];
//! - `fluent_inspect_address` → [`address::inspect`].
//!
//! A result carries the JSON value both as `structuredContent` and as one
//! text content. A [`FluentError`] is a tool result with `isError: true` and
//! the text `{"error": {code, message, details}}`, never a JSON-RPC error; only
//! a tool name no deployment defines is a protocol error. A transaction tool
//! of a deployment outside the request's scope fails as
//! `registration_unavailable`, and every
//! call whose scope refuses it fails as `unauthorized`. The server never
//! announces a change to the tool list (`list_changed: false`): a changed
//! selection shows on the client's next `tools/list`.
//!
//! Over HTTP there are no sessions: every request, `initialize` included,
//! gets its own handler from [`FluentHandler::for_request`], which takes the
//! [`Principal`] and scope from that request alone. Over stdio one handler
//! serves the whole connection.
//!
//! Transaction tools run under the handler's [`Limits`]: the request
//! principal's daily quota, the server-wide concurrency gate and the global
//! cutoff. Each tool call is traced in a `tool_call` span carrying the tool,
//! `sub_hash` (a SHA-256 prefix of the principal's `sub`), `registration`
//! (the deployment id), `tx`, the argument *names*, `outcome` (`ok` or the error code) and
//! `duration_ms`; never an argument value. A call to a tool the catalog does
//! not have is logged with outcome `unknown_tool`. Transaction tool calls are
//! also [measured](crate::metrics).
//!
//! Each `tools/list` answered is logged at `info` with `sub_hash` and the
//! listed tool names, so a principal's view of the catalog can be read back
//! from the logs.

use std::fmt::Write as _;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use fluent_core::catalog::{
    self, GET_SKILL_TOOL, INSPECT_ADDRESS_TOOL, SkillResult, ToolDescriptor,
};
use fluent_core::config::SelectionConfig;
use fluent_core::{Catalog, Deployment, Engine, FluentError, PrepareRequest, address};
use futures_util::FutureExt;
use futures_util::future::BoxFuture;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    InitializeRequestParams, InitializeResult, JsonObject, ListToolsResult, PaginatedRequestParams,
    ServerCapabilities, ServerConfig, Tool, ToolAnnotations, ToolsCapability,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use tracing::field::Empty;
use tracing::{Instrument, info, info_span, warn};

use crate::http::auth::Principal;
use crate::limits::Limits;
use crate::metrics;

/// The server name reported to clients.
pub const SERVER_NAME: &str = "tx3-fluent";

/// The longest [`INSTRUCTIONS`] may be, in characters.
pub const MAX_INSTRUCTIONS_LEN: usize = 512;

/// What the server tells the model about its tools, in `initialize`.
pub const INSTRUCTIONS: &str = "Tx3 Fluent prepares UNSIGNED Cardano transactions for \
    registered protocols. Before calling any protocol tool, call fluent_get_skill for that \
    protocol and follow it. Use fluent_inspect_address to derive credentials and check \
    networks. Tools never sign, submit, or move funds; the user must review and sign in their \
    wallet. If a required value is unavailable, say so instead of guessing.";

/// Selects the deployments one request can see. Transaction tools of any
/// other deployment are neither listed nor callable, and `fluent_get_skill`
/// neither finds a registration none of whose deployments is visible nor
/// describes the others.
pub trait ToolScope: Send + Sync + 'static {
    /// The ids (`{slug}/{profile}`) of the visible deployments, asked on
    /// every request; fails as [`FluentError::Unauthorized`] when the
    /// principal may see and call nothing.
    fn visible_deployments(&self) -> BoxFuture<'_, Result<Vec<String>, FluentError>>;
}

/// Chooses each request's [`ToolScope`] from the principal that made it.
pub trait Scoping: Send + Sync + 'static {
    /// The scope of a request `principal` made; `None` over stdio and without
    /// authentication. Failing fails the request.
    fn scope_for<'a>(
        &'a self,
        principal: Option<&'a Principal>,
    ) -> BoxFuture<'a, Result<Arc<dyn ToolScope>, FluentError>>;
}

/// The deployments `[[selections]]` lists, for every request: the scope of a
/// server without a user store.
#[derive(Debug, Clone)]
pub struct ConfiguredSelections {
    ids: Arc<[String]>,
}

impl ConfiguredSelections {
    /// Sees the deployments `selections` name in `catalog`.
    ///
    /// Fails as [`FluentError::RegistrationUnavailable`] when an entry names no
    /// eligible deployment, listing the eligible ones; the server does not
    /// start.
    pub fn new(
        selections: &[SelectionConfig],
        catalog: &Catalog,
    ) -> Result<ConfiguredSelections, FluentError> {
        let mut ids: Vec<String> = Vec::new();
        for selection in selections {
            let Some(deployment) = catalog.deployment(&selection.registration, &selection.profile)
            else {
                let eligible: Vec<String> = catalog.deployments().map(Deployment::id).collect();
                return Err(FluentError::RegistrationUnavailable {
                    registration: format!("{}/{}", selection.registration, selection.profile),
                    reason: format!(
                        "[[selections]] names no eligible deployment; eligible: {}",
                        if eligible.is_empty() {
                            "none".to_string()
                        } else {
                            eligible.join(", ")
                        }
                    ),
                });
            };
            let id = deployment.id();
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        Ok(ConfiguredSelections { ids: ids.into() })
    }

    /// Sees every eligible deployment in `catalog`, as tests and tools that
    /// need no selection do.
    pub fn all(catalog: &Catalog) -> ConfiguredSelections {
        ConfiguredSelections {
            ids: catalog.deployments().map(Deployment::id).collect(),
        }
    }
}

impl ToolScope for ConfiguredSelections {
    fn visible_deployments(&self) -> BoxFuture<'_, Result<Vec<String>, FluentError>> {
        std::future::ready(Ok(self.ids.to_vec())).boxed()
    }
}

impl Scoping for ConfiguredSelections {
    fn scope_for<'a>(
        &'a self,
        _principal: Option<&'a Principal>,
    ) -> BoxFuture<'a, Result<Arc<dyn ToolScope>, FluentError>> {
        let scope: Arc<dyn ToolScope> = Arc::new(self.clone());
        std::future::ready(Ok(scope)).boxed()
    }
}

/// The MCP server over one loaded [`Catalog`].
pub struct FluentHandler {
    catalog: Arc<Catalog>,
    engine: Arc<Engine>,
    scoping: Arc<dyn Scoping>,
    tools: Arc<[ToolDescriptor]>,
    limits: Limits,
    /// Who made the request this handler serves (over stdio, the first);
    /// `None` inside when nobody authenticated.
    principal: OnceLock<Option<Principal>>,
    /// What that principal sees.
    scope: OnceLock<Arc<dyn ToolScope>>,
}

impl FluentHandler {
    /// Builds the handler and computes the catalog's tools once. Its
    /// transaction tools are gated by the default `[limits]` and unmetered;
    /// see [`FluentHandler::with_limits`].
    ///
    /// Fails as [`catalog::all_tools`] does: when a registration's tools
    /// cannot be built or two tools share a name.
    pub fn new(
        catalog: Arc<Catalog>,
        engine: Arc<Engine>,
        scoping: Arc<dyn Scoping>,
    ) -> Result<FluentHandler, FluentError> {
        let tools = catalog::all_tools(&catalog)?.into();
        Ok(FluentHandler {
            catalog,
            engine,
            scoping,
            tools,
            limits: Limits::default(),
            principal: OnceLock::new(),
            scope: OnceLock::new(),
        })
    }

    /// Applies `limits` to transaction tools, in this handler and every
    /// request's.
    pub fn with_limits(self, limits: Limits) -> FluentHandler {
        FluentHandler { limits, ..self }
    }

    /// A handler for one HTTP request: the same catalog, engine, scoping,
    /// tools and limits, and no principal or scope yet.
    pub fn for_request(&self) -> FluentHandler {
        FluentHandler {
            catalog: Arc::clone(&self.catalog),
            engine: Arc::clone(&self.engine),
            scoping: Arc::clone(&self.scoping),
            tools: Arc::clone(&self.tools),
            limits: self.limits.clone(),
            principal: OnceLock::new(),
            scope: OnceLock::new(),
        }
    }

    /// Who made the request this handler serves: `None` before it, over
    /// stdio and when the server authenticates nobody.
    pub fn principal(&self) -> Option<&Principal> {
        self.principal.get().and_then(Option::as_ref)
    }

    /// Takes the principal from the request's own authentication and chooses
    /// its scope. Over HTTP each handler serves exactly one request; over
    /// stdio nobody authenticates, so the first request's binding holds.
    async fn establish(&self, context: &RequestContext<RoleServer>) -> Result<(), ErrorData> {
        let _ = self.principal.set(request_principal(context));
        if self.scope.get().is_none() {
            let scope = self
                .scoping
                .scope_for(self.principal())
                .await
                .map_err(|err| {
                    warn!(code = %err.code(), "choosing the request's scope failed: {err}");
                    ErrorData::internal_error("the account's tools are unavailable", None)
                })?;
            let _ = self.scope.set(scope);
        }
        Ok(())
    }

    /// Every tool of the catalog, whoever can see it.
    pub fn tools(&self) -> &[ToolDescriptor] {
        &self.tools
    }

    /// The deployment ids this handler's scope shows; nothing before its
    /// request.
    async fn visible_deployments(&self) -> Result<Vec<String>, FluentError> {
        match self.scope.get() {
            Some(scope) => scope.visible_deployments().await,
            None => Err(FluentError::Unauthorized),
        }
    }

    /// The tools this handler's principal can see: the fixed tools, then the
    /// transaction tools of the visible deployments. Nothing when the scope
    /// refuses the principal.
    pub async fn visible_tools(&self) -> Result<Vec<&ToolDescriptor>, FluentError> {
        let visible = match self.visible_deployments().await {
            Ok(visible) => visible,
            Err(FluentError::Unauthorized) => return Ok(Vec::new()),
            Err(err) => return Err(err),
        };
        Ok(self
            .tools
            .iter()
            .filter(|tool| match tool.deployment_id() {
                None => true,
                Some(id) => visible.contains(&id),
            })
            .collect())
    }

    /// Calls tool `name`; `None` when no deployment defines it. A tool
    /// outside the request's scope fails as
    /// [`FluentError::RegistrationUnavailable`]; a transaction tool runs
    /// under the handler's [`Limits`], counted against the request's
    /// principal.
    pub async fn call(
        &self,
        name: &str,
        args: Map<String, Value>,
    ) -> Option<Result<Value, FluentError>> {
        let tool = self.tools.iter().find(|t| t.name == name)?;
        let visible = match self.visible_deployments().await {
            Ok(visible) => visible,
            Err(err) => return Some(Err(err)),
        };
        if let Some(id) = tool.deployment_id()
            && !visible.contains(&id)
        {
            return Some(Err(FluentError::RegistrationUnavailable {
                registration: id,
                reason: "it is not selected for this account, or changed since it was \
                         selected; select it again"
                    .to_string(),
            }));
        }
        let result = match (&tool.registration_slug, &tool.profile, &tool.tx_name) {
            (Some(slug), Some(profile), Some(tx)) => {
                let preparation = self.engine.prepare(PrepareRequest {
                    registration: slug.clone(),
                    profile: profile.clone(),
                    tx: tx.clone(),
                    args: Value::Object(args),
                });
                let sub = self.principal().map(|p| p.sub.as_str());
                self.limits.apply(sub, preparation).await.and_then(to_json)
            }
            _ if name == GET_SKILL_TOOL => only_string_arg(&args, "protocol")
                .and_then(|p| self.skill(p, &visible).and_then(to_json)),
            _ if name == INSPECT_ADDRESS_TOOL => only_string_arg(&args, "address")
                .and_then(|a| address::inspect(a).and_then(to_json)),
            _ => Err(FluentError::internal(format!(
                "tool `{name}` has no implementation"
            ))),
        };
        Some(result)
    }

    /// The skill of the registration `protocol` names, a slug or a
    /// `scope/name` that exactly one registration with a visible deployment
    /// serves, describing its visible deployments.
    fn skill(&self, protocol: &str, visible: &[String]) -> Result<SkillResult, FluentError> {
        let visible_of = |slug: &str| -> Vec<&Deployment> {
            self.catalog
                .deployments_of(slug)
                .filter(|d| visible.contains(&d.id()))
                .collect()
        };
        let registrations: Vec<_> = self
            .catalog
            .iter()
            .filter(|r| !visible_of(r.slug()).is_empty())
            .collect();

        if let Some(registration) = registrations.iter().find(|r| r.slug() == protocol) {
            return catalog::skill_result(registration, &visible_of(registration.slug()));
        }
        let matching: Vec<_> = registrations
            .iter()
            .filter(|r| {
                let p = &r.manifest().protocol;
                format!("{}/{}", p.scope, p.name) == protocol
            })
            .collect();
        match matching.as_slice() {
            [] => Err(FluentError::UnknownProtocol {
                protocol: protocol.to_string(),
            }),
            [registration] => catalog::skill_result(registration, &visible_of(registration.slug())),
            several => Err(FluentError::InvalidArguments {
                reason: format!(
                    "protocol {protocol} has several registrations; name one by slug: {}",
                    several
                        .iter()
                        .map(|r| r.slug())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                arguments: vec!["protocol".to_string()],
                violations: Vec::new(),
            }),
        }
    }
}

impl ServerHandler for FluentHandler {
    fn get_info(&self) -> ServerConfig {
        // No session outlives its request, so a list change has nobody to
        // reach: the client sees it on its next `tools/list`.
        let mut tools = ToolsCapability::default();
        tools.list_changed = Some(false);
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools_with(tools)
                .build(),
        )
        .with_server_info(Implementation::new(SERVER_NAME, env!("CARGO_PKG_VERSION")))
        .with_instructions(INSTRUCTIONS)
    }

    async fn initialize(
        &self,
        request: InitializeRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<InitializeResult, ErrorData> {
        self.establish(&context).await?;
        context.peer.set_peer_info(request.clone());
        self.negotiate_initialize(&request)
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        self.establish(&context).await?;
        let tools = self.visible_tools().await.map_err(|err| {
            warn!(code = %err.code(), "listing the account's tools failed: {err}");
            ErrorData::internal_error("the account's tools are unavailable", None)
        })?;
        info!(
            sub_hash = self.principal().map(|p| sub_hash(&p.sub)),
            tools = %tools.iter().map(|t| t.name.as_str()).collect::<Vec<_>>().join(","),
            count = tools.len(),
            "listed the session's tools"
        );
        Ok(ListToolsResult::with_all_items(
            tools.into_iter().map(to_tool).collect(),
        ))
    }

    /// Any tool of the catalog: the transport reads input schemas through a
    /// handler that serves no request.
    fn get_tool(&self, name: &str) -> Option<Tool> {
        self.tools.iter().find(|t| t.name == name).map(to_tool)
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        self.establish(&context).await?;
        let name = request.name.as_ref();
        let args = request.arguments.unwrap_or_default();
        let descriptor = self.tools.iter().find(|t| t.name == name);
        let (registration, tx) = descriptor
            .map(|d| (d.deployment_id(), d.tx_name.as_deref()))
            .unwrap_or_default();
        // Identifiers and argument names only: never an argument value.
        let span = info_span!(
            "tool_call",
            tool = %name,
            sub_hash = Empty,
            registration = Empty,
            tx = Empty,
            arguments = %args.keys().map(String::as_str).collect::<Vec<_>>().join(","),
            outcome = Empty,
            duration_ms = Empty,
        );
        if let Some(principal) = self.principal() {
            span.record("sub_hash", sub_hash(&principal.sub));
        }
        if let (Some(registration), Some(tx)) = (&registration, tx) {
            span.record("registration", registration.as_str());
            span.record("tx", tx);
        }

        let started = Instant::now();
        let Some(result) = self.call(name, args).instrument(span.clone()).await else {
            let outcome = "unknown_tool";
            span.record("outcome", outcome);
            span.record("duration_ms", 0_u64);
            span.in_scope(|| info!(tool = %name, outcome, "unknown tool"));
            return Err(ErrorData::invalid_params(
                format!("unknown tool `{name}`"),
                None,
            ));
        };
        let elapsed = started.elapsed();
        let outcome = match &result {
            Ok(_) => "ok",
            Err(err) => err.code().as_str(),
        };
        let duration_ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
        span.record("outcome", outcome);
        span.record("duration_ms", duration_ms);
        if let (Some(registration), Some(tx)) = (&registration, tx) {
            metrics::prepared(registration, tx, outcome, elapsed);
        }
        let result = span.in_scope(|| match result {
            Ok(value) => {
                info!(tool = %name, outcome, duration_ms, "tool call succeeded");
                CallToolResult::structured(value)
            }
            Err(err) => {
                info!(tool = %name, code = %err.code(), outcome, duration_ms, "tool call failed");
                CallToolResult::error(vec![ContentBlock::text(error_json(&err).to_string())])
            }
        });
        Ok(result.into())
    }
}

/// The principal authentication attached to the HTTP request behind
/// `context`; `None` over stdio or without authentication.
pub fn request_principal(context: &RequestContext<RoleServer>) -> Option<Principal> {
    context
        .extensions
        .get::<http::request::Parts>()
        .and_then(|parts| parts.extensions.get::<Principal>())
        .cloned()
}

/// The first 12 hex digits of the SHA-256 of `sub`: enough to follow one
/// user through the logs without naming them.
pub fn sub_hash(sub: &str) -> String {
    let digest = Sha256::digest(sub.as_bytes());
    digest.iter().take(6).fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

/// A [`FluentError`] as `{"error": {code, message, details}}`; `details` is
/// left out when there are none.
pub fn error_json(err: &FluentError) -> Value {
    let mut error = json!({ "code": err.code(), "message": err.message() });
    if let Some(details) = err.details() {
        error["details"] = details;
    }
    json!({ "error": error })
}

/// A descriptor as an rmcp [`Tool`].
fn to_tool(descriptor: &ToolDescriptor) -> Tool {
    let hints = descriptor.annotations;
    Tool::new(
        descriptor.name.clone(),
        descriptor.description.clone(),
        Arc::new(object(&descriptor.input_schema)),
    )
    .with_title(descriptor.title.clone())
    .with_raw_output_schema(Arc::new(object(&descriptor.output_schema)))
    .with_annotations(ToolAnnotations::from_raw(
        None,
        Some(hints.read_only_hint),
        Some(hints.destructive_hint),
        Some(hints.idempotent_hint),
        Some(hints.open_world_hint),
    ))
}

/// A schema's top-level object; the catalog only builds object schemas.
fn object(schema: &Value) -> JsonObject {
    schema.as_object().cloned().unwrap_or_default()
}

/// The one string argument `name` of a fixed tool; any other argument is
/// rejected, as its input schema does.
fn only_string_arg<'a>(args: &'a Map<String, Value>, name: &str) -> Result<&'a str, FluentError> {
    let invalid = |reason: String, argument: &str| FluentError::InvalidArguments {
        reason,
        arguments: vec![argument.to_string()],
        violations: Vec::new(),
    };
    if let Some(other) = args.keys().find(|key| *key != name) {
        return Err(invalid(format!("unknown argument `{other}`"), other));
    }
    match args.get(name) {
        Some(Value::String(value)) => Ok(value),
        Some(_) => Err(invalid(format!("`{name}` must be a string"), name)),
        None => Err(invalid(format!("missing required argument `{name}`"), name)),
    }
}

fn to_json(value: impl serde::Serialize) -> Result<Value, FluentError> {
    serde_json::to_value(value).map_err(FluentError::internal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instructions_fit_the_limit() {
        let len = INSTRUCTIONS.chars().count();
        assert!(len <= MAX_INSTRUCTIONS_LEN, "{len} characters");
    }

    #[test]
    fn instructions_read_as_one_paragraph() {
        assert!(!INSTRUCTIONS.contains("  "), "{INSTRUCTIONS}");
        assert!(INSTRUCTIONS.starts_with("Tx3 Fluent prepares UNSIGNED"));
        assert!(INSTRUCTIONS.ends_with("say so instead of guessing."));
    }
}
