//! Registration bundles in `tests/fixtures/registrations/` load, or are
//! rejected by the rule they break, and yield their eligible deployments.

use std::fs;
use std::path::{Path, PathBuf};

use fluent_core::catalog::{DeploymentTool, skill_result};
use fluent_core::registration::{Ineligible, Loaded, Network, Registration, load_dir};
use fluent_core::{Config, ErrorCode};

fn fixtures(dir: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/registrations")
        .join(dir)
}

async fn load(dir: &Path) -> Loaded {
    load_dir(dir)
        .await
        .unwrap_or_else(|err| panic!("{}: {err}", dir.display()))
}

/// A configuration with resolvers for `networks` only.
fn config_with_networks(dir: &Path, networks: &[&str]) -> Config {
    let mut text = format!(
        "[registrations]\ndir = {:?}\n[auth]\nmode = \"none\"\n\
         [[selections]]\nregistration = \"x\"\nprofile = \"y\"\n",
        dir.display().to_string()
    );
    for network in networks {
        text.push_str(&format!(
            "[networks.{network}]\ntrp_url = \"https://{network}.example\"\n"
        ));
    }
    Config::from_toml_str(&text, std::iter::empty::<(String, String)>())
        .expect("a valid configuration")
}

/// Values computed outside Fluent, from the fixture directory:
///
/// ```sh
/// t="sha256:$(sha256sum $slug/$tii | cut -d' ' -f1)"
/// s="sha256:$(sha256sum $slug/SKILL.md | cut -d' ' -f1)"
/// printf '%s' "$t$s$profile$network" | sha256sum | cut -c1-12
/// ```
struct Expected {
    slug: &'static str,
    protocol: &'static str,
    tii_digest: &'static str,
    skill_digest: &'static str,
    /// `(profile, network, revision)` of every deployable profile.
    deployments: &'static [(&'static str, Network, &'static str)],
}

const VALID: [Expected; 2] = [
    Expected {
        slug: "strike_staking",
        protocol: "strike-finance/strike-staking:0.1.0",
        tii_digest: "sha256:8da7d6658f6083325a644b7e1c6af6dc57494a7baf1addd7ed624499a2064bd3",
        skill_digest: "sha256:9d3555013e95d2b71af7347b89c5ff4746325040e7c49634f00db68154f6a1bb",
        deployments: &[
            ("mainnet", Network::Mainnet, "f8c96657cc82"),
            ("preprod", Network::Preprod, "3a2c0e197ac3"),
            ("preview", Network::Preview, "339650c90d19"),
        ],
    },
    Expected {
        slug: "transfer",
        protocol: "unknown/unknown:0.0.1",
        tii_digest: "sha256:8d5d715f300e618373b588af96f0cfb9b0a3904b3a34fc0038f72ebb1695da31",
        skill_digest: "sha256:448fb5bf8639b9f6c546c12d40e8f0c8b99c40b614e20f7eba034270fd253169",
        deployments: &[("preprod", Network::Preprod, "0032cd059bfb")],
    },
];

fn assert_matches(registration: &Registration, expected: &Expected) {
    assert_eq!(registration.slug(), expected.slug);
    assert_eq!(registration.protocol_id(), expected.protocol);
    assert_eq!(registration.tii_digest(), expected.tii_digest);
    assert_eq!(registration.skill_digest(), expected.skill_digest);
    let deployable: Vec<(&str, Network, &str)> = registration
        .deployable_profiles()
        .iter()
        .map(|p| (p.profile.as_str(), p.network, p.revision.as_str()))
        .collect();
    assert_eq!(deployable, expected.deployments);
}

#[tokio::test]
async fn valid_bundles_load_with_independently_computed_digests() {
    let dir = fixtures("valid");
    let loaded = load(&dir).await;
    assert!(loaded.rejected.is_empty(), "{:?}", loaded.rejected);

    let catalog = &loaded.catalog;
    assert_eq!(catalog.len(), 2);
    let slugs: Vec<&str> = catalog.iter().map(|r| r.slug()).collect();
    assert_eq!(slugs, ["strike_staking", "transfer"]);
    for expected in &VALID {
        let registration = catalog.get(expected.slug).unwrap();
        assert_matches(registration, expected);
        assert_eq!(registration.bundle(), dir.join(expected.slug));
        assert_matches(
            &Registration::load(dir.join(expected.slug)).await.unwrap(),
            expected,
        );
        for (profile, network, revision) in expected.deployments {
            let deployment = catalog.deployment(expected.slug, profile).unwrap();
            assert_eq!(deployment.id(), format!("{}/{profile}", expected.slug));
            assert_eq!(deployment.network(), *network);
            assert_eq!(deployment.revision(), *revision);
        }
    }
    assert!(catalog.get("transfer_preprod").is_none());
    assert!(catalog.deployment("transfer", "local").is_none());
}

#[tokio::test]
async fn eligible_deployments_are_named_profiles_with_a_served_network() {
    let dir = fixtures("valid");
    let catalog = load(&dir)
        .await
        .catalog
        .served_by(&config_with_networks(&dir, &["preprod", "mainnet"]));

    let ids: Vec<String> = catalog
        .deployments_of("strike_staking")
        .map(|d| d.id())
        .collect();
    assert_eq!(ids, ["strike_staking/mainnet", "strike_staking/preprod"]);
    assert_eq!(
        catalog.ineligible("strike_staking"),
        [
            Ineligible {
                profile: "local".to_string(),
                reason: "not a deployment profile: only mainnet, preprod and preview are"
                    .to_string(),
            },
            Ineligible {
                profile: "preview".to_string(),
                reason: "the server has no [networks.preview] table".to_string(),
            },
        ]
    );

    let all: Vec<String> = catalog.deployments().map(|d| d.id()).collect();
    assert_eq!(
        all,
        [
            "strike_staking/mainnet",
            "strike_staking/preprod",
            "transfer/preprod"
        ]
    );
}

#[tokio::test]
async fn a_registration_without_an_eligible_deployment_still_loads() {
    let loaded = load(&fixtures("no_eligible")).await;
    assert!(loaded.rejected.is_empty(), "{:?}", loaded.rejected);
    let registration = loaded.catalog.get("local_only").unwrap();
    assert!(registration.deployable_profiles().is_empty());
    assert_eq!(loaded.catalog.deployments().count(), 0);
    assert_eq!(loaded.catalog.ineligible("local_only").len(), 1);
}

#[tokio::test]
async fn loaded_registrations_expose_tii_and_skill() {
    let loaded = load(&fixtures("valid")).await;

    let strike = loaded.catalog.get("strike_staking").unwrap();
    let mut txs: Vec<&str> = strike
        .tii()
        .transactions
        .keys()
        .map(String::as_str)
        .collect();
    txs.sort_unstable();
    assert_eq!(txs, ["add_stake", "stake", "withdraw_stake"]);
    assert!(
        strike.tii().profiles["mainnet"]
            .parties
            .contains_key("stakingscript")
    );
    assert_eq!(strike.manifest().tii_path(), "strike-staking.tii");
    let skill = strike.skill();
    assert_eq!(skill.name, "strike-staking-mainnet");
    assert_eq!(skill.revision, 1);
    assert_eq!(skill.dependencies[0].id, "strike_balance");
    assert_eq!(skill.dependencies[0].required_for, ["stake", "add_stake"]);
    assert!(skill.body.starts_with("# strike-staking-mainnet\n"));

    let transfer = loaded.catalog.get("transfer").unwrap();
    assert!(transfer.protocol().txs().contains_key("transfer"));
    assert_eq!(transfer.tii().protocol.name, "unknown");
}

#[tokio::test]
async fn get_skill_lists_every_tool_and_bound_name_per_deployment() {
    let loaded = load(&fixtures("valid")).await;
    let catalog = &loaded.catalog;
    let strike = catalog.get("strike_staking").unwrap();
    let mainnet = catalog.deployment("strike_staking", "mainnet").unwrap();
    let preprod = catalog.deployment("strike_staking", "preprod").unwrap();
    let result = skill_result(strike, &[mainnet, preprod]).expect("the skill result");

    let tools = |profile: &str| -> Vec<DeploymentTool> {
        ["add_stake", "stake", "withdraw_stake"]
            .into_iter()
            .map(|tx| DeploymentTool {
                tx: tx.to_string(),
                tool: format!("strike_staking_{profile}_{tx}"),
            })
            .collect()
    };
    assert_eq!(result.deployments.len(), 2);
    assert_eq!(result.deployments[0].tools, tools("mainnet"));
    assert_eq!(result.deployments[0].revision, "f8c96657cc82");
    assert_eq!(
        result.deployments[0].bound,
        [
            "mint_policy_id",
            "staking_asset_name",
            "staking_policy_id",
            "stakingscript",
            "strike_script_ref",
            "tracker_asset_name",
        ]
    );
    assert_eq!(result.deployments[1].tools, tools("preprod"));
    assert!(result.deployments[1].bound.is_empty());
    assert!(result.markdown.contains("## Deployments\n"));
    assert!(result.markdown.contains("### mainnet\n"));
    assert!(result.markdown.contains("### preprod\n"));
    assert!(result.markdown.contains(
        "- Tools: `add_stake` is `strike_staking_mainnet_add_stake`; `stake` is \
         `strike_staking_mainnet_stake`; `withdraw_stake` is \
         `strike_staking_mainnet_withdraw_stake`.\n"
    ));
    assert!(result.markdown.contains(
        "- Set by the deployment, never ask the user for: mint_policy_id, staking_asset_name, \
         staking_policy_id, stakingscript, strike_script_ref, tracker_asset_name.\n"
    ));
}

#[tokio::test]
async fn every_invalid_fixture_is_rejected_with_its_rule() {
    let dir = fixtures("invalid");
    let loaded = load(&dir).await;
    assert!(loaded.catalog.is_empty());

    let expected = [
        (
            "deployment_table",
            ErrorCode::RegistrationUnavailable,
            "invalid registration.toml: deployments are selected, not configured: remove \
             `[deployment]`",
        ),
        (
            "malformed_tii",
            ErrorCode::RegistrationUnavailable,
            "malformed TII: missing field `transactions`",
        ),
        (
            "old_frontmatter",
            ErrorCode::RegistrationUnavailable,
            "invalid skill SKILL.md: frontmatter `network` was removed",
        ),
        (
            "unknown_dependency",
            ErrorCode::RegistrationUnavailable,
            "invalid skill SKILL.md: dependency `sender_address` is required for `swap`, which \
             the TII does not define",
        ),
    ];
    assert_eq!(
        loaded.rejected.len(),
        expected.len(),
        "{:?}",
        loaded.rejected
    );
    for (rejection, (name, code, rule)) in loaded.rejected.iter().zip(expected) {
        let bundle = dir.join(name);
        let message = rejection.error.message();
        assert_eq!(rejection.bundle, bundle);
        assert_eq!(rejection.error.code(), code, "{name}: {message}");
        assert!(
            message.contains(&bundle.display().to_string()),
            "{name}: {message}"
        );
        assert!(message.contains(rule), "{name}: {message}");
    }
}

#[tokio::test]
async fn duplicate_slugs_reject_every_claimant() {
    let dir = fixtures("duplicate_slug");
    let loaded = load(&dir).await;
    assert!(loaded.catalog.is_empty());
    assert_eq!(loaded.rejected.len(), 2, "{:?}", loaded.rejected);

    for (rejection, (own, other)) in loaded
        .rejected
        .iter()
        .zip([("first", "second"), ("second", "first")])
    {
        let message = rejection.error.message();
        assert_eq!(rejection.bundle, dir.join(own));
        assert_eq!(rejection.error.code(), ErrorCode::RegistrationUnavailable);
        assert!(
            message.starts_with(&format!(
                "registration {} is unavailable: duplicate slug `transfer`, also used by",
                dir.join(own).display()
            )),
            "{message}"
        );
        assert!(
            message.ends_with(&dir.join(other).display().to_string()),
            "{message}"
        );
    }
}

/// A fresh, empty registrations directory under the test target directory.
fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("registrations")
        .join(name);
    if dir.exists() {
        fs::remove_dir_all(&dir).expect("clear scratch directory");
    }
    fs::create_dir_all(&dir).expect("create scratch directory");
    dir
}

/// Copies the valid transfer bundle into `dir/name`.
fn transfer_copy(dir: &Path, name: &str) -> PathBuf {
    let source = fixtures("valid/transfer");
    let bundle = dir.join(name);
    fs::create_dir_all(&bundle).expect("create bundle directory");
    for entry in fs::read_dir(source).expect("read transfer fixture") {
        let entry = entry.expect("read transfer fixture entry");
        fs::copy(entry.path(), bundle.join(entry.file_name())).expect("copy fixture file");
    }
    bundle
}

fn edit(path: PathBuf, from: &str, to: &str) {
    let text = fs::read_to_string(&path).expect("read bundle file");
    assert!(text.contains(from), "{} lacks {from}", path.display());
    fs::write(&path, text.replacen(from, to, 1)).expect("write bundle file");
}

async fn rejection(bundle: &Path) -> String {
    let Err(err) = Registration::load(bundle).await else {
        panic!("{} loaded", bundle.display());
    };
    let message = err.message();
    assert_eq!(err.code(), ErrorCode::RegistrationUnavailable, "{message}");
    assert!(message.contains(&bundle.display().to_string()), "{message}");
    message
}

#[tokio::test]
async fn rejects_bundles_that_break_the_other_rules() {
    let dir = scratch("other-rules");
    let digest = "sha256:8d5d715f300e618373b588af96f0cfb9b0a3904b3a34fc0038f72ebb1695da31";

    let bundle = transfer_copy(&dir, "tii_digest");
    edit(bundle.join("registration.toml"), "8d5d715f", "0d5d715f");
    assert!(
        rejection(&bundle)
            .await
            .contains("TII digest mismatch: registration.toml declares sha256:0d5d715f")
    );

    let bundle = transfer_copy(&dir, "protocol");
    edit(bundle.join("registration.toml"), "\"0.0.1\"", "\"0.0.2\"");
    assert!(rejection(&bundle).await.contains(
        "protocol mismatch: registration.toml declares unknown/unknown:0.0.2, \
         the TII declares unknown/unknown:0.0.1"
    ));

    let bundle = transfer_copy(&dir, "manifest");
    edit(
        bundle.join("registration.toml"),
        "[skill]",
        "[skill]\nsha = 1",
    );
    let message = rejection(&bundle).await;
    assert!(
        message.contains("invalid registration.toml: line 15: unknown field `sha`"),
        "{message}"
    );

    let bundle = transfer_copy(&dir, "slug");
    edit(bundle.join("registration.toml"), "\"transfer\"", "\"T\"");
    assert!(
        rejection(&bundle)
            .await
            .contains("invalid registration.toml: slug `T` must match")
    );

    let bundle = transfer_copy(&dir, "escape");
    edit(
        bundle.join("registration.toml"),
        "\"SKILL.md\"",
        "\"../SKILL.md\"",
    );
    assert!(
        rejection(&bundle)
            .await
            .contains("skill.path must be a relative path inside the bundle")
    );

    let bundle = transfer_copy(&dir, "no_manifest");
    fs::remove_file(bundle.join("registration.toml")).unwrap();
    assert!(
        rejection(&bundle)
            .await
            .contains("cannot read registration.toml")
    );

    let bundle = transfer_copy(&dir, "no_tii");
    fs::remove_file(bundle.join("protocol.tii")).unwrap();
    assert!(
        rejection(&bundle)
            .await
            .contains("cannot read TII protocol.tii")
    );

    let bundle = transfer_copy(&dir, "no_skill");
    fs::remove_file(bundle.join("SKILL.md")).unwrap();
    assert!(
        rejection(&bundle)
            .await
            .contains("cannot read skill SKILL.md")
    );

    let bundle = transfer_copy(&dir, "no_frontmatter");
    fs::write(bundle.join("SKILL.md"), "# Transfer\n").unwrap();
    assert!(
        rejection(&bundle)
            .await
            .contains("invalid skill SKILL.md: must start with YAML frontmatter")
    );

    let bundle = transfer_copy(&dir, "skill_fields");
    edit(bundle.join("SKILL.md"), "revision: 1", "revision: first");
    let message = rejection(&bundle).await;
    assert!(
        message.contains("invalid skill SKILL.md: invalid frontmatter:"),
        "{message}"
    );

    // Each removed binding key is named.
    for key in ["protocol", "tii_digest", "network"] {
        let bundle = transfer_copy(&dir, &format!("old_{key}"));
        edit(
            bundle.join("SKILL.md"),
            "revision: 1\n",
            &format!("revision: 1\n{key}: x\n"),
        );
        let message = rejection(&bundle).await;
        assert!(
            message.contains(&format!(
                "invalid skill SKILL.md: frontmatter `{key}` was removed"
            )),
            "{message}"
        );
    }

    let bundle = transfer_copy(&dir, "skill_dependency");
    edit(bundle.join("SKILL.md"), "[transfer]", "[transfer, swap]");
    assert!(rejection(&bundle).await.contains(
        "invalid skill SKILL.md: dependency `sender_address` is required for `swap`, which the \
         TII does not define"
    ));

    // The skill path defaults to SKILL.md when [skill] is left out.
    let bundle = transfer_copy(&dir, "default_skill_path");
    edit(
        bundle.join("registration.toml"),
        "[skill]\npath = \"SKILL.md\"\n",
        "",
    );
    Registration::load(&bundle).await.unwrap();

    // A skill bound to the right TII, but the manifest omits the optional
    // digest: still loads.
    let bundle = transfer_copy(&dir, "no_declared_digest");
    edit(
        bundle.join("registration.toml"),
        &format!("tii_digest = \"{digest}\""),
        "",
    );
    Registration::load(&bundle).await.unwrap();
}

/// The transfer bundle turned into a registry bundle in `dir/name`; nothing
/// listens on its registry URL.
fn registry_copy(dir: &Path, name: &str) -> PathBuf {
    let bundle = transfer_copy(dir, name);
    edit(
        bundle.join("registration.toml"),
        "source = \"local\"",
        "source = \"registry\"\n\n[protocol.registry]\nurl = \"http://127.0.0.1:9\"\n\
         ref = \"open-tx3/transfer:0.1.1\"\nmanifest_digest = \
         \"sha256:8d0f5230c24c8d2c88b7dc7d37ccd643dc60e6c589d7a2d495ed84b3b04cf46a\"",
    );
    bundle
}

#[tokio::test]
async fn registry_bundles_carry_neither_tii_nor_skill() {
    let dir = scratch("registry");
    // Each is rejected before any fetch.
    let bundle = registry_copy(&dir, "tii");
    edit(
        bundle.join("registration.toml"),
        "[skill]\npath = \"SKILL.md\"\n",
        "",
    );
    fs::remove_file(bundle.join("SKILL.md")).unwrap();
    assert!(rejection(&bundle).await.contains(
        "a registry-sourced bundle must not carry protocol.tii: its TII comes only from the \
         registry"
    ));

    let bundle = registry_copy(&dir, "skill_file");
    edit(
        bundle.join("registration.toml"),
        "[skill]\npath = \"SKILL.md\"\n",
        "",
    );
    fs::remove_file(bundle.join("protocol.tii")).unwrap();
    assert!(rejection(&bundle).await.contains(
        "a registry-sourced bundle must not carry SKILL.md: its skill comes only from the \
         registry"
    ));

    let bundle = registry_copy(&dir, "skill_table");
    fs::remove_file(bundle.join("protocol.tii")).unwrap();
    fs::remove_file(bundle.join("SKILL.md")).unwrap();
    let message = rejection(&bundle).await;
    assert!(
        message.contains(
            "invalid registration.toml: [skill] is not allowed when source = \"registry\": \
             registry bundles take their skill from the artifact"
        ),
        "{message}"
    );
}

#[tokio::test]
async fn a_rejected_bundle_does_not_stop_the_others() {
    let dir = scratch("mixed");
    transfer_copy(&dir, "good");
    let bad = transfer_copy(&dir, "bad");
    edit(
        bad.join("registration.toml"),
        "\"transfer\"",
        "\"transfer_other\"",
    );
    fs::write(bad.join("protocol.tii"), "not json").unwrap();
    fs::create_dir_all(dir.join(".cache")).unwrap();
    fs::write(dir.join(".cache/ignored.tii"), "not json").unwrap();
    fs::write(dir.join("README.md"), "Registrations for this host.\n").unwrap();

    let loaded = load(&dir).await;
    let slugs: Vec<&str> = loaded.catalog.iter().map(|r| r.slug()).collect();
    assert_eq!(slugs, ["transfer"]);
    assert_eq!(loaded.rejected.len(), 1);
    assert_eq!(loaded.rejected[0].bundle, bad);
    assert!(
        loaded.rejected[0]
            .error
            .message()
            .contains("TII digest mismatch")
    );
}

#[tokio::test]
async fn an_unreadable_directory_fails_the_load() {
    let dir = fixtures("does-not-exist");
    let err = load_dir(&dir).await.unwrap_err();
    assert_eq!(err.code(), ErrorCode::RegistrationUnavailable);
    let message = err.message();
    assert!(message.contains(&dir.display().to_string()), "{message}");
    assert!(
        message.contains("cannot read the registrations directory"),
        "{message}"
    );
}
