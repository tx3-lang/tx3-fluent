# Self-hosting Tx3 Fluent

This guide is for an operator who runs their own Fluent: the container image
over HTTP, or the `fluent` binary as a local stdio process for a desktop MCP
client. Both are the same engine and read the same configuration and
registration bundles. The [README](../README.md) is the reference for every
configuration key and bundle rule; this guide walks through them in order.

## Prerequisites

- For HTTP in a container: Docker (or any OCI runtime). The image is
  `ghcr.io/tx3-lang/tx3-fluent`, for `linux/amd64` and `linux/arm64`: `latest`
  follows `main`, `vX.Y.Z` and `vX.Y` follow releases, and `sha-<commit>` names
  one build.
- For stdio, or to run the `fluent` CLI on the host: Rust (`rustup`) and a
  checkout of this repository. Build and install the binary with

  ```sh
  cargo install --locked --path crates/fluent-server
  ```

  which puts `fluent` in `~/.cargo/bin`. The pinned toolchain in
  `rust-toolchain.toml` is installed on first use.
- A TRP endpoint for each network you prepare transactions on, such as
  `https://cardano-preprod.trp-m1.demeter.run`, and its API key when it needs
  one.
- One registration bundle per protocol version you want to offer. It is
  served on each of its TII profiles `mainnet`, `preprod` and `preview` whose
  network you configure; you pick which of those deployments clients see.

## Quick start

From a checkout of this repository, serve the fixture transfer registration
on preprod.

1. Make a directory for the server and copy the bundle into it:

   ```sh
   mkdir -p ~/fluent/registrations
   cp -R crates/fluent-core/tests/fixtures/registrations/valid/transfer ~/fluent/registrations/
   ```

2. Write `~/fluent/fluent.toml`:

   ```toml
   [server]
   listen = "0.0.0.0:8080"

   [registrations]
   dir = "/data/registrations"

   [networks.preprod]
   trp_url = "https://cardano-preprod.trp-m1.demeter.run"
   trp_api_key_env = "TRP_PREPROD_API_KEY"

   [auth]
   mode = "token"
   token_env = "FLUENT_API_TOKEN"

   [[selections]]
   registration = "transfer"
   profile = "preprod"
   ```

   The paths are the container's: `~/fluent` is mounted at `/data`.
   `[[selections]]` lists the deployments clients see, here the transfer
   registration on preprod (see [Deployments](#deployments)).

3. Start the container, with a fresh bearer token. To try the source before a
   release, build the image yourself with `docker build -t tx3-fluent .` and
   use `tx3-fluent` in place of the image name.

   ```sh
   export FLUENT_API_TOKEN=$(openssl rand -hex 32)
   docker run -d --name fluent -p 127.0.0.1:8080:8080 \
     -e FLUENT_API_TOKEN -e TRP_PREPROD_API_KEY \
     -v ~/fluent:/data ghcr.io/tx3-lang/tx3-fluent:latest
   ```

4. Check it:

   ```sh
   curl http://127.0.0.1:8080/healthz
   npx @modelcontextprotocol/inspector --cli http://127.0.0.1:8080/mcp \
     --transport http --header "Authorization: Bearer $FLUENT_API_TOKEN" --method tools/list
   ```

   `healthz` answers `{"status":"ok","version":"…"}` and the tool list holds
   `transfer_preprod_transfer`, `fluent_get_skill` and
   `fluent_inspect_address`. `docker logs fluent` shows the startup: one line
   per rejected bundle, then `serving MCP over HTTP` with the number of
   registrations and tools.

5. For stdio, install `fluent` as above and write a copy of the
   configuration that names the bundles by their host path:

   ```sh
   sed "s#/data/registrations#$HOME/fluent/registrations#" ~/fluent/fluent.toml > ~/fluent/stdio.toml
   fluent registrations check --config ~/fluent/stdio.toml
   npx @modelcontextprotocol/inspector --cli fluent serve --stdio --config ~/fluent/stdio.toml \
     -- --method tools/list
   ```

   Then register it with a desktop client as [the stdio guide](stdio.md)
   shows.

The same setup with Docker Compose is [`docker-compose.yml`](../docker-compose.yml)
at the repository root: put `fluent.toml` and `registrations/` next to it and
run `docker compose up -d`.

## The container

The image runs `fluent serve --http --config /data/fluent.toml` as user `fluent`
(uid 1000) and exposes port 8080.

| Path | Holds |
| --- | --- |
| `/data/fluent.toml` | The configuration. Required. |
| `/data/registrations` | The bundles, when `[registrations].dir` points here. |
| `/data/fluent.sqlite` | The store, when `[store].sqlite_path` points here. |

`/data` is a volume. Mount a host directory or a named volume over it, or
mount the configuration and the bundles separately as the Compose file does.
The server writes to `/data` only for the store and for the registry cache
(`registrations/.cache`), so both must be writable by uid 1000; on Linux,
`chown -R 1000:1000` the host directory or run the container with
`--user "$(id -u):$(id -g)"`. A read-only bundle directory works; registry
artifacts are then fetched on every start.

The server must listen on every interface inside the container: set
`[server].listen = "0.0.0.0:8080"`, or `FLUENT_SERVER__LISTEN=0.0.0.0:8080`.
With the default `127.0.0.1:8080` it starts but the published port reaches
nothing. `auth.mode = "none"` refuses a non-loopback address, so a container
uses `token` or `oidc`.

Any configuration key can instead come from a `FLUENT_*` variable (see
[Environment overrides](../README.md#environment-overrides)), and every
secret comes from the variable its `*_env` key names. Pass them with `-e`,
never in `fluent.toml`.

Other commands run in the same image, for example:

```sh
docker run --rm -v ~/fluent:/data ghcr.io/tx3-lang/tx3-fluent:latest \
  fluent registrations check --config /data/fluent.toml
```

## Reviewed registrations

[`deploy/hosted/registrations/`](../deploy/hosted/registrations/) is the
set the hosted Fluent serves: one registry bundle per published protocol,
each pinned to its artifact's manifest digest and reviewed with it. Its
[README](../deploy/hosted/registrations/README.md) lists every bundle with
its version, digest, eligible deployments and documented operation. Copy the
bundles you want into your `[registrations].dir`; each is only its
`registration.toml`, and Fluent fetches the TII and the skill from
`oci.tx3.land`, checking them against the pinned digests:

```sh
cp -R deploy/hosted/registrations/indigo ~/fluent/registrations/
```

Then list the deployment to expose, and configure its network:

```toml
[networks.mainnet]
trp_url = "https://cardano-mainnet.trp-m1.demeter.run"
trp_api_key_env = "TRP_MAINNET_API_KEY"

[[selections]]
registration = "indigo"
profile = "mainnet"
```

Clients then see the Indigo tools on mainnet, named
`indigo_mainnet_{tx}`, and the protocol's skill through `fluent_get_skill`.

## Authoring a bundle

A bundle is a directory under `[registrations].dir`. There are two kinds.

- **Registry bundles** pin a published protocol artifact by its manifest
  digest. The bundle is only `registration.toml`: the TII and the
  consumption skill are layers of the artifact, and the manifest digest covers
  both, so pinning it is your review of the protocol and of the instructions
  its skill gives the assistant. See
  [Registry artifacts](../README.md#registry-artifacts).
- **Local bundles** carry their own TII and skill, for a protocol that is not
  published, or while you write its skill:

  ```text
  registrations/
    my_protocol/
      registration.toml
      SKILL.md
      protocol.tii
  ```

1. **The TII** (local bundles). Copy the protocol's TII file into the bundle
   as `protocol.tii`. Its `protocol` block names the scope, name and version
   the manifest must repeat, and its profiles named `mainnet`, `preprod` or
   `preview` are the networks the registration can be served on.

2. **`registration.toml`**, the manifest. A local bundle:

   ```toml
   slug = "my_protocol"           # unique; ^[a-z][a-z0-9_]{2,40}$; prefixes the tool names

   [protocol]                      # exactly the TII's protocol block
   scope = "my-org"
   name = "my-protocol"
   version = "0.1.0"
   source = "local"

   [artifact]
   tii = "protocol.tii"            # the default
   tii_digest = "sha256:…"         # optional for local bundles; checked when set

   [skill]                         # local bundles only; optional
   path = "SKILL.md"               # the default
   ```

   The manifest names no network: a `[deployment]` table is rejected
   ("deployments are selected, not configured: remove `[deployment]`").

   A registry bundle sets `source = "registry"`, adds a `[protocol.registry]`
   table with `url`, `ref` and `manifest_digest`, requires
   `artifact.tii_digest`, and has no `[skill]` table:

   ```toml
   [protocol.registry]
   url = "https://oci.tx3.land"
   ref = "my-org/my-protocol:0.1.0"
   manifest_digest = "sha256:…"    # the artifact manifest's content digest

   [artifact]
   tii_digest = "sha256:…"         # the application/tii+json layer digest
   ```

3. **`SKILL.md`** (local bundles), the consumption skill an assistant reads
   through `fluent_get_skill` before calling the protocol's tools. Write it
   as the [skill template](skill-template.md) describes, the same way a
   publisher writes the skill layer of an artifact: YAML frontmatter, then
   Markdown, true for every deployment of the protocol version.

   ```markdown
   ---
   name: my-protocol
   description: Prepares … with my-org/my-protocol; use when the user wants to ….
   license: Apache-2.0
   revision: 1
   dependencies:
     - id: user_address
       description: The user's own bech32 address on the deployment's network.
       required_for: [transfer]
   ---
   # My protocol

   ## Purpose
   …
   ```

   The skill names no network, address prefix or tool: `fluent_get_skill`
   adds a `## Deployments` section after the title that states them for each
   deployment the client sees. `protocol`, `tii_digest` and `network` are no longer
   frontmatter keys, and a skill that still carries one is rejected naming
   it. `dependencies` lists what the assistant must obtain elsewhere, and
   each `required_for` names transactions the TII defines. Bump `revision`
   when you change the skill.

4. **Digests.** `tii_digest` is `sha256:` followed by the SHA-256 of the TII
   file's exact bytes:

   ```sh
   echo "sha256:$(sha256sum protocol.tii | cut -d' ' -f1)"   # shasum -a 256 on macOS
   ```

   Then check every bundle with the configuration you serve:

   ```sh
   fluent registrations check --config fluent.toml
   ```

   It prints a `[[registration]]` table per accepted bundle with its
   `tii_digest` and `skill_digest` (and, for a registry bundle, its
   provenance, including the skill layer digest), one
   `[[registration.deployment]]` table per eligible deployment with its
   profile, network and `revision`, one `[[registration.ineligible]]` table
   per other TII profile with the reason, and a `[[rejected]]` table per
   rejected bundle with the broken rule. A mismatched digest is
   reported with both values, for example `TII digest mismatch:
   registration.toml declares sha256:…, the TII is sha256:…`. The command
   exits non-zero while any bundle is rejected, and warns about a
   registration with no eligible deployment. Each deployment has its own
   revision, which changes whenever the TII, the skill, the profile or the
   network does; hosted users must re-enable a deployment whose revision
   changed.

The full rules are in [Registration bundles](../README.md#registration-bundles).

## Deployments

A deployment is a registration on one network, named `{slug}/{profile}`, for
example `transfer/preprod`. A registration's eligible deployments are its TII
profiles named `mainnet`, `preprod` or `preview` whose network has a
`[networks.<name>]` table. Its tools are named `{slug}_{profile}_{tx}`, such
as `transfer_preprod_transfer`.

Without a store, `[[selections]]` lists the deployments clients see, one
entry each, and is required:

```toml
[[selections]]
registration = "my_protocol"
profile = "preprod"

[[selections]]
registration = "my_protocol"
profile = "mainnet"
```

The server refuses to start when an entry names no eligible deployment, and
the message lists the eligible ones. With `auth.mode = "oidc"` and a
`[store]`, users select their own deployments on the companion site and
`[[selections]]` is an error. `fluent prepare` ignores it.

## Networks and TRP

Each `[networks.<name>]` table gives the TRP endpoint that resolves
transactions on that network, and optionally the variable holding its API
key. A registration is served on `mainnet`, `preprod` and `preview` only
where the table exists; a network with another name, such as a devnet, is
reachable from no deployment.

```toml
[networks.mainnet]
trp_url = "https://cardano-mainnet.trp-m1.demeter.run"
trp_api_key_env = "TRP_MAINNET_API_KEY"

[networks.devnet]
trp_url = "http://host.docker.internal:8164"   # a devnet on the Docker host
```

`trp_url` must not embed credentials. Tune the resolver timeout and the other
limits in `[limits]`; see [the operations guide](operations.md).

## Authentication

`[auth].mode` sets who may call `/mcp`:

| Mode | Use | Configure |
| --- | --- | --- |
| `none` | One user on the same machine. Only loopback listen addresses; never in a container. | `mode = "none"` |
| `token` | A small set of trusted clients. | `mode = "token"`, `token_env` naming the variable with the token. Clients send `Authorization: Bearer <token>`. |
| `oidc` | A public server. Callers sign in with an OpenID Connect issuer. | `issuer`, `jwks_url`, `audience`, and `[server].public_url`. See [the hosted deployment](hosted-deployment.md). |

Generate a token with `openssl rand -hex 32`. A stdio server has no
authentication: whoever starts the process uses it.

## Restart to reload

Fluent reads the configuration and loads every bundle once, at startup. To
add, change or remove a bundle, or change the configuration, edit the files
and restart:

```sh
docker restart fluent            # or: docker compose restart fluent
```

A stdio client restarts the server when you restart the client or reconnect
the server. Over HTTP the server keeps no sessions, so a restart is invisible
to clients: their next request is served without initializing again, and
their next `tools/list` shows the reloaded tools.

## Upgrading

1. Read the release notes for configuration or bundle changes.
2. Pull the new image, or pin its version:
   `docker pull ghcr.io/tx3-lang/tx3-fluent:vX.Y.Z`.
3. Check the configuration and bundles with the new binary before switching:

   ```sh
   docker run --rm -v ~/fluent:/data ghcr.io/tx3-lang/tx3-fluent:vX.Y.Z \
     fluent config check --config /data/fluent.toml
   docker run --rm -v ~/fluent:/data ghcr.io/tx3-lang/tx3-fluent:vX.Y.Z \
     fluent registrations check --config /data/fluent.toml
   ```

4. Replace the container (`docker compose pull && docker compose up -d`).
   The store migrates itself at startup; back up the SQLite file first.

For a stdio install, pull the repository and run
`cargo install --locked --path crates/fluent-server` again.
