//! The hosted registrations in `deploy/hosted/registrations/`: every bundle
//! loads against its pinned registry artifact, served offline from
//! `tests/fixtures/registry/{repository}/{tag}/` (`manifest.json`,
//! `protocol.tii` and `SKILL.md`, byte for byte as published), every
//! artifact's skill follows `docs/skill-template.md`, `fluent_get_skill`
//! adds the deployments section, and every tool asks only for the parties and
//! environment fields its transaction reads.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use fluent_core::catalog::reads::tir_params;
use fluent_core::catalog::{DeploymentTool, SkillDeployment, build_tools, skill_result};
use fluent_core::registration::{Manifest, Network, SkillDocument, load_dir, sha256_digest};
use serde_json::Value;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// The hosted bundles, by slug; each is also its directory name.
const HOSTED: [&str; 16] = [
    "asteria",
    "bodega_market",
    "dano_clmm",
    "fluid_aquarium",
    "githoney_badges",
    "githoney_bounties",
    "hydra_heads",
    "indigo",
    "liqwid_v2",
    "minswap_v2",
    "partner_chain_gov",
    "snek_fun",
    "strike_staking",
    "transfer",
    "vyfi",
    "wingriders_v2",
];

/// The registry every hosted bundle is pinned to.
const REGISTRY_URL: &str = "https://oci.tx3.land";

const MANIFEST_MEDIA_TYPE: &str = "application/vnd.oci.image.manifest.v1+json";

/// The level-two headings of a skill body, in order.
const SECTIONS: [&str; 7] = [
    "Purpose",
    "Before you start",
    "Units",
    "Argument preparation",
    "External dependencies",
    "After preparation",
    "Do not",
];

fn hosted_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../deploy/hosted/registrations")
}

/// The published artifact a manifest is pinned to, as stored in the fixtures.
struct Artifact {
    repository: String,
    tag: String,
    manifest: Vec<u8>,
    tii: Vec<u8>,
    skill: Vec<u8>,
}

impl Artifact {
    fn pinned_by(manifest: &Manifest) -> Artifact {
        let registry = manifest
            .protocol
            .registry
            .as_ref()
            .expect("registry source");
        let (repository, tag) = registry
            .reference
            .rsplit_once(':')
            .expect("ref is repository:tag");
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/registry")
            .join(repository)
            .join(tag);
        let read = |name: &str| {
            fs::read(dir.join(name)).unwrap_or_else(|err| panic!("{}/{name}: {err}", dir.display()))
        };
        Artifact {
            repository: repository.to_string(),
            tag: tag.to_string(),
            manifest: read("manifest.json"),
            tii: read("protocol.tii"),
            skill: read("SKILL.md"),
        }
    }

    /// The artifact's skill, parsed.
    fn skill(&self) -> SkillDocument {
        let text = std::str::from_utf8(&self.skill).expect("the skill is UTF-8");
        SkillDocument::parse(text).unwrap_or_else(|err| panic!("{}: {err}", self.repository))
    }

    /// The TII transaction names.
    fn transactions(&self) -> BTreeSet<String> {
        let tii: Value = serde_json::from_slice(&self.tii).expect("TII is JSON");
        tii["transactions"]
            .as_object()
            .expect("TII transactions")
            .keys()
            .cloned()
            .collect()
    }
}

/// Every hosted bundle's manifest, by directory name; hidden entries and plain
/// files are skipped, as the loader does.
fn bundles() -> Vec<(String, Manifest)> {
    let mut bundles = Vec::new();
    for entry in fs::read_dir(hosted_dir()).expect("read deploy/hosted/registrations") {
        let path = entry.expect("directory entry").path();
        let name = path
            .file_name()
            .expect("bundle name")
            .to_string_lossy()
            .into_owned();
        if name.starts_with('.') || !path.is_dir() {
            continue;
        }
        let text = fs::read_to_string(path.join("registration.toml")).expect("read manifest");
        let manifest = Manifest::from_toml_str(&text).expect("parse manifest");
        bundles.push((name, manifest));
    }
    bundles.sort_by(|a, b| a.0.cmp(&b.0));
    bundles
}

/// A fresh, empty registrations directory under the test target directory.
fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("hosted")
        .join(name);
    if dir.exists() {
        fs::remove_dir_all(&dir).expect("clear scratch directory");
    }
    fs::create_dir_all(&dir).expect("create scratch directory");
    dir
}

/// Copies the bundle `name` into `dir`, pointing its registry URL at `url`.
fn copy_bundle(name: &str, dir: &Path, url: &str) {
    let files: Vec<_> = fs::read_dir(hosted_dir().join(name))
        .expect("read bundle")
        .map(|entry| entry.expect("bundle entry").file_name())
        .collect();
    assert_eq!(
        files,
        ["registration.toml"],
        "{name}: a registry bundle holds only its manifest"
    );
    let source = hosted_dir().join(name);
    let target = dir.join(name);
    fs::create_dir_all(&target).expect("create bundle directory");
    for entry in fs::read_dir(&source).expect("read bundle") {
        let path = entry.expect("bundle entry").path();
        let file = path.file_name().expect("file name");
        if file == "registration.toml" {
            let text = fs::read_to_string(&path).expect("read manifest");
            let line = format!("url = \"{REGISTRY_URL}\"");
            assert_eq!(text.matches(&line).count(), 1, "{name}: {line}");
            let text = text.replace(&line, &format!("url = \"{url}\""));
            fs::write(target.join(file), text).expect("write manifest");
        } else {
            fs::copy(&path, target.join(file)).expect("copy bundle file");
        }
    }
}

#[test]
fn the_hosted_bundles_are_the_reviewed_ones() {
    let names: Vec<String> = bundles().into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, HOSTED);
}

/// The hosted bundles, loaded against a local registry serving their pinned
/// artifacts once each.
async fn load_hosted(name: &str) -> (fluent_core::registration::Loaded, MockServer) {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;

    let dir = scratch(name);
    for (name, manifest) in &bundles() {
        let registry = manifest
            .protocol
            .registry
            .as_ref()
            .expect("registry source");
        assert_eq!(registry.url, REGISTRY_URL, "{name}");
        assert_eq!(registry.reference, manifest.protocol_id(), "{name}");

        let artifact = Artifact::pinned_by(manifest);
        assert_eq!(
            sha256_digest(&artifact.manifest),
            registry.manifest_digest,
            "{name}: the fixture is not the pinned manifest"
        );
        Mock::given(method("GET"))
            .and(path(format!(
                "/v2/{}/manifests/{}",
                artifact.repository, artifact.tag
            )))
            .respond_with(
                ResponseTemplate::new(200).set_body_raw(artifact.manifest, MANIFEST_MEDIA_TYPE),
            )
            .expect(1)
            .mount(&server)
            .await;
        for blob in [artifact.tii, artifact.skill] {
            Mock::given(method("GET"))
                .and(path(format!(
                    "/v2/{}/blobs/{}",
                    artifact.repository,
                    sha256_digest(&blob)
                )))
                .respond_with(
                    ResponseTemplate::new(200).set_body_raw(blob, "application/octet-stream"),
                )
                .expect(1)
                .mount(&server)
                .await;
        }
        copy_bundle(name, &dir, &server.uri());
    }

    let loaded = load_dir(&dir).await.expect("load the hosted bundles");
    assert!(loaded.rejected.is_empty(), "{:?}", loaded.rejected);
    (loaded, server)
}

#[tokio::test]
async fn every_hosted_bundle_loads_against_its_pinned_artifact() {
    let (loaded, _server) = load_hosted("load").await;
    let bundles = bundles();
    let slugs: Vec<&str> = loaded.catalog.iter().map(|r| r.slug()).collect();
    assert_eq!(slugs, HOSTED);

    for (name, manifest) in &bundles {
        let registration = loaded.catalog.get(&manifest.slug).expect("loaded");
        assert_eq!(registration.slug(), name);
        let provenance = registration.provenance().expect("registry provenance");
        let registry = manifest.protocol.registry.as_ref().unwrap();
        assert_eq!(provenance.manifest_digest, registry.manifest_digest);
        assert_eq!(
            Some(registration.tii_digest()),
            manifest.artifact.tii_digest.as_deref()
        );

        let artifact = Artifact::pinned_by(manifest);
        assert_eq!(registration.skill_digest(), sha256_digest(&artifact.skill));
        assert_eq!(provenance.skill_digest, registration.skill_digest());
        assert_eq!(registration.skill(), &artifact.skill());
    }
}

#[tokio::test]
async fn get_skill_puts_the_deployments_section_after_the_title() {
    let (loaded, _server) = load_hosted("get-skill").await;
    let registration = loaded.catalog.get("transfer").expect("loaded");
    let preprod = loaded
        .catalog
        .deployment("transfer", "preprod")
        .expect("the hosted deployment");
    let result = skill_result(registration, &[preprod]).expect("the skill result");

    assert_eq!(
        result.deployments,
        [SkillDeployment {
            profile: "preprod".to_string(),
            network: Network::Preprod,
            revision: preprod.revision().to_string(),
            tools: vec![DeploymentTool {
                tx: "transfer".to_string(),
                tool: "transfer_preprod_transfer".to_string(),
            }],
            bound: Vec::new(),
        }]
    );
    let section = "## Deployments\n\
        \n\
        Tx3 Fluent serves this protocol, open-tx3/transfer:0.1.1, on: preprod. Every tool \
        prepares an UNSIGNED transaction. Nothing is signed or submitted.\n\
        \n\
        ### preprod\n\
        \n\
        - Profile: `preprod`.\n\
        - Tools: `transfer` is `transfer_preprod_transfer`.\n\
        - Set by the deployment, never ask the user for: nothing.\n\
        - Addresses: Preprod addresses start with `addr_test1`, stake addresses with \
        `stake_test1`, and look the same as preview addresses: confirm the network with the \
        user. Preprod ADA has no monetary value; the Cardano testnet faucet gives test ADA.\n\
        - Run `fluent_inspect_address` on every address before using it, and check its network \
        against preprod.\n";
    let body = &registration.skill().body;
    let rest = body
        .strip_prefix("# Transfer\n\n")
        .expect("the published skill starts with its title");
    assert_eq!(result.markdown, format!("# Transfer\n\n{section}\n{rest}"));
    assert_eq!(result.skill_revision, 1);
    assert_eq!(result.dependencies, registration.skill().dependencies);
    assert_eq!(result.protocol.version, "0.1.1");
}

/// The level-two and level-three headings of a Markdown body, outside fenced
/// code blocks, as `(level, text)`.
fn headings(body: &str) -> Vec<(usize, &str)> {
    let mut fenced = false;
    let mut found = Vec::new();
    for line in body.lines() {
        if line.starts_with("```") {
            fenced = !fenced;
        } else if !fenced {
            if let Some(text) = line.strip_prefix("## ") {
                found.push((2, text.trim()));
            } else if let Some(text) = line.strip_prefix("### ") {
                found.push((3, text.trim()));
            }
        }
    }
    found
}

/// Words a network-agnostic skill never uses: network names, address
/// prefixes and Fluent's own tools.
const DEPLOYMENT_WORDS: [&str; 7] = [
    "mainnet",
    "preprod",
    "preview",
    "addr1",
    "addr_test1",
    "stake1",
    "fluent_",
];

#[test]
fn every_artifact_skill_follows_the_template() {
    for (name, manifest) in bundles() {
        let skill = Artifact::pinned_by(&manifest).skill();
        assert_eq!(skill.name, manifest.protocol.name, "{name}");
        assert_eq!(skill.license.as_deref(), Some("Apache-2.0"), "{name}");
        let lowered = skill.body.to_lowercase();
        for word in DEPLOYMENT_WORDS {
            assert!(
                !lowered.contains(word),
                "{name}: the skill names `{word}`, which the deployment section states"
            );
        }
        assert!(
            skill.description.contains("; use when "),
            "{name}: the description must end by saying when to use the skill"
        );
        assert!(
            skill.body.starts_with("# "),
            "{name}: the body must start with a title"
        );

        let headings = headings(&skill.body);
        let sections: Vec<&str> = headings
            .iter()
            .filter(|(level, _)| *level == 2)
            .map(|(_, text)| *text)
            .collect();
        assert_eq!(sections, SECTIONS, "{name}: sections");

        // Level-three headings inside Argument preparation name transactions.
        let mut in_arguments = false;
        let mut prepared = BTreeSet::new();
        for (level, text) in &headings {
            if *level == 2 {
                in_arguments = *text == "Argument preparation";
            } else if in_arguments {
                let tx = text
                    .strip_prefix('`')
                    .and_then(|t| t.strip_suffix('`'))
                    .unwrap_or_else(|| panic!("{name}: `{text}` is not a transaction name"));
                assert!(prepared.insert(tx.to_string()), "{name}: `{tx}` twice");
            }
        }
        let transactions = Artifact::pinned_by(&manifest).transactions();
        assert_eq!(
            prepared, transactions,
            "{name}: one argument-preparation subsection per TII transaction"
        );

        let dependencies = skill
            .body
            .split("## External dependencies")
            .nth(1)
            .and_then(|rest| rest.split("\n## ").next())
            .unwrap_or_default();
        for dependency in &skill.dependencies {
            assert!(
                dependencies.contains(&format!("`{}`", dependency.id)),
                "{name}: External dependencies does not explain `{}`",
                dependency.id
            );
        }
    }
}

/// The parties and environment fields a tool's input schema asks for.
fn asked_names(
    registration: &fluent_core::registration::Registration,
    schema: &Value,
) -> Vec<String> {
    let tii = registration.tii();
    let mut declared: BTreeSet<String> = tii.parties.keys().map(|p| p.to_lowercase()).collect();
    if let Some(fields) = tii
        .environment
        .as_ref()
        .and_then(|e| e["properties"].as_object())
    {
        declared.extend(fields.keys().map(|f| f.to_lowercase()));
    }
    schema["properties"]
        .as_object()
        .expect("properties")
        .keys()
        .filter(|name| declared.contains(&name.to_lowercase()))
        .cloned()
        .collect()
}

#[tokio::test]
async fn every_hosted_tool_asks_only_for_what_its_transaction_reads() {
    let (loaded, _server) = load_hosted("reads").await;
    let mut asked = std::collections::BTreeMap::new();
    for deployment in loaded.catalog.deployments() {
        let registration = deployment.registration();
        for tool in build_tools(deployment).expect("the tools build") {
            let tx = tool.tx_name.as_deref().expect("a transaction tool");
            let read =
                tir_params(&registration.tii().transactions[tx].tir).expect("the TIR decodes");
            let names = asked_names(registration, &tool.input_schema);
            for name in &names {
                assert!(
                    read.contains(name),
                    "{} asks for `{name}`, which it never reads",
                    tool.name
                );
            }
            asked.insert(tool.name.clone(), names);
        }
    }

    // The tools whose deployments used to ask for values nothing reads.
    for (tool, expected) in [
        (
            "hydra_heads_preprod_deposit",
            &["depositscript", "participant"][..],
        ),
        (
            "githoney_bounties_preprod_assign_bounty",
            &["contributor", "vault"],
        ),
        (
            "githoney_badges_preprod_mint_badge",
            &["distributor", "githoney", "registry"],
        ),
        ("asteria_mainnet_create_ship", &["player"]),
        (
            "partner_chain_gov_preprod_register_candidate",
            &[
                "candidate_address",
                "candidate_key",
                "committee_candidate_validator_address",
            ],
        ),
    ] {
        let mut names = asked[tool].clone();
        names.sort();
        assert_eq!(names, expected, "{tool}");
    }
}
