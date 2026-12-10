//! `fluent serve --http` with `oidc` authentication and a `[store]`, in
//! process: each user sees and calls only the deployments they selected, at
//! the revision they selected; revocation and restarts. The server keeps no
//! sessions, so every request is scoped by its own token.

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use common::*;
use fluent_core::catalog::{self, ToolDescriptor};
use fluent_core::registration::load;
use fluent_core::{Catalog, Engine};
use fluent_server::mcp::FluentHandler;
use fluent_server::store::{Select, SelectionStatus, Store, UserScopes};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// Deployments, as `(slug, profile)`.
const STRIKE: (&str, &str) = ("strike_staking", "mainnet");
const STRIKE_PREPROD: (&str, &str) = ("strike_staking", "preprod");
const TRANSFER: (&str, &str) = ("transfer", "preprod");

/// A copy of the valid fixture bundles and a store file, surviving server
/// restarts.
struct Site {
    dir: tempfile::TempDir,
    issuer: MockServer,
}

impl Site {
    async fn new() -> Site {
        let dir = tempfile::tempdir().expect("temp dir");
        copy_dir(
            &fixtures().join("registrations/valid"),
            &dir.path().join("registrations"),
        );
        let (a, _) = keys();
        let issuer = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/jwks.json"))
            .respond_with(ResponseTemplate::new(200).set_body_json(jwks(&[a])))
            .mount(&issuer)
            .await;
        Site { dir, issuer }
    }

    fn registrations(&self) -> PathBuf {
        self.dir.path().join("registrations")
    }

    fn store_path(&self) -> PathBuf {
        self.dir.path().join("fluent.sqlite")
    }

    /// Starts a server over the bundles as they are now, the way
    /// `fluent serve --http` does with a `[store]`.
    async fn start(&self) -> Hosted {
        self.start_on(0).await.expect("bind")
    }

    /// Starts as [`Site::start`] does, on loopback port `port`.
    async fn start_on(&self, port: u16) -> anyhow::Result<Hosted> {
        let text = format!(
            "[server]\nlisten = \"127.0.0.1:{port}\"\npublic_url = \"{PUBLIC_URL}\"\n\n\
             [registrations]\ndir = {}\n\n\
             [networks.preprod]\ntrp_url = \"http://127.0.0.1:9\"\n\n\
             [networks.mainnet]\ntrp_url = \"http://127.0.0.1:9\"\n\n\
             [store]\nsqlite_path = {}\n\n\
             [auth]\n{}\n",
            toml::Value::String(self.registrations().display().to_string()),
            toml::Value::String(self.store_path().display().to_string()),
            oidc_auth(&format!("{}/jwks.json", self.issuer.uri())),
        );
        let config = load_config(&text, &[]);
        let registrations = load(&config).await.expect("load registrations");
        assert!(registrations.rejected.is_empty());
        let catalog = Arc::new(registrations.catalog);
        let engine = Arc::new(Engine::new(&config, &catalog));
        let store = Store::open(&self.store_path()).await.expect("open store");
        let scoping = Arc::new(UserScopes::new(store.clone(), Arc::clone(&catalog)));
        let handler = FluentHandler::new(Arc::clone(&catalog), engine, scoping).expect("handler");
        let server = Running::try_start_with(&config, handler).await?;
        Ok(Hosted {
            server,
            store,
            catalog,
        })
    }

    /// Starts on `port` once the previous server there has let it go.
    async fn restart_on(&self, port: u16) -> Hosted {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        loop {
            match self.start_on(port).await {
                Ok(hosted) => return hosted,
                Err(err) if tokio::time::Instant::now() < deadline => {
                    println!("port {port} not free yet: {err:#}");
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                Err(err) => panic!("rebinding port {port}: {err:#}"),
            }
        }
    }
}

/// A running server and the store and catalog behind it.
struct Hosted {
    server: Running,
    store: Store,
    catalog: Arc<Catalog>,
}

impl Hosted {
    /// Selects deployment `(slug, profile)` at its current revision for
    /// `sub`.
    async fn select(&self, sub: &str, (slug, profile): (&str, &str)) {
        let revision = self.revision((slug, profile));
        self.store
            .set_selection(
                sub,
                slug,
                profile,
                Select::On {
                    revision: &revision,
                },
            )
            .await
            .expect("select");
    }

    /// The current revision of deployment `(slug, profile)`.
    fn revision(&self, (slug, profile): (&str, &str)) -> String {
        self.catalog
            .deployment(slug, profile)
            .expect("an eligible deployment")
            .revision()
            .to_string()
    }

    /// Initializes as `sub`, as a client on protocol `2025-06-18` does; the
    /// token it then sends with every request.
    async fn connect(&self, sub: &str) -> String {
        let token = keys().0.sign(&claims(sub));
        let (status, session) = self.server.initialize(Some(&token)).await;
        assert_eq!(status, 200, "{sub}");
        assert_eq!(session, None, "no Mcp-Session-Id");
        token
    }

    /// The tool names `tools/list` returns as `token`.
    async fn listed(&self, token: &str) -> BTreeSet<String> {
        let reply = rpc_reply(self.server.post_mcp(&list_tools(), Some(token), None).await).await;
        reply["result"]["tools"]
            .as_array()
            .unwrap_or_else(|| panic!("a tool list: {reply}"))
            .iter()
            .map(|tool| tool["name"].as_str().expect("a tool name").to_string())
            .collect()
    }

    /// The tool names a sessionless `tools/list` as `token` returns.
    async fn listed_sessionless(&self, token: &str) -> BTreeSet<String> {
        let reply = rpc_reply(self.server.post_sessionless(&list_tools(), token).await).await;
        reply["result"]["tools"]
            .as_array()
            .unwrap_or_else(|| panic!("a tool list: {reply}"))
            .iter()
            .map(|tool| tool["name"].as_str().expect("a tool name").to_string())
            .collect()
    }

    /// The tool result of a sessionless call of `name` with `args` as `token`.
    async fn call_sessionless(&self, token: &str, name: &str, args: Value) -> Value {
        let reply = rpc_reply(
            self.server
                .post_sessionless(&call_tool(name, args), token)
                .await,
        )
        .await;
        reply["result"].clone()
    }

    /// The tool result of calling `name` with `args` as `token`.
    async fn call(&self, token: &str, name: &str, args: Value) -> Value {
        let reply = rpc_reply(
            self.server
                .post_mcp(&call_tool(name, args), Some(token), None)
                .await,
        )
        .await;
        reply["result"].clone()
    }
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("create dir");
    for entry in std::fs::read_dir(from).expect("read dir") {
        let entry = entry.expect("dir entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("file type").is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).expect("copy file");
        }
    }
}

/// Every tool of the catalog for deployment `(slug, profile)`.
fn tools_of(catalog: &Catalog, (slug, profile): (&str, &str)) -> BTreeSet<String> {
    let tools: Vec<ToolDescriptor> = catalog::all_tools(catalog).expect("tools");
    let id = format!("{slug}/{profile}");
    let names: BTreeSet<String> = tools
        .into_iter()
        .filter(|t| t.deployment_id().as_deref() == Some(id.as_str()))
        .map(|t| t.name)
        .collect();
    assert!(!names.is_empty(), "{id} has tools");
    names
}

fn fixed_tools() -> BTreeSet<String> {
    ["fluent_get_skill", "fluent_inspect_address"]
        .map(String::from)
        .into()
}

fn with_fixed(tools: &BTreeSet<String>) -> BTreeSet<String> {
    tools.union(&fixed_tools()).cloned().collect()
}

/// The `error.code` of a tool result, asserting it is an error.
fn error_code(result: &Value) -> String {
    assert_eq!(result["isError"], json!(true), "{result}");
    let text = result["content"][0]["text"].as_str().expect("error text");
    let error: Value = serde_json::from_str(text).expect("error JSON");
    error["error"]["code"]
        .as_str()
        .expect("an error code")
        .to_string()
}

/// The first transaction tool of a deployment, called with no arguments.
fn any_tool(catalog: &Catalog, deployment: (&str, &str)) -> String {
    tools_of(catalog, deployment)
        .into_iter()
        .next()
        .expect("a tool")
}

/// `fluent_get_skill` arguments naming the registration of `deployment`.
fn skill_of((slug, _): (&str, &str)) -> Value {
    json!({ "protocol": slug })
}

#[tokio::test]
async fn a_sessionless_client_sees_and_calls_its_own_selection() {
    // From protocol 2026-07-28 a client sends no `initialize` and holds no
    // session: every request stands alone and must be scoped by its own token.
    let site = Site::new().await;
    let hosted = site.start().await;
    hosted.select("alice", STRIKE).await;
    let alice = keys().0.sign(&claims("alice"));
    let carol = keys().0.sign(&claims("carol"));

    assert_eq!(
        hosted.listed_sessionless(&alice).await,
        with_fixed(&tools_of(&hosted.catalog, STRIKE))
    );
    assert_eq!(hosted.listed_sessionless(&carol).await, fixed_tools());

    let result = hosted
        .call_sessionless(&alice, "fluent_get_skill", skill_of(STRIKE))
        .await;
    assert_ne!(result["isError"], json!(true), "{result}");
    let result = hosted
        .call_sessionless(&carol, &any_tool(&hosted.catalog, STRIKE), json!({}))
        .await;
    assert_eq!(error_code(&result), "registration_unavailable");

    let admin = Store::open(&site.store_path()).await.expect("open store");
    admin.revoke("alice").await.expect("revoke");
    assert!(hosted.listed_sessionless(&alice).await.is_empty());
    let result = hosted
        .call_sessionless(&alice, "fluent_inspect_address", json!({"address": "x"}))
        .await;
    assert_eq!(error_code(&result), "unauthorized");
}

#[tokio::test]
async fn calling_an_unselected_tool_is_registration_unavailable() {
    let site = Site::new().await;
    let hosted = site.start().await;
    hosted.select("alice", STRIKE).await;
    let alice = hosted.connect("alice").await;

    let result = hosted
        .call(&alice, &any_tool(&hosted.catalog, TRANSFER), json!({}))
        .await;
    assert_eq!(error_code(&result), "registration_unavailable");

    // A selected tool gets past the scope check.
    let result = hosted
        .call(&alice, &any_tool(&hosted.catalog, STRIKE), json!({}))
        .await;
    assert_ne!(error_code(&result), "registration_unavailable", "{result}");

    // Nor is an unselected registration's skill served.
    let result = hosted
        .call(&alice, "fluent_get_skill", skill_of(TRANSFER))
        .await;
    assert_eq!(result["isError"], json!(true), "{result}");
    let result = hosted
        .call(&alice, "fluent_get_skill", skill_of(STRIKE))
        .await;
    assert_ne!(result["isError"], json!(true), "{result}");
}

#[tokio::test]
async fn a_revision_bump_hides_the_registration_until_selected_again() {
    let site = Site::new().await;
    let hosted = site.start().await;
    hosted.select("alice", STRIKE).await;
    hosted.select("alice", TRANSFER).await;
    let before = hosted.revision(STRIKE);
    drop(hosted);

    // A new skill text is a new revision.
    let skill = site.registrations().join(STRIKE.0).join("SKILL.md");
    let mut text = std::fs::read_to_string(&skill).expect("read skill");
    text.push_str("\nRevised.\n");
    std::fs::write(&skill, text).expect("write skill");

    let hosted = site.start().await;
    assert_ne!(hosted.revision(STRIKE), before);
    let alice = hosted.connect("alice").await;
    assert_eq!(
        hosted.listed(&alice).await,
        with_fixed(&tools_of(&hosted.catalog, TRANSFER))
    );
    let result = hosted
        .call(&alice, &any_tool(&hosted.catalog, STRIKE), json!({}))
        .await;
    assert_eq!(error_code(&result), "registration_unavailable");

    let statuses: Vec<(String, SelectionStatus)> = hosted
        .store
        .list_selections("alice")
        .await
        .unwrap()
        .into_iter()
        .map(|s| {
            let status = s.status(&hosted.catalog);
            (s.deployment_id(), status)
        })
        .collect();
    assert_eq!(
        statuses,
        [
            (
                "strike_staking/mainnet".to_string(),
                SelectionStatus::UpdateRequired
            ),
            ("transfer/preprod".to_string(), SelectionStatus::Active),
        ]
    );

    // Selecting it again at the new revision shows it to the same client.
    hosted.select("alice", STRIKE).await;
    assert_eq!(
        hosted.listed(&alice).await,
        with_fixed(
            &tools_of(&hosted.catalog, STRIKE)
                .union(&tools_of(&hosted.catalog, TRANSFER))
                .cloned()
                .collect()
        )
    );
}

#[tokio::test]
async fn a_removed_registration_disappears() {
    let site = Site::new().await;
    let hosted = site.start().await;
    hosted.select("alice", STRIKE).await;
    let removed = any_tool(&hosted.catalog, STRIKE);
    drop(hosted);

    std::fs::remove_dir_all(site.registrations().join(STRIKE.0)).expect("remove bundle");
    let hosted = site.start().await;
    let alice = hosted.connect("alice").await;
    assert_eq!(hosted.listed(&alice).await, fixed_tools());
    let selection = &hosted.store.list_selections("alice").await.unwrap()[0];
    assert_eq!(selection.status(&hosted.catalog), SelectionStatus::Removed);
    // No registration defines the tool any more: a protocol error.
    let reply = rpc_reply(
        hosted
            .server
            .post_mcp(&call_tool(&removed, json!({})), Some(&alice), None)
            .await,
    )
    .await;
    assert!(reply.get("error").is_some(), "{reply}");
}

#[tokio::test]
async fn selections_survive_a_restart() {
    let site = Site::new().await;
    let hosted = site.start().await;
    hosted.select("alice", TRANSFER).await;
    let expected = with_fixed(&tools_of(&hosted.catalog, TRANSFER));
    drop(hosted);

    let hosted = site.start().await;
    let alice = hosted.connect("alice").await;
    assert_eq!(hosted.listed(&alice).await, expected);
    let user = hosted.store.user("alice").await.unwrap().expect("a user");
    assert_eq!(user.email.as_deref(), Some("alice@example.com"));
}

#[tokio::test]
async fn initialize_gives_no_session_and_later_requests_need_none() {
    let site = Site::new().await;
    let hosted = site.start().await;
    hosted.select("alice", STRIKE).await;
    let token = keys().0.sign(&claims("alice"));

    let response = hosted
        .server
        .post_mcp(&initialize(), Some(&token), None)
        .await;
    assert_eq!(response.status(), 200);
    assert!(response.headers().get("mcp-session-id").is_none());
    let reply = rpc_reply(response).await;
    assert_eq!(
        reply["result"]["protocolVersion"], PROTOCOL_VERSION,
        "{reply}"
    );
    assert_eq!(
        reply["result"]["capabilities"]["tools"]["listChanged"],
        json!(false),
        "{reply}"
    );

    assert_eq!(
        hosted.listed(&token).await,
        with_fixed(&tools_of(&hosted.catalog, STRIKE))
    );
    let result = hosted
        .call(&token, "fluent_get_skill", skill_of(STRIKE))
        .await;
    assert_ne!(result["isError"], json!(true), "{result}");
}

#[tokio::test]
async fn get_and_delete_on_mcp_are_not_allowed() {
    let site = Site::new().await;
    let hosted = site.start().await;
    let token = keys().0.sign(&claims("alice"));

    for method in [reqwest::Method::GET, reqwest::Method::DELETE] {
        let response = hosted
            .server
            .client
            .request(method.clone(), hosted.server.url("/mcp"))
            .header("accept", "text/event-stream")
            .header("authorization", format!("Bearer {token}"))
            .header("mcp-protocol-version", PROTOCOL_VERSION)
            .send()
            .await
            .expect("request /mcp");
        assert_eq!(response.status(), 405, "{method}");
        assert_eq!(
            response.headers().get("allow").map(|v| v.to_str().unwrap()),
            Some("POST"),
            "{method}"
        );
    }
}

#[tokio::test]
async fn interleaved_users_see_their_own_tools_and_revocation_is_immediate() {
    let site = Site::new().await;
    let hosted = site.start().await;
    hosted.select("alice", STRIKE).await;
    hosted.select("bob", TRANSFER).await;
    let alice = hosted.connect("alice").await;
    let bob = hosted.connect("bob").await;
    let carol = hosted.connect("carol").await;
    let alice_sees = with_fixed(&tools_of(&hosted.catalog, STRIKE));
    let bob_sees = with_fixed(&tools_of(&hosted.catalog, TRANSFER));

    // Interleaved on the same server: each request is scoped by its token.
    for _ in 0..3 {
        assert_eq!(hosted.listed(&alice).await, alice_sees);
        assert_eq!(hosted.listed(&bob).await, bob_sees);
        assert_eq!(hosted.listed(&carol).await, fixed_tools());
    }
    let fixed = fixed_tools();
    let alice_only: BTreeSet<_> = alice_sees.difference(&fixed).collect();
    let bob_only: BTreeSet<_> = bob_sees.difference(&fixed).collect();
    assert!(alice_only.is_disjoint(&bob_only));
    let result = hosted
        .call(&bob, &any_tool(&hosted.catalog, STRIKE), json!({}))
        .await;
    assert_eq!(error_code(&result), "registration_unavailable");

    // Revoked through another handle on the file, as `fluent admin revoke`
    // does: alice's next request fails, whatever came before it.
    let admin = Store::open(&site.store_path()).await.expect("open store");
    admin.revoke("alice").await.expect("revoke");
    for (name, args) in [
        (any_tool(&hosted.catalog, STRIKE), json!({})),
        (
            "fluent_inspect_address".to_string(),
            json!({"address": "x"}),
        ),
    ] {
        let result = hosted.call(&alice, &name, args).await;
        assert_eq!(error_code(&result), "unauthorized", "{name}");
    }
    assert!(hosted.listed(&alice).await.is_empty());
    assert_eq!(hosted.listed(&bob).await, bob_sees);
}

#[tokio::test]
async fn users_selecting_different_deployments_of_one_registration_are_isolated() {
    let site = Site::new().await;
    let hosted = site.start().await;
    hosted.select("alice", STRIKE_PREPROD).await;
    hosted.select("bob", STRIKE).await;
    let alice = hosted.connect("alice").await;
    let bob = hosted.connect("bob").await;

    let alice_tools = tools_of(&hosted.catalog, STRIKE_PREPROD);
    let bob_tools = tools_of(&hosted.catalog, STRIKE);
    assert!(alice_tools.is_disjoint(&bob_tools));
    assert_eq!(hosted.listed(&alice).await, with_fixed(&alice_tools));
    assert_eq!(hosted.listed(&bob).await, with_fixed(&bob_tools));

    let result = hosted
        .call(&alice, &any_tool(&hosted.catalog, STRIKE), json!({}))
        .await;
    assert_eq!(error_code(&result), "registration_unavailable");
    let result = hosted
        .call(&bob, &any_tool(&hosted.catalog, STRIKE_PREPROD), json!({}))
        .await;
    assert_eq!(error_code(&result), "registration_unavailable");

    // The skill describes only the caller's own deployment.
    let result = hosted
        .call(&alice, "fluent_get_skill", skill_of(STRIKE))
        .await;
    let deployments = &result["structuredContent"]["deployments"];
    assert_eq!(deployments.as_array().map(Vec::len), Some(1), "{result}");
    assert_eq!(deployments[0]["profile"], "preprod");
    let markdown = result["structuredContent"]["markdown"].as_str().unwrap();
    assert!(markdown.contains("### preprod\n"), "{markdown}");
    assert!(!markdown.contains("### mainnet\n"), "{markdown}");
}

#[tokio::test]
async fn a_restart_is_invisible_to_an_initialized_client() {
    let site = Site::new().await;
    let hosted = site.start().await;
    hosted.select("alice", STRIKE).await;
    let alice = hosted.connect("alice").await;
    let port = hosted.server.port;
    drop(hosted);

    // Same port, same store; the client does not initialize again.
    let hosted = site.restart_on(port).await;
    let result = hosted
        .call(&alice, "fluent_get_skill", skill_of(STRIKE))
        .await;
    assert_ne!(result["isError"], json!(true), "{result}");
    assert_eq!(
        hosted.listed(&alice).await,
        with_fixed(&tools_of(&hosted.catalog, STRIKE))
    );
}
