# Tx3 Fluent

Tx3 Fluent turns published Tx3 protocols into tools that agents and people can
call to prepare Cardano transactions. It resolves each request through a TRP
endpoint and returns an **unsigned, unsubmitted** transaction with a readable
summary. Fluent never holds keys, signs or submits: a wallet does that after the
user has reviewed the transaction.

This repository is at an early stage. It holds the workspace layout, the
contracts shared by every later component (the configuration model, the error
type and the result envelope), offline address inspection, the registration
bundle loader with its registry artifact fetch, the tool catalog and the
transaction preparation engine, and the MCP server over stdio and over
Streamable HTTP with bearer-token or OAuth 2.1 (OIDC) authentication, and the
hosted SQLite store of users and their registration selections that scopes each
OIDC user's tools (`fluent admin` revokes a user or prints their selections),
and the companion site where users sign in and choose those selections.
Transaction tools run under public-service limits (a daily quota per user, a
server-wide concurrency gate and a global cutoff), and the HTTP server exposes
Prometheus metrics at `/metrics`; see [the operations guide](docs/operations.md).

## Layout

| Path | Contents |
| --- | --- |
| `crates/fluent-core` | Library: configuration, errors, result envelopes, address inspection, registration bundles, tool catalog, preparation engine and transaction summaries. |
| `crates/fluent-server` | The `fluent` binary: CLI, the MCP server over stdio and HTTP, the hosted selection store (migrations in `migrations/`) and the companion site (templates in `templates/`, stylesheet in `static/`). |
| `xtask` | Development and evidence tooling run as `cargo xtask` (`verify`, `transcript`); never shipped or released. |
| `examples/config` | Example configurations, loaded by the tests. |
| `docs/operations.md` | Operating a server: metrics, setting limits from them, and what is logged. |
| `docs/skill-template.md` | The authoring guide for protocol consumption skills: the frontmatter and the seven sections every skill follows. |
| `deploy/hosted/registrations` | The reviewed registration bundles served by the hosted deployment, each pinned to a published registry artifact. |
| `docs/self-hosting.md` | Running your own server: the container, bundle authoring, networks, authentication, reloading and upgrading. |
| `docs/stdio.md` | Registering `fluent serve --stdio` with Claude Desktop, MCP Inspector and other clients. |
| `docs/hosted-deployment.md` | What the public deployment needs: image, volume, secrets, network, health and metrics. |
| `docs/journey-evidence.md` | How to produce the spike's acceptance evidence: ChatGPT journeys, a transcript from the logs and decode checks. |
| `Dockerfile`, `docker-compose.yml` | The container image, published as `ghcr.io/tx3-lang/tx3-fluent`, and a self-hosting Compose example. |
| `tests/container_smoke.sh` | Builds the image and checks it serves the fixture registrations over HTTP. |
| `k8s/` | The Helm chart for Kubernetes, instance-agnostic, and its render tests. |
| `docs/site` | Screenshots of the companion site. |
| `crates/fluent-core/tests/fixtures/registrations` | Valid and invalid registration bundles, loaded by the tests. |
| `crates/fluent-core/tests/fixtures/registry` | Published registry artifacts (manifest and TII, byte for byte) that the hosted-bundle tests serve offline. |
| `crates/fluent-core/tests/fixtures/tii` | TII files used without a registration, such as the SDK spec's `complex.tii`. |
| `crates/fluent-core/tests/golden` | Reviewed tool descriptor lists the catalog tests compare against. |
| `crates/fluent-core/tests/fixtures/tx` | Real preprod transactions (CBOR hex) with their expected summaries, checked against the chain explorer, and a mainnet Strike withdrawal. |
| `crates/fluent-core/tests/fixtures/trp` | Recorded `trp.resolve` responses, one per hosted bundle, that the parity tests replay. |
| `crates/fluent-server/tests/parity.rs` | Hosted and self-hosted parity: stdio, HTTP `token` and HTTP `oidc` answer byte-identically. |

## Build and test

The toolchain is pinned in `rust-toolchain.toml` (Rust 1.94 with `rustfmt` and
`clippy`); `rustup` installs it on first use.

```sh
cargo build
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features
```

CI runs the last three on every pull request and push to `main`, together
with `tests/container_smoke.sh` (needs Docker, `curl` and `jq`), which builds
the image, serves the fixture registrations in `token` mode and checks
`initialize` and `tools/list`; each job blocks.

## Container image and releases

```sh
docker build -t tx3-fluent .
docker run -p 127.0.0.1:8080:8080 -e FLUENT_API_TOKEN=… -v "$PWD/data:/data" tx3-fluent
```

The image serves `fluent serve --http --config /data/fluent.toml`; see
[the self-hosting guide](docs/self-hosting.md). The `Docker` workflow
publishes it to `ghcr.io/tx3-lang/tx3-fluent` for `linux/amd64` and
`linux/arm64`: `latest` on every push to `main`, `vX.Y.Z` and `vX.Y` on a
`v*` tag, and `sha-<commit>` always.

Releases use [`cargo-release`](https://github.com/crate-ci/cargo-release):
`cargo release <patch|minor|major> --execute` bumps both crates (not
`xtask`, which is never released), commits
`release: vX.Y.Z` and tags it. Nothing is published to crates.io, and
nothing is pushed; pushing the tag publishes the image.

`crates/fluent-core/tests/live_preprod.rs` prepares a transfer against a live
preprod resolver. It skips green unless `FLUENT_TRP_URL_PREPROD` is set; then
it needs `TEST_PARTY_A_ADDRESS` (a funded sender) and `TEST_PARTY_B_ADDRESS`
(the receiver), and sends `FLUENT_TRP_API_KEY_PREPROD` as the API key when it
is set. It only resolves: nothing is signed or submitted.

```sh
FLUENT_TRP_URL_PREPROD=https://cardano-preprod.trp-m1.demeter.run \
FLUENT_TRP_API_KEY_PREPROD=… TEST_PARTY_A_ADDRESS=addr_test1… TEST_PARTY_B_ADDRESS=addr_test1… \
cargo test -p fluent-core --test live_preprod -- --nocapture
```

The CI job `live preprod` runs it with the organization secrets of the same
names, against the endpoint above.

`crates/fluent-server/tests/live_hosted.rs` takes the same variables and
prepares a transfer in hosted mode: the bundles in `deploy/hosted/registrations`,
fetched from the registry, served in `oidc` mode (against a local JWKS) for a
test user who selected `transfer/preprod`, then checks the CBOR with
[`cargo xtask verify`](#checking-a-transaction). The `Live` workflow
(`.github/workflows/live.yml`) runs both live tests weekly and on manual
dispatch, and skips green without the secrets.

`crates/fluent-server/tests/parity.rs` runs the `fluent` binary over each
hosted bundle three ways (`serve --stdio`, and `serve --http` in `token` mode
and in `oidc` mode for a user who selected it), sends each the same
`tools/list` and `tools/call`, and requires byte-identical JSON-RPC replies.
The call resolves against a local resolver replaying the recorded response in
`tests/fixtures/trp/`.

## Evidence tools (`cargo xtask`)

The `xtask` crate holds development and evidence tooling. It is not part of
the `fluent` binary, never built into the container image and never
released. Run it from a checkout with `cargo xtask <command>`; see
[the journey evidence guide](docs/journey-evidence.md) for how the two
commands produce the spike's evidence.

### Checking a transaction

```sh
cargo xtask verify --cbor <hex> \
  --expect-output 'addr_test1…=3000000' \
  --expect-network preprod
```

`verify` decodes one transaction's CBOR (`-` reads it from stdin) on its own,
with pallas directly: not with the arguments, the resolver or the `fluent`
summary decoder that built the envelope. It checks:

- `--expect-output <address>=<lovelace>[+<policy_id>.<asset_name_hex>=<amount>]...`
  (repeatable, at least one) must be matched by its own output, with exactly
  that address, lovelace and native assets;
- every output address must be on `--expect-network` (`mainnet`, `preprod`
  or `preview`; addresses cannot tell the testnets apart);
- each `--expect-signer <key hash>` (repeatable) must be a required signer.

It prints `{tx_hash, summary, checks, verdict}` as JSON, each check with
`check` (`output`, `network` or `signer`), `expected`, `passed` and `detail`,
and `verdict: match|mismatch` on stderr. It exits 0 only when the verdict is
`match`. A malformed expectation or CBOR prints
`{"error": {"code": "invalid_arguments", …}}` and exits non-zero.

### Rendering a transcript

```sh
kubectl logs <fluent pod> > fluent.log
cargo xtask transcript --logs fluent.log --out transcript.md
```

`transcript` reads a server's JSON log lines (`--logs`, repeatable, or stdin)
and writes a Markdown transcript (`--out`, or stdout): one section per
`tools/list` and `tools/call` the server answered, ordered by time, with the
principal's `sub:<sub_hash>`, the tools listed, or the tool called, its
argument names, outcome and duration. It uses only what the server already
logs at `info` (see [what is logged](docs/operations.md#what-is-logged)), so
it holds no argument values, results or transaction hashes. Other lines are
skipped, so saved `kubectl logs` output works as is. `--sub-hash <hash>`
(repeatable) keeps only those principals.

## Usage

```sh
fluent --version
fluent config check --config examples/config/self-hosted.toml
```

`config check` loads the file, applies environment overrides, reads the
secrets it names, validates the result and prints it with secrets redacted. It
exits non-zero and prints the problem when the configuration is invalid.

```sh
fluent registrations check --config examples/config/self-hosted.toml
```

`registrations check` loads the configuration, then every bundle in
`[registrations].dir`, fetching [registry artifacts](#registry-artifacts), and
prints one TOML `[[registration]]` table per registration (slug, protocol,
digests, bundle) and one `[[rejected]]` table per rejected bundle (bundle,
error code, message). Each registration lists its
[deployments](#deployments) as `[[registration.deployment]]` tables (profile,
network, revision) and every other TII profile as a
`[[registration.ineligible]]` table (profile, reason). A registration with no
eligible deployment still loads, with a warning on stderr. A registry-sourced
registration adds a `[registration.provenance]` table: `registry_url`, `ref`,
`manifest_digest`, `skill_digest`, and, when the manifest has them,
`source_digest` and `source_revision`. Without a user store it then checks
`[[selections]]` as `serve` does: it fails when an entry names no eligible
deployment, and warns when there is none, since the check is where you choose
them. It exits non-zero when any bundle is rejected, a selection is
ineligible or the directory cannot be read.

```sh
fluent prepare --config fluent.toml \
  --registration transfer --profile preprod --tx transfer \
  --args '{"quantity": 2000000, "sender": "addr_test1…", "receiver": "addr_test1…", "middleman": "addr_test1…"}'
```

`prepare` loads the configuration and the registrations, prepares one
transaction of the deployment `--registration`/`--profile` (see
[Preparing transactions](#preparing-transactions)) and prints
the `PreparedTransaction` envelope as JSON. On failure it prints
`{"error": {"code", "message", "details"}}` instead (`details` only when there
are some) and exits non-zero. Rejected bundles are reported on stderr and do
not stop the others. `[[selections]]` does not limit it, and may be absent:
any eligible deployment can be prepared. Nothing is signed or submitted.

```sh
fluent address inspect addr_test1vz2fxv2umyhttkxyxp8x0dlpdt3k6cwng5pxj3jhsydzerspjrlsz
```

`address inspect` decodes one Cardano address (bech32 or hex; base58 for
Byron) without contacting the chain and prints its kind, network and
credentials as JSON:

```json
{
  "input": "addr_test1vz2fxv2umyhttkxyxp8x0dlpdt3k6cwng5pxj3jhsydzerspjrlsz",
  "kind": "shelley_enterprise",
  "network": "preprod_or_preview",
  "network_id": 0,
  "payment_credential": {
    "type": "key_hash",
    "hash_hex": "9493315cd92eb5d8c4304e67b7e16ae36d61d34502694657811a2c8e"
  },
  "stake_credential": null,
  "bech32": "addr_test1vz2fxv2umyhttkxyxp8x0dlpdt3k6cwng5pxj3jhsydzerspjrlsz",
  "hex": "609493315cd92eb5d8c4304e67b7e16ae36d61d34502694657811a2c8e",
  "notes": [
    "Testnet addresses do not distinguish preprod from preview; confirm the network with the user."
  ]
}
```

`kind` is `shelley_base`, `shelley_enterprise`, `shelley_pointer`, `stake` or
`byron`; `network` is `mainnet`, `preprod_or_preview` or `unknown`. Credential
`type` is `key_hash` or `script_hash`, and a stake credential may instead be a
`pointer` with `hash_hex: null` and its `slot`, `tx_idx` and `cert_idx`.
Missing credentials are `null`. Byron addresses carry no credentials; their
`network` comes from the address's network tag when present. `notes` states
what the address cannot tell, such as which testnet it belongs to. Malformed
input exits non-zero with an `invalid arguments` error.

## Serving MCP

```sh
fluent serve --stdio --config fluent.toml
```

`serve --stdio` loads the configuration and the registrations, then speaks MCP
on stdin and stdout until the client closes stdin. Logs go to stderr as JSON
lines (`RUST_LOG` filters them; the default is `info`, and the MCP library's
`debug` and `trace` events, which carry message bodies, are always dropped);
stdout carries only MCP messages. Rejected bundles are logged and do not stop the others; a
catalog whose tools cannot be built (see [Tool catalog](#tool-catalog)) stops
the server at startup.

Every client sees the deployments `[[selections]]` lists (see
[`[[selections]]`](#selections)); a configuration whose selections come from
the store shows only the fixed tools over stdio. The server lists the
[tool catalog](#tool-catalog) and calls a tool by name: a transaction tool
prepares its transaction (see [Preparing transactions](#preparing-transactions)),
`fluent_get_skill` returns the registration's skill (a `scope/name` must match
exactly one registration, otherwise name its slug), and `fluent_inspect_address`
inspects the address. A result carries the JSON both as `structuredContent` and
as one text content. A failure is a result with `isError: true` whose text is
`{"error": {"code", "message", "details"}}`, never a JSON-RPC error; only an
unknown tool name is. The server reports itself as `tx3-fluent` with the
crate version, offers the `tools` capability with `listChanged`, and gives the
client short instructions: call `fluent_get_skill` first, nothing is signed or
submitted.

To drive it from [MCP Inspector](https://github.com/modelcontextprotocol/inspector)
(2.x), put the server command after `--`, so Inspector does not take
`--config` as its own option:

```sh
npx @modelcontextprotocol/inspector -- fluent serve --stdio --config fluent.toml
```

Inspector's `--cli` mode reads it the other way round: the server command
first, then `--` and Inspector's options:

```sh
npx @modelcontextprotocol/inspector --cli fluent serve --stdio --config fluent.toml \
  -- --method tools/call --tool-name fluent_get_skill --tool-arg protocol=transfer
```

A desktop client registers the same command, for example:

```json
{
  "mcpServers": {
    "tx3-fluent": {
      "command": "fluent",
      "args": ["serve", "--stdio", "--config", "/path/to/fluent.toml"]
    }
  }
}
```

### Over HTTP

```sh
fluent serve --http --config fluent.toml
```

`serve --http` serves the same MCP server over
[Streamable HTTP](https://modelcontextprotocol.io/specification/2025-06-18/basic/transports#streamable-http)
on `[server].listen`, until SIGTERM or Ctrl-C; then it stops accepting
requests and waits for those in flight, at most `limits.global_cutoff_secs`.
It keeps no sessions, for every protocol version: `initialize` returns no
`Mcp-Session-Id`, and each request is authenticated, scoped and limited on
its own, so a restart is invisible to clients. Replies are JSON, or an event
stream when the server sends a message before the result.

| Route | Authenticated | Serves |
| --- | --- | --- |
| `POST /mcp` | yes | MCP messages. `GET` and `DELETE` are `405` with `Allow: POST`. |
| `GET /healthz` | no | `{"status": "ok", "version": "<crate version>"}`. |
| `GET /.well-known/oauth-protected-resource` | no | [RFC 9728](https://www.rfc-editor.org/rfc/rfc9728) metadata, `oidc` mode only; also under `…/mcp`. |
| `GET /metrics` | loopback or token | Prometheus metrics; see [the operations guide](docs/operations.md#metrics). |

Every request to `/mcp` is authenticated as [`[auth]`](#auth-required) says:

- `none`: every caller is accepted. Fluent refuses to start unless `listen`
  is a loopback address.
- `token`: `Authorization: Bearer <token>` must equal the value of
  `token_env`, compared in constant time. Fluent refuses to start when that
  variable is unset or empty.
- `oidc`: the bearer token must be a JWT signed with RS256 or ES256 by a key,
  named by its `kid`, from the issuer's JWKS at `jwks_url`; its `iss` must be
  `issuer`, its `aud` must be or contain `audience`, it must carry `sub`, and
  `exp` (required) and `nbf` (when present) must hold, give or take a
  minute. Fluent caches the JWKS for 10 minutes, and fetches it again for an
  unknown `kid`, at most once a second. `server.public_url` is required.

A rejected request gets `401` with an empty body and
`WWW-Authenticate: Bearer resource_metadata="{public_url}/.well-known/oauth-protected-resource"`
(just `Bearer` when there is no `public_url`). In `oidc` mode the metadata
reads:

```json
{
  "resource": "{public_url}/mcp",
  "authorization_servers": ["{issuer}"],
  "bearer_methods_supported": ["header"],
  "scopes_supported": []
}
```

The caller's `sub`, and `email` when the token has one, form its principal
(`sub` is `token` in `token` mode). Each request is served as the principal
its own token names. Fluent drops the `Authorization` header once the request
is authenticated and never logs a token. Without a user store every
principal sees the deployments `[[selections]]` lists; with `auth.mode =
"oidc"` and a `[store]`, each user sees the deployments they selected on the
[companion site](#companion-site).

A request body may be at most 256 KiB (`413` otherwise). To guard against DNS
rebinding, `/mcp` only answers a `Host` naming `localhost`, a loopback
address, the listen address or `public_url`'s host (`403` otherwise), so a
public deployment behind a proxy needs `public_url`.

Transaction tool calls run under [`[limits]`](#limits-optional): each must
finish within `global_cutoff_secs` (`resolver_timeout` otherwise), at most
`max_concurrent_resolutions` prepare at once (a call that waits 5 seconds for
a slot fails as `resolver_unavailable` with `details.reason =
"server_busy"`), and, when a `[store]` is configured, each principal may make
`per_user_daily_quota` of them per UTC day (then `quota_exhausted`, with
`details.resets_at` the next UTC midnight). Skill and address tools are not
limited. See [the operations guide](docs/operations.md) for the metrics and
how to set the limits.

`GET /metrics` answers a direct loopback caller, or any caller presenting
`Authorization: Bearer` with the token in `server.metrics_token_env` or, in
`token` mode, the API token (`401` otherwise). A request carrying `Forwarded`
or `X-Forwarded-For` came through a proxy and needs a token.

To try it with MCP Inspector in `token` mode:

```sh
FLUENT_API_TOKEN=… fluent serve --http --config examples/config/self-hosted.toml
npx @modelcontextprotocol/inspector --cli http://127.0.0.1:8080/mcp \
  --transport http --header "Authorization: Bearer $FLUENT_API_TOKEN" --method tools/list
```

### Connecting ChatGPT

A hosted deployment such as [`examples/config/hosted.toml`](examples/config/hosted.toml)
runs `fluent serve --http` in `oidc` mode behind TLS at `public_url`. The
identity provider (the `issuer`) must issue access tokens for `audience` —
the MCP endpoint, `{public_url}/mcp` — and let ChatGPT register itself as a
client. Then:

1. In ChatGPT, turn on developer mode (Settings → Apps & Connectors →
   Advanced settings).
2. Create a connector and give it the MCP server URL, ending in `/mcp`, for
   example `https://fluent.tx3.land/mcp`, with OAuth authentication.
3. ChatGPT reads the `401` challenge and the protected resource metadata,
   finds the issuer, and sends you through its sign-in. Complete it.
4. After the server's tools change (new or updated registrations, or a
   changed selection on the [site](#companion-site)), refresh the connector
   in ChatGPT's settings: ChatGPT keeps the list it last read, and the
   server lists the current tools on the next `tools/list`.

See OpenAI's [Connect from ChatGPT](https://developers.openai.com/plugins/deploy/connect-chatgpt)
and the [MCP authorization specification](https://modelcontextprotocol.io/specification/2025-06-18/basic/authorization).

### Companion site

With `[site].enabled = true`, `fluent serve --http` also serves a small
browser site where users sign in and choose the
[deployments](#deployments) their MCP clients see. It requires `oidc` authentication and a `[store]`: users sign in
with the same issuer as `/mcp`, and their choices are the store's selections.
Pages are server-rendered without scripts and share one stylesheet.

| Route | Signed in | Serves |
| --- | --- | --- |
| `GET /` | no | Landing page with the sign-in button. |
| `GET /auth/login` | no | Redirects to the issuer's sign-in. |
| `GET /auth/callback` | no | Finishes the sign-in, then redirects to `/protocols`. |
| `POST /auth/logout` | yes | Ends the session, then redirects to `/`. |
| `GET /protocols` | yes | Every registration, with its protocol and version, and one row per eligible deployment: network, profile, revision, status (enabled, disabled or update required) and a toggle. |
| `POST /protocols/{slug}/{profile}` | yes | `enabled=on` selects the deployment at its current revision; `enabled=off` deselects it. |
| `GET /connect` | yes | The MCP server URL, `{public_url}/mcp`, the ChatGPT steps above and the user's enabled deployments. |
| `GET /site.css` | no | The stylesheet. |

Sign-in is the OAuth 2.1 authorization code flow with PKCE (S256), as a
confidential client (`oidc_client_id_env`, `oidc_client_secret_env`) that
redirects to `redirect_url`, which must be `{public_url}/auth/callback` or
another URL registered with the issuer. The issuer's endpoints come from
`{issuer}/.well-known/openid-configuration`, fetched on the first sign-in; the
document must name the same issuer. The site asks for `openid email profile`,
and the userinfo `sub` becomes the store user, the same subject the issuer's
access tokens carry to `/mcp`.

A session is a signed, HTTP-only, `SameSite=Lax` cookie that lasts seven days,
`Secure` when `redirect_url` is `https`. The key is derived from the value of
`session_secret_env`, which must be at least 32 bytes; changing it ends every
session. A sign-in in progress keeps its state and PKCE verifier in a second
such cookie for ten minutes.

A signed-in page without a session redirects to `/`. A revoked user is
refused with `403` and their session cookie removed. Every form carries the
session's CSRF token; a POST without it is refused with `403`. An unknown
slug, or a profile that is not an eligible deployment of it, is `404`. A changed selection appears on the user's client's next
`tools/list`; the server sends no `notifications/tools/list_changed`. With
`[site].enabled = false`
none of these routes exist (`404`).

![The landing page](docs/site/landing.png)
![The protocols page, with a stale and an enabled deployment](docs/site/protocols.png)
![The connect page](docs/site/connect.png)

To try it locally against the Tx3 Auth0 tenant, whose site application
allows the callback `http://localhost:8080/auth/callback`, run a
copy of `examples/config/hosted.toml` with `listen = "127.0.0.1:8080"`,
`public_url = "http://localhost:8080"`, a local `sqlite_path` and
`redirect_url = "http://localhost:8080/auth/callback"`:

```sh
FLUENT_SESSION_SECRET=$(openssl rand -hex 32) \
FLUENT_OIDC_CLIENT_ID=… FLUENT_OIDC_CLIENT_SECRET=… \
fluent serve --http --config fluent.local.toml
```

and open `http://localhost:8080`.

## Configuration reference

Fluent reads one TOML file, passed with `--config`. **Unknown keys are errors.**
Keys ending in `_env` hold the *name* of an environment variable, never a
secret. Fluent reads the variable's value at startup, keeps it in memory, and
never serializes it. An empty value counts as unset. Redacted output shows
`"<set>"` or `"<unset>"` in place of these keys.

### `[server]` (optional)

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `listen` | socket address | `"127.0.0.1:8080"` | Address and port `serve --http` listens on. |
| `public_url` | URL | none | Externally visible base URL, advertised in the OAuth metadata. Required in `oidc` mode. |
| `metrics_token_env` | variable name | none | Variable holding a bearer token that may read `GET /metrics` from any address. `serve --http` refuses to start when it is set and the variable is unset or empty. |

### `[registrations]` (required)

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `dir` | path | required | Directory holding one [registration bundle](#registration-bundles) per subdirectory. A relative path resolves against the working directory. |

### `[networks.<name>]` (at least one)

One table per network, for example `[networks.mainnet]`. Names use lowercase
letters, digits, `_` or `-`.

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `trp_url` | URL | required | TRP endpoint. Must not embed credentials. |
| `trp_api_key_env` | variable name | none | Variable holding the TRP API key, when the endpoint needs one. |

### `[limits]` (optional)

All values must be greater than zero.

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `resolver_timeout_secs` | integer | `30` | Seconds one resolver call may take. Must not exceed `global_cutoff_secs`. |
| `global_cutoff_secs` | integer | `45` | Seconds one transaction tool call may take end to end, waiting for a slot included. |
| `max_concurrent_resolutions` | integer | `8` | Transaction preparations in flight at once, server-wide. A call waits at most 5 seconds for a slot. |
| `per_user_daily_quota` | integer | `200` | Transaction tool calls one principal may make per UTC day. Enforced by `serve --http` with a `[store]`. |

### `[auth]` (required)

`mode` selects how callers authenticate, and only that mode's keys are allowed.

| `mode` | Keys | Meaning |
| --- | --- | --- |
| `"none"` | none | Every caller is accepted; `serve --http` only binds loopback addresses. |
| `"token"` | `token_env` (variable name, required) | Callers present one static bearer token. |
| `"oidc"` | `issuer` (URL), `jwks_url` (URL), `audience` (string), all required | Callers present a JWT from an OpenID Connect issuer. Requires `server.public_url`. |

See [Over HTTP](#over-http) for how each mode checks a request.

### `[store]` (optional)

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `sqlite_path` | path | required | SQLite database file: users, their deployment selections and daily quota counts. |

### `[site]` (optional)

When `enabled = true`, every other key is required, and so are
`auth.mode = "oidc"` and a `[store]`. See [Companion site](#companion-site).

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `enabled` | boolean | `false` | Whether the browser site is served. |
| `session_secret_env` | variable name | none | Variable holding the session cookie signing key, at least 32 bytes. |
| `oidc_client_id_env` | variable name | none | Variable holding the OIDC client ID used for sign-in. |
| `oidc_client_secret_env` | variable name | none | Variable holding the OIDC client secret used for sign-in. |
| `redirect_url` | URL | none | OIDC redirect URL registered with the identity provider. |

### `[[selections]]`

The [deployments](#deployments) MCP clients see when there is no user store.
Required, with at least one entry, unless `auth.mode = "oidc"` with a
`[store]`, where it is an error: there each user's selections come from the
store, made on the [companion site](#companion-site).

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `registration` | slug | required | The registration's slug. |
| `profile` | string | required | The TII profile of the deployment. |

`serve` and `registrations check` refuse an entry that names no eligible
deployment, and their message lists the eligible ones. Repeated entries count
once. `config check` requires the table but does not load the registrations;
`fluent prepare` and `registrations check` load without it.

```toml
[[selections]]
registration = "transfer"
profile = "preprod"
```

### Environment overrides

Any key can be set or overridden from the environment. Variable names use the
`FLUENT_` prefix, and double underscores separate the path segments:

| Variable | Sets |
| --- | --- |
| `FLUENT_SERVER__LISTEN=0.0.0.0:8080` | `server.listen` |
| `FLUENT_LIMITS__PER_USER_DAILY_QUOTA=50` | `limits.per_user_daily_quota` |
| `FLUENT_NETWORKS__PREPROD__TRP_URL=https://…` | `networks.preprod.trp_url` |
| `FLUENT_AUTH__MODE=none` | `auth.mode` |
| `FLUENT_SITE__ENABLED=true` | `site.enabled` |

Segments are matched in lowercase. Overrides take precedence over the file and
can supply keys the file omits. A `FLUENT_` variable containing `__` must name a
known key, or loading fails. `FLUENT_` variables without `__` are not
overrides, so they can hold secrets named by `*_env` keys.

### Examples

- [`examples/config/self-hosted.toml`](examples/config/self-hosted.toml):
  a local operator with a bearer token, a devnet and preprod, selecting
  `transfer/preprod`.
- [`examples/config/hosted.toml`](examples/config/hosted.toml): a public
  deployment at `https://fluent.tx3.land` with OIDC from the Tx3 Auth0 tenant,
  mainnet and preprod, and the site enabled; users select their deployments,
  so it has no `[[selections]]`.

## Registration bundles

A registration makes one protocol version available: its TII and its
consumption skill. Which networks it is served on follows from its TII
profiles and the server's networks (see [Deployments](#deployments)). Each
non-hidden subdirectory of `[registrations].dir` is
one bundle; entries whose names start with `.` (such as a cache) and plain
files are skipped. Registrations are loaded once at startup: changing a bundle
takes effect on restart.

A registry-sourced bundle is only its manifest: the TII and the skill are
layers of the pinned [registry artifact](#registry-artifacts). A local bundle
carries both files.

```text
registrations/
  transfer/
    registration.toml   manifest; source = "registry"
  strike_staking/
    registration.toml   manifest; source = "local"
    SKILL.md            consumption skill; source = "local" only
    protocol.tii        TII; source = "local" only
  .cache/               registry artifacts, by manifest digest
```

### `registration.toml`

Unknown keys are errors. Paths are relative to the bundle and must stay inside
it.

```toml
slug = "strike_staking"                  # ^[a-z][a-z0-9_]{2,40}$, unique
[protocol]                                # equal to the TII protocol block
scope = "open-tx3"
name = "strike-staking"
version = "0.2.0"
source = "local"                          # or "registry"
[protocol.registry]                       # required iff source = "registry"
url = "https://oci.tx3.land"
ref = "open-tx3/strike-staking:0.2.0"
manifest_digest = "sha256:…"              # artifact manifest content digest
[artifact]
tii = "protocol.tii"                      # local only; default protocol.tii
tii_digest = "sha256:…"                   # required for registry; checked if set
[skill]                                   # local only
path = "SKILL.md"                         # default SKILL.md
```

A `[deployment]` table is rejected: "deployments are selected, not
configured: remove `[deployment]`".

A registry-sourced bundle carries no TII and no skill, and its manifest has no
`[skill]` table ("registry bundles take their skill from the artifact"): both
come only from the digest-verified [registry fetch](#registry-artifacts).

### Deployments

A deployment is a registration served on one network with one TII profile. Its
id is `{slug}/{profile}`, for example `transfer/preprod`. A registration's
eligible deployments are its TII profiles named `mainnet`, `preprod` or
`preview` whose network has a [`[networks.<name>]`](#networksname-at-least-one)
table; the network is the profile's name. Every other profile is ineligible,
`local` and custom profiles included, and so is a profile whose network the
server does not serve; `registrations check` lists them with the reason. One
registration serves every eligible network of its protocol.

Users choose deployments, not registrations: with a store, on the
[companion site](#companion-site); without one, the operator lists them in
[`[[selections]]`](#selections). A client sees the tools of its selected
deployments and nothing else.

### Registry artifacts

At startup, each `source = "registry"` bundle's TII and skill are fetched
anonymously from `protocol.registry.url` by `ref`, for example
`oci.tx3.land/open-tx3/strike-staking:0.2.0`. The URL names only a scheme, a
host and an optional port. The fetch:

1. requires the SHA-256 of the returned manifest bytes to equal
   `manifest_digest`; otherwise the registration is rejected with "registry
   content changed", because the reference now names other content;
2. takes the manifest's one `application/tii+json` layer, whose declared
   size must be at most 8 MiB, and its one `application/tx3-skill+markdown`
   layer, whose declared size must be at most 256 KiB; both digests must be
   SHA-256. An artifact without a skill layer is rejected ("artifact carries
   no skill layer"), and so is one with two;
3. pulls both layers' blobs, which must not exceed their declared sizes, and
   requires each SHA-256 to equal its layer digest;
4. records the `application/tx3` layer digest (`source_digest`), when
   present, the skill layer digest (`skill_digest`) and the
   `org.opencontainers.image.revision` manifest annotation
   (`source_revision`), when present, as the registration's provenance.

The TII's digest must then equal `artifact.tii_digest`, and every rule below
applies as it does to a local TII and skill. Provenance records where the
bytes came from; it is not a verified publisher identity. The manifest digest
covers the TII and the skill together, so pinning it is how an operator
approves both.

The verified manifest, TII and skill are cached in
`[registrations].dir/.cache/` as `{manifest_digest}.manifest.json`,
`{manifest_digest}.tii` and `{manifest_digest}.skill.md`. When all three are
present, the manifest hashes to `manifest_digest` and the TII and the skill
hash to their layer digests, the cached copy is used and no request is made. Cached files
that do not verify are ignored and replaced by a fresh fetch. Failing to write
the cache is logged and does not reject the registration.

Each artifact fetch may take 20 seconds. A fetch that fails or times out
rejects that registration only; the others still load, and every rejection is
logged at `warn` level.

### `SKILL.md`

The consumption skill: the skill layer of a registry artifact, or the
`SKILL.md` of a local bundle. Either way it is YAML frontmatter between two
`---` lines, then the Markdown body, which is kept verbatim. Unknown
frontmatter keys are errors.

```yaml
---
name: strike-staking                      # ^[a-z][a-z0-9-]{1,63}$
description: One sentence ending with "; use when …".
license: Apache-2.0                       # optional
revision: 1                               # the skill's own revision
dependencies:                             # optional
  - id: strike_balance
    description: What the assistant must obtain elsewhere.
    required_for: [stake]                 # transactions of the TII
---
```

A skill holds for every deployment of its protocol version: it names no
network, no address prefix and no tool. Fluent v0.1's binding keys,
`protocol`, `tii_digest` and `network`, are rejected by name; the artifact
binds the skill to its protocol and TII, and `fluent_get_skill` states the
deployment (see [Tool catalog](#tool-catalog)).

The body's structure, and what each section tells the assistant, is set by
the [skill template](docs/skill-template.md); the skills of the artifacts the
hosted bundles in [`deploy/hosted/registrations`](deploy/hosted/registrations)
pin are tested against it.

### Rules

A bundle is rejected, without stopping the others, when:

- `registration.toml`, the TII or the skill cannot be read or parsed; the TII
  must parse as TII (`tx3_sdk::tii::Protocol` and `tii::spec::TiiFile`);
- a registry-sourced bundle has a `[skill]` table, or carries `protocol.tii`
  or `SKILL.md`;
- a registry artifact cannot be fetched or verified, as described in
  [Registry artifacts](#registry-artifacts);
- the manifest breaks a rule above, or its `tii_digest` differs from the TII's;
- `[protocol]` differs from the TII `protocol` block;
- the manifest has a `[deployment]` table;
- the skill carries a removed key (`protocol`, `tii_digest` or `network`),
  its `name` breaks its pattern, or a dependency names a transaction the TII
  does not define;
- another loaded bundle has the same slug: every claimant is rejected.

Every rejection has the code `registration_unavailable`, and its message
names the bundle path and the broken rule. A registration without an eligible
deployment is not rejected.

### Digests and revision

`tii_digest` and `skill_digest` are `sha256:<hex>` over the exact bytes,
whether they come from a layer or from a file.
Each deployment has its own revision: the first 12 hex digits of the SHA-256
of the string `{tii_digest}{skill_digest}{profile}{network}`, digests in their
`sha256:<hex>` form:

```sh
printf '%s' "$tii_digest$skill_digest$profile$network" | sha256sum | cut -c1-12
```

## Tool catalog

Every eligible [deployment](#deployments) offers one MCP tool per TII
transaction; a client is listed the tools of its selected deployments. Two
fixed tools are always offered as well. Tool descriptors are computed once
from the loaded registrations; nothing here invokes a tool.

| Field | Transaction tool |
| --- | --- |
| name | `{slug}_{profile}_{tx}`: the TII transaction name lowercased, every character outside `[a-z0-9_]` replaced by `_`; at most 64 characters. For example `transfer_preprod_transfer`. |
| title | `{protocol name} {version} · {tx} ({network})`, with the transaction name as the TII writes it. |
| description | The TII transaction description, if any, then: `Prepares an UNSIGNED {network} transaction for {scope}/{name}:{version}. Nothing is signed or submitted. Call fluent_get_skill for this protocol before using this tool.` |
| input schema | Self-contained; see below. |
| output schema | The `PreparedTransaction` schema, with every subschema inlined. |
| annotations | `readOnlyHint: true`, `destructiveHint: false`, `idempotentHint: false`, `openWorldHint: true`. |

The input schema starts from the transaction's `params` and has no `$ref`:

- `https://tx3.land/specs/v1beta0/tii#/$defs/{Name}` and the legacy
  `https://tx3.land/specs/v1beta0/core#{Name}` are replaced by the TII
  specification's definitions: `Address` is a string described as a bech32
  address, `Bytes` a hex string with an optional `0x`, `UtxoRef` a string
  matching `^(0x)?[0-9a-fA-F]{64}#[0-9]+$`, `AnyAsset` an object with
  `policy`, `asset_name` and `amount`, and `Utxo` an object;
- `#/components/schemas/{Name}` is replaced by the TII's own component;
- keywords written next to a `$ref`, such as a `description`, are kept;
- the schema is built per deployment, from its profile;
- after the parameters come one required string property per party the
  transaction reads and the deployment profile does not bind (named as the
  party in lowercase and described as its bech32 address), then every
  environment field the transaction reads and the profile does not bind,
  required when the TII environment requires it. What a transaction reads is
  the set of names its TIR expects: a TII declares every party and
  environment field of the protocol, used by that transaction or not;
- values the profile binds, and parties and environment fields the
  transaction never reads, are left out entirely, and `additionalProperties`
  is `false`, so the caller cannot supply them either.

Every other keyword of the TII schemas (`description`, `minimum`, `pattern`,
`enum`, …) and the order of `required` are kept. A registration's tools cannot
be built, and it is reported as `registration_unavailable`, when a `$ref`
cannot be resolved or is recursive, when a transaction's TIR cannot be
decoded, when a tool name is too long or shared by
two of its transactions, or when a parameter, party and environment field
share an argument name (names are compared in lowercase, bound or not). Two
tools with the same name, across deployments or with a fixed tool, are an
error for the whole catalog.

| Fixed tool | Input | Output | Annotations |
| --- | --- | --- | --- |
| `fluent_get_skill` | `{ protocol }`: a registration slug or `scope/name` | `{ protocol: { scope, name, version, registration_slug }, skill_revision, dependencies, deployments: [{ profile, network, revision, tools: [{ tx, tool }], bound }], markdown }`: `deployments` are the caller's selected deployments of the protocol, and `markdown` is the skill body with a generated `## Deployments` section after its `# ` title (see below). A protocol with no selected deployment is `unknown_protocol`. | read-only, idempotent, closed world |
| `fluent_inspect_address` | `{ address }` | an `AddressReport` object | read-only, idempotent, closed world |

Skills are network-agnostic, so `fluent_get_skill` supplies what they leave
to the deployment. Each entry of `deployments` names the profile, the network,
the revision, the tool of each transaction, and the parties and environment
fields the profile binds. `markdown` is the skill body with this section
inserted after its first line when that line is a `# ` title, and before the
body otherwise, with one `### {network}` subsection per deployment, in profile
order:

```markdown
## Deployments

Tx3 Fluent serves this protocol, {scope}/{name}:{version}, on: {networks, comma-separated}. Every tool prepares an UNSIGNED transaction. Nothing is signed or submitted.

### {network}

- Profile: `{profile}`.
- Tools: `{tx}` is `{tool}`[; `{tx}` is `{tool}`…].
- Set by the deployment, never ask the user for: {bound names, comma-separated, or "nothing"}.
- Addresses: {the network's address line}
- Run `fluent_inspect_address` on every address before using it, and check its network against {network}.
```

The address line says mainnet addresses start with `addr1` and stake
addresses with `stake1`, with real ADA; on preprod and preview, that addresses
start with `addr_test1` and `stake_test1`, look the same on both testnets so
the network must be confirmed with the user, and that test ADA has no
monetary value.

## Preparing transactions

`fluent_core::Engine` is built once at startup from the configuration and the
loaded registrations. For each eligible [deployment](#deployments) it builds
one Rust SDK client (`Protocol::client()`) against the TRP endpoint of the
deployment's network (`[networks.<network>].trp_url`), with the
`dmtr-api-key` header when that network's `trp_api_key_env` is set, and with
the deployment's profile selected.

`Engine::prepare(PrepareRequest { registration, profile, tx, args })`:

1. Finds the deployment `{registration}/{profile}` (`unknown_protocol`,
   naming the deployment id, also for an ineligible profile) and the
   transaction by its TII name (`unknown_transaction`).
2. Rejects any argument named like a party or environment field the profile
   binds, compared in lowercase (`invalid_arguments`, "deployment-bound value
   cannot be overridden").
3. Validates the arguments against the transaction's tool
   [input schema](#tool-catalog) with the `jsonschema` crate, so unknown keys,
   missing required arguments, wrong types and broken patterns are rejected
   (`invalid_arguments`). `details.violations` lists `{ path, message }` per
   violation, where `path` is a JSON Pointer into the arguments and the
   message never quotes the value.
4. Binds each party argument with `Party::address`, passes the rest as
   arguments, and resolves. The SDK adds the profile's environment values and
   encodes every argument (`tii::encode`). The call is bounded by
   `limits.resolver_timeout_secs` (`resolver_timeout`).
5. Decodes the returned CBOR into the summary (below) and compares the
   resolver's transaction hash with the Blake2b-256 of the body bytes. A
   difference is `internal`, with both hashes in `details`.

Resolver errors are classified as follows. Details never carry an address,
an amount, a UTxO or an argument value. The `insufficient_funds` message
names the amounts the input needed (lovelace also in ADA), plus fees, and
tells the caller to fund the address or lower the amount; like every
message, it is returned to the caller and never logged.

| TRP / SDK error | Code | Details |
| --- | --- | --- |
| `InputNotResolved` whose query has a `min_amount` | `insufficient_funds` | `input`; `query.has_address`, `query.refs` (count); `search_space.matched` (count) |
| `InputNotResolved` without one | `input_not_resolved` | as above |
| `TxScriptFailure` | `script_failure` | `logs`: the first 20 lines |
| `MissingTxArg` | `invalid_arguments` | the argument name |
| `UnsupportedTir` | `registration_unavailable` | |
| `NetworkError`, `HttpError` | `resolver_unavailable` | `network`; `status` when the resolver answered |
| timeout | `resolver_timeout` | `timeout_secs` |
| unknown transaction | `unknown_transaction` | |
| `InvalidTirEnvelope`, `InvalidTirBytes`, `UnsupportedTxEra` | `registration_unavailable` | |
| `DeserializationError`, other JSON-RPC errors, `UnknownError`, `UnsupportedEra` | `resolver_unavailable` | `network` |
| an argument the SDK cannot encode, an unknown party | `invalid_arguments` | |

`fluent_core::summary::decode(tx_hex)` is a pure function over the CBOR alone,
never the arguments, so the summary is an independent check of what the
resolver built. It reads one complete Conway-era transaction and returns its
hash (Blake2b-256 of the body bytes) and a `TransactionSummary`: inputs as
`<tx_hash>#<index>`; outputs with bech32 addresses (base58 for Byron),
lovelace and native assets; the fee; minted (positive) and burned (negative)
assets; the validity interval; and the required signers. Anything else is an
`internal` error.

Nothing the engine logs contains an argument value or an API key.

## Shared contracts

- `fluent_core::address::inspect`: decodes one address into an
  `AddressReport` (the JSON above, deriving `schemars::JsonSchema`). Malformed
  input is `invalid_arguments` naming the `address` argument; neither the
  message nor the details quote the input.
- `fluent_core::config::Config`: the model above; `Config::load`,
  `Config::redacted`.
- `fluent_core::error::FluentError`: `code()` returns a stable `ErrorCode`
  (`invalid_arguments`, `unknown_transaction`, `unknown_protocol`,
  `registration_unavailable`, `network_mismatch`, `insufficient_funds`,
  `input_not_resolved`, `script_failure`, `resolver_timeout`,
  `resolver_unavailable`, `quota_exhausted`, `unauthorized`, `internal`),
  `message()` is for people, and `details()` is optional JSON. None of them
  contains credentials or complete argument values. `Violation`
  (`path`, `message`) and `InputDiagnostic` (counts only) carry the
  structured details of `invalid_arguments` and unresolved inputs.
- `fluent_core::envelope::PreparedTransaction`: the unsigned-transaction
  result. `protocol` names the registration slug, the deployment's `profile`
  and, as `registration_revision`, the deployment's revision. `status`, `signed`, `submitted` and `next_steps` are fixed values, and
  it derives `schemars::JsonSchema` for use as an MCP output schema.
- `fluent_core::registration`: the async `load(&Config)` returns a `Catalog`
  of the deployments the configuration's networks serve, and the rejected
  bundles; `load_dir` serves every network, and `load_dir_with` takes an
  `OciFetcher`, for example one with another timeout. `Catalog` maps slug →
  `Arc<Registration>` (`get`, `iter`) and holds every eligible `Deployment`
  (`deployment(slug, profile)`, `deployments`, `deployments_of`) and each
  registration's ineligible profiles (`ineligible`). `Registration` exposes
  its `Manifest`, `SkillDocument`, TII, digests, deployable profiles and, for
  registry bundles, `provenance()`, and cannot be changed once loaded.
  `Deployment` gives its `id()` (`{slug}/{profile}`), network and revision.
- `fluent_core::registry`: `OciFetcher::fetch_artifact(&RegistrySource)`
  returns a `FetchedArtifact` (the verified TII and skill bytes, its
  `Provenance` and whether it came from the cache) or a `FetchError` naming
  the failed check.
- `fluent_core::catalog`: `build_tools(&Deployment)` and `fixed_tools()`
  return `ToolDescriptor`s (`name`, `title`, `description`, `input_schema`,
  `output_schema`, `annotations`, `registration_slug`, `profile`, `tx_name`);
  `all_tools(&Catalog)` returns both and rejects duplicate names.
  `catalog::schema::inline` is the pure `$ref` inliner, and `SkillResult` is
  the `fluent_get_skill` result.
- `fluent_core::engine`: `Engine::new(&Config, &Catalog)`,
  `Engine::prepare(PrepareRequest)`, `ArgumentRules` (the argument checks of
  one transaction) and `resolver::SCRIPT_LOG_LINES`.
- `fluent_core::summary`: `decode(tx_hex) -> Summary { tx_hash, transaction }`.
- `fluent_server::mcp`: `FluentHandler` (the rmcp `ServerHandler` over an
  `Arc<Catalog>`, an `Arc<Engine>` and a `ToolScope`), `ToolScope`
  (`visible_deployments`, the deployment ids one request sees),
  `ConfiguredSelections` (the `[[selections]]` of a server without a store), `INSTRUCTIONS` (at most 512 characters) and
  `error_json`. `FluentHandler::for_request` gives each HTTP request its own
  handler, whose `principal()` is the `Principal` that request authenticated
  as; `request_principal` reads the one attached to a request.
- `fluent_server::http`: `HttpServer` (`bind`, `local_addr`, `run`),
  `router`, `shutdown_signal` and `MAX_BODY_BYTES`; `http::auth`:
  `Authenticator`, the `require_auth` middleware, `Principal` (`sub`,
  `email`) and `ProtectedResourceMetadata`. `HttpServer::bind_with_site` also
  serves a `Site`.
- `fluent_server::site`: `Site` (`new` over the configuration, a `Store` and
  the catalog, `None` when disabled; `router`); `site::oidc::Oidc` (the
  sign-in client: `begin`, `finish` → `Identity`); `site::session::Cookies`
  (signed `Session` and `PendingLogin` cookies).

## License

Apache-2.0. See [LICENSE](LICENSE).
