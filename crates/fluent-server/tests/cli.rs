//! End-to-end checks of the `fluent` binary.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use fluent_core::registration::sha256_digest;

fn example(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/config")
        .join(name)
}

/// Runs `fluent` with only the given environment, so the caller's variables
/// cannot leak in as overrides.
fn fluent(args: &[&str], env: &[(&str, &str)]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fluent"))
        .args(args)
        .env_clear()
        .envs(env.iter().copied())
        .output()
        .expect("run fluent")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn prints_its_version() {
    let output = fluent(&["--version"], &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        stdout(&output).trim(),
        format!("fluent {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn config_check_prints_the_redacted_configuration() {
    let secrets = [
        ("TRP_MAINNET_API_KEY", "sentinel-mainnet-6f2a"),
        ("TRP_PREPROD_API_KEY", "sentinel-preprod-91bd"),
        ("FLUENT_SESSION_SECRET", "sentinel-session-0c4e"),
        ("FLUENT_OIDC_CLIENT_ID", "sentinel-client-id-7a13"),
        ("FLUENT_OIDC_CLIENT_SECRET", "sentinel-client-secret-e58d"),
    ];
    let path = example("hosted.toml");
    let output = fluent(
        &["config", "check", "--config", path.to_str().unwrap()],
        &secrets,
    );
    assert!(output.status.success(), "{}", stderr(&output));

    let printed = stdout(&output);
    assert!(printed.contains("[networks.mainnet]"), "{printed}");
    assert!(printed.contains("mode = \"oidc\""), "{printed}");
    assert!(printed.contains("\"<set>\""), "{printed}");
    for (var, value) in secrets {
        assert!(!printed.contains(value), "leaked {var}: {printed}");
        assert!(!stderr(&output).contains(value), "leaked {var} to stderr");
    }
}

#[test]
fn config_check_applies_environment_overrides() {
    let path = example("self-hosted.toml");
    let output = fluent(
        &["config", "check", "--config", path.to_str().unwrap()],
        &[("FLUENT_SERVER__LISTEN", "127.0.0.1:9999")],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("listen = \"127.0.0.1:9999\""),
        "{}",
        stdout(&output)
    );
}

#[test]
fn config_check_rejects_unknown_keys() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = dir.join("unknown-key.toml");
    let text = std::fs::read_to_string(example("self-hosted.toml")).unwrap();
    std::fs::write(&path, format!("{text}\n[auth_extra]\nmode = \"none\"\n")).unwrap();

    let output = fluent(
        &["config", "check", "--config", path.to_str().unwrap()],
        &[],
    );
    assert!(!output.status.success());
    assert!(stdout(&output).is_empty());
    assert!(
        stderr(&output).contains("unknown field"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn config_check_rejects_an_auth_mode_override_that_would_drop_keys() {
    let path = example("self-hosted.toml");
    let output = fluent(
        &["config", "check", "--config", path.to_str().unwrap()],
        &[("FLUENT_AUTH__MODE", "none")],
    );
    assert!(!output.status.success(), "{}", stdout(&output));
    assert!(stdout(&output).is_empty());
    assert!(
        stderr(&output).contains("unknown field `token_env`"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn config_check_reports_a_missing_file() {
    let output = fluent(&["config", "check", "--config", "does-not-exist.toml"], &[]);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("does-not-exist.toml"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn address_inspect_prints_the_report_as_json() {
    let address = "addr_test1vz2fxv2umyhttkxyxp8x0dlpdt3k6cwng5pxj3jhsydzerspjrlsz";
    let output = fluent(&["address", "inspect", address], &[]);
    assert!(output.status.success(), "{}", stderr(&output));

    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(report["input"], address);
    assert_eq!(report["kind"], "shelley_enterprise");
    assert_eq!(report["network"], "preprod_or_preview");
    assert_eq!(report["network_id"], 0);
    assert_eq!(report["payment_credential"]["type"], "key_hash");
    assert_eq!(
        report["payment_credential"]["hash_hex"],
        "9493315cd92eb5d8c4304e67b7e16ae36d61d34502694657811a2c8e"
    );
    assert_eq!(report["stake_credential"], serde_json::Value::Null);
}

#[test]
fn address_inspect_rejects_malformed_input() {
    let output = fluent(&["address", "inspect", "addr1notarealaddress"], &[]);
    assert!(!output.status.success());
    assert!(stdout(&output).is_empty());
    assert!(
        stderr(&output).contains("invalid arguments: address is not valid bech32"),
        "{}",
        stderr(&output)
    );
}

fn registrations(dir: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../fluent-core/tests/fixtures/registrations")
        .join(dir)
}

/// The `[[selections]]` entry of the transfer fixture on preprod.
const SELECT_TRANSFER: &str =
    "[[selections]]\nregistration = \"transfer\"\nprofile = \"preprod\"\n";

/// Writes a minimal configuration reading registrations from `dir`.
fn config_for(name: &str, dir: &Path) -> PathBuf {
    config_selecting(name, dir, SELECT_TRANSFER)
}

/// Writes a minimal configuration reading registrations from `dir`, with
/// `selections` as its `[[selections]]` tables.
fn config_selecting(name: &str, dir: &Path, selections: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.toml"));
    let text = format!(
        "[registrations]\ndir = {}\n\n[networks.preprod]\ntrp_url = \"https://trp.example\"\n\n\
         [auth]\nmode = \"none\"\n\n{selections}",
        toml::Value::String(dir.display().to_string())
    );
    std::fs::write(&path, text).expect("write configuration");
    path
}

fn check_registrations(config: &Path) -> (Output, toml::Table) {
    let config = config.to_str().expect("a UTF-8 path");
    let output = fluent(&["registrations", "check", "--config", config], &[]);
    let report =
        toml::from_str(&stdout(&output)).unwrap_or_else(|err| panic!("{err}: {}", stdout(&output)));
    (output, report)
}

fn rows<'a>(report: &'a toml::Table, key: &str) -> Vec<&'a toml::Table> {
    report[key]
        .as_array()
        .expect("an array of tables")
        .iter()
        .map(|row| row.as_table().expect("a table"))
        .collect()
}

#[test]
fn registrations_check_prints_each_registration_and_its_deployments() {
    let dir = registrations("valid");
    let (output, report) = check_registrations(&config_for("registrations-valid", &dir));
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(!report.contains_key("rejected"), "{report}");
    assert!(!stderr(&output).contains("warning"), "{}", stderr(&output));

    // Digests and revisions computed with sha256sum; see
    // crates/fluent-core/tests/registrations.rs.
    let expected = [
        [
            ("slug", "strike_staking"),
            ("protocol", "strike-finance/strike-staking:0.1.0"),
            (
                "tii_digest",
                "sha256:8da7d6658f6083325a644b7e1c6af6dc57494a7baf1addd7ed624499a2064bd3",
            ),
            (
                "skill_digest",
                "sha256:9d3555013e95d2b71af7347b89c5ff4746325040e7c49634f00db68154f6a1bb",
            ),
        ],
        [
            ("slug", "transfer"),
            ("protocol", "unknown/unknown:0.0.1"),
            (
                "tii_digest",
                "sha256:8d5d715f300e618373b588af96f0cfb9b0a3904b3a34fc0038f72ebb1695da31",
            ),
            (
                "skill_digest",
                "sha256:448fb5bf8639b9f6c546c12d40e8f0c8b99c40b614e20f7eba034270fd253169",
            ),
        ],
    ];
    // Only preprod has a resolver in this configuration.
    let deployments: [&[(&str, &str, &str)]; 2] = [
        &[("preprod", "preprod", "3a2c0e197ac3")],
        &[("preprod", "preprod", "0032cd059bfb")],
    ];
    let ineligible: [&[(&str, &str)]; 2] = [
        &[
            (
                "local",
                "not a deployment profile: only mainnet, preprod and preview are",
            ),
            ("mainnet", "the server has no [networks.mainnet] table"),
            ("preview", "the server has no [networks.preview] table"),
        ],
        &[(
            "local",
            "not a deployment profile: only mainnet, preprod and preview are",
        )],
    ];
    let printed = rows(&report, "registration");
    assert_eq!(printed.len(), expected.len(), "{report}");
    for (((row, fields), deployments), ineligible) in printed
        .into_iter()
        .zip(expected)
        .zip(deployments)
        .zip(ineligible)
    {
        for (key, value) in fields {
            assert_eq!(row[key].as_str(), Some(value), "{key} in {row}");
        }
        let slug = row["slug"].as_str().unwrap();
        assert_eq!(
            row["bundle"].as_str(),
            Some(dir.join(slug).display().to_string().as_str())
        );
        // Local bundles carry no registry provenance.
        assert!(!row.contains_key("provenance"), "{row}");
        let printed: Vec<(&str, &str, &str)> = rows(row, "deployment")
            .into_iter()
            .map(|d| {
                (
                    d["profile"].as_str().unwrap(),
                    d["network"].as_str().unwrap(),
                    d["revision"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(printed, deployments, "{slug}");
        let printed: Vec<(&str, &str)> = rows(row, "ineligible")
            .into_iter()
            .map(|d| {
                (
                    d["profile"].as_str().unwrap(),
                    d["reason"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(printed, ineligible, "{slug}");
    }
}

#[test]
fn registrations_check_warns_about_a_registration_without_deployments() {
    let dir = registrations("no_eligible");
    let (output, report) =
        check_registrations(&config_selecting("registrations-no-eligible", &dir, ""));
    assert!(output.status.success(), "{}", stderr(&output));
    let printed = rows(&report, "registration");
    assert_eq!(printed.len(), 1, "{report}");
    assert!(!printed[0].contains_key("deployment"), "{report}");
    assert!(
        stderr(&output).contains("warning: registration local_only has no eligible deployment"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn registrations_check_loads_without_selections() {
    let config = config_selecting("registrations-unselected", &registrations("valid"), "");
    let (output, report) = check_registrations(&config);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(rows(&report, "registration").len(), 2, "{report}");
    assert!(
        stderr(&output).contains("warning: no [[selections]] entry"),
        "{}",
        stderr(&output)
    );

    // `config check` and `serve` still require one.
    let path = config.to_str().unwrap();
    for args in [
        vec!["config", "check", "--config", path],
        vec!["serve", "--stdio", "--config", path],
    ] {
        let output = fluent(&args, &[]);
        assert!(!output.status.success(), "{args:?}");
        assert!(
            stderr(&output).contains("at least one [[selections]] entry is required"),
            "{args:?}: {}",
            stderr(&output)
        );
    }
}

#[test]
fn registrations_check_refuses_a_selection_that_names_no_eligible_deployment() {
    for (name, selection) in [
        ("registrations-misspelt", ("transfer", "preprd")),
        ("registrations-old-slug", ("transfer_preprod", "preprod")),
        ("registrations-unserved", ("strike_staking", "mainnet")),
    ] {
        let selections = format!(
            "[[selections]]\nregistration = \"{}\"\nprofile = \"{}\"\n",
            selection.0, selection.1
        );
        let config = config_selecting(name, &registrations("valid"), &selections);
        let (output, report) = check_registrations(&config);
        assert!(!output.status.success(), "{selection:?}");
        // The report still lists the eligible deployments to choose from.
        assert_eq!(rows(&report, "registration").len(), 2, "{report}");
        let err = stderr(&output);
        let id = format!("{}/{}", selection.0, selection.1);
        assert!(
            err.contains(&format!("registration {id} is unavailable")),
            "{err}"
        );
        assert!(
            err.contains("eligible: strike_staking/preprod, transfer/preprod"),
            "{err}"
        );
    }
}

#[test]
fn registrations_check_prints_rejections_and_fails() {
    let dir = registrations("invalid");
    let (output, report) =
        check_registrations(&config_selecting("registrations-invalid", &dir, ""));
    assert!(!output.status.success());
    assert!(!report.contains_key("registration"), "{report}");
    assert!(
        stderr(&output).contains("4 of 4 registration bundles rejected"),
        "{}",
        stderr(&output)
    );

    let expected = [
        "deployment_table",
        "malformed_tii",
        "old_frontmatter",
        "unknown_dependency",
    ];
    let printed = rows(&report, "rejected");
    assert_eq!(printed.len(), expected.len(), "{report}");
    for (row, name) in printed.into_iter().zip(expected) {
        let bundle = dir.join(name).display().to_string();
        assert_eq!(row["bundle"].as_str(), Some(bundle.as_str()));
        assert_eq!(
            row["code"].as_str(),
            Some("registration_unavailable"),
            "{row}"
        );
        assert!(row["message"].as_str().unwrap().contains(&bundle), "{row}");
    }
}

#[test]
fn registrations_check_reports_an_unreadable_directory() {
    let dir = registrations("does-not-exist");
    let config = config_for("registrations-missing", &dir);
    let output = fluent(
        &[
            "registrations",
            "check",
            "--config",
            config.to_str().unwrap(),
        ],
        &[],
    );
    assert!(!output.status.success());
    assert!(stdout(&output).is_empty(), "{}", stdout(&output));
    let err = stderr(&output);
    assert!(err.contains(&dir.display().to_string()), "{err}");
    assert!(
        err.contains("cannot read the registrations directory"),
        "{err}"
    );
}

#[test]
fn registrations_check_prints_registry_provenance() {
    // A registry bundle whose artifact is already in a verified cache, so the
    // check makes no request; nothing listens on the registry URL.
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("registrations-registry");
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    let transfer = registrations("valid/transfer");
    let tii = std::fs::read(transfer.join("protocol.tii")).unwrap();
    let skill = std::fs::read(transfer.join("SKILL.md")).unwrap();
    let source = b"tx transfer() {}\n";
    let layer = |media_type: &str, bytes: &[u8]| {
        serde_json::json!({
            "mediaType": media_type,
            "digest": sha256_digest(bytes),
            "size": bytes.len(),
        })
    };
    let manifest = serde_json::to_vec(&serde_json::json!({
        "schemaVersion": 2,
        "mediaType": "application/vnd.oci.image.manifest.v1+json",
        "config": {
            "mediaType": "application/vnd.oci.image.config.v1+json",
            "digest": sha256_digest(b"{}"),
            "size": 2,
        },
        "layers": [
            layer("application/tx3", source),
            layer("application/tii+json", &tii),
            layer("application/tx3-skill+markdown", &skill),
        ],
        "annotations": { "org.opencontainers.image.revision": "6bcfa90f" },
    }))
    .unwrap();
    let digest = sha256_digest(&manifest);
    let cache = dir.join(".cache");
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::write(cache.join(format!("{digest}.manifest.json")), &manifest).unwrap();
    std::fs::write(cache.join(format!("{digest}.tii")), &tii).unwrap();
    std::fs::write(cache.join(format!("{digest}.skill.md")), &skill).unwrap();

    let bundle = dir.join("transfer");
    std::fs::create_dir_all(&bundle).unwrap();
    let text = std::fs::read_to_string(transfer.join("registration.toml")).unwrap();
    let text = text.replacen("[skill]\npath = \"SKILL.md\"\n", "", 1);
    let text = text.replacen(
        "source = \"local\"",
        &format!(
            "source = \"registry\"\n\n[protocol.registry]\nurl = \"http://127.0.0.1:9\"\n\
             ref = \"unknown/unknown:0.0.1\"\nmanifest_digest = \"{digest}\""
        ),
        1,
    );
    std::fs::write(bundle.join("registration.toml"), text).unwrap();

    let (output, report) = check_registrations(&config_for("registrations-registry", &dir));
    assert!(output.status.success(), "{}", stderr(&output));
    let printed = rows(&report, "registration");
    assert_eq!(printed.len(), 1, "{report}");
    let deployment = rows(printed[0], "deployment");
    assert_eq!(deployment[0]["revision"].as_str(), Some("0032cd059bfb"));
    let provenance = printed[0]["provenance"]
        .as_table()
        .expect("a provenance table");
    let expected = [
        ("registry_url", "http://127.0.0.1:9".to_string()),
        ("ref", "unknown/unknown:0.0.1".to_string()),
        ("manifest_digest", digest),
        ("skill_digest", sha256_digest(&skill)),
        ("source_digest", sha256_digest(source)),
        ("source_revision", "6bcfa90f".to_string()),
    ];
    assert_eq!(provenance.len(), expected.len(), "{provenance}");
    for (key, value) in expected {
        assert_eq!(provenance[key].as_str(), Some(value.as_str()), "{key}");
    }
}

const SENDER: &str = "addr_test1qrxchm0g4la6hqfd9wq6vuuldx7l20az52t7lvgpgujr8pvwmpzru5kuf4mpmvtaf0hlsjtz7t4r2h7tj9v3c02dhljq0wqkef";
const RECEIVER: &str = "addr_test1qpwms9gqr76nar77cja9yq6dl44zdn3wflmd96h4wp3ae9yzg29hdhjxjuf3jpgqq2df60v0aq63dn96ey9mh6njcatsdynmak";

fn transfer_args() -> serde_json::Value {
    serde_json::json!({
        "quantity": 3_000_000,
        "sender": SENDER,
        "receiver": RECEIVER,
        "middleman": SENDER
    })
}

/// Runs `fluent prepare` for transaction `transfer` of deployment
/// `registration`/`profile` with the given arguments text.
fn prepare(
    config: &Path,
    (registration, profile): (&str, &str),
    args: &str,
) -> (Output, serde_json::Value) {
    let output = fluent(
        &[
            "prepare",
            "--config",
            config.to_str().expect("a UTF-8 path"),
            "--registration",
            registration,
            "--profile",
            profile,
            "--tx",
            "transfer",
            "--args",
            args,
        ],
        &[],
    );
    let printed = serde_json::from_str(&stdout(&output))
        .unwrap_or_else(|err| panic!("{err}: {}{}", stdout(&output), stderr(&output)));
    (output, printed)
}

#[tokio::test(flavor = "multi_thread")]
async fn prepare_prints_the_envelope() {
    use wiremock::matchers::method;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let tx_hex = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../fluent-core/tests/fixtures/tx/transfer-preprod.hex"),
    )
    .unwrap();
    let hash = "b2698db18245555a24e2e38a1a1c1a9623465aacf28b19ac93f9287093e58f73";
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "jsonrpc": "2.0",
            "id": "1",
            "result": { "hash": hash, "tx": tx_hex.trim() }
        })))
        .mount(&server)
        .await;

    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("prepare-envelope.toml");
    let text = format!(
        "[registrations]\ndir = {}\n\n[networks.preprod]\ntrp_url = \"{}\"\n\n\
         [auth]\nmode = \"none\"\n\n\
         [[selections]]\nregistration = \"strike_staking\"\nprofile = \"preprod\"\n",
        toml::Value::String(registrations("valid").display().to_string()),
        server.uri()
    );
    std::fs::write(&path, text).unwrap();

    let args = transfer_args().to_string();
    let (output, envelope) =
        // `[[selections]]` names another deployment: prepare ignores it.
        tokio::task::spawn_blocking(move || prepare(&path, ("transfer", "preprod"), &args))
            .await
            .unwrap();
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(envelope["status"], "prepared_unsigned");
    assert_eq!(envelope["signed"], false);
    assert_eq!(envelope["submitted"], false);
    assert_eq!(envelope["tx_hash"], hash);
    assert_eq!(envelope["protocol"]["registration_slug"], "transfer");
    assert_eq!(envelope["protocol"]["profile"], "preprod");
    assert_eq!(envelope["summary"]["outputs"][0]["address"], RECEIVER);
    assert_eq!(envelope["summary"]["outputs"][0]["lovelace"], 3_000_000);
}

#[test]
fn prepare_prints_errors_as_json_and_fails() {
    // The resolver is never contacted: every request fails before it.
    let config = config_for("prepare-errors", &registrations("valid"));

    let mut args = transfer_args();
    args["tax"] = serde_json::json!(1);
    let (output, printed) = prepare(&config, ("transfer", "preprod"), &args.to_string());
    assert!(!output.status.success());
    assert_eq!(printed["error"]["code"], "invalid_arguments");
    assert_eq!(
        printed["error"]["message"],
        "invalid arguments: deployment-bound value cannot be overridden"
    );
    assert_eq!(
        printed["error"]["details"]["violations"],
        serde_json::json!([{ "path": "/tax", "message": "deployment-bound value cannot be overridden" }])
    );

    for deployment in [
        ("nothing_here", "preprod"),
        ("transfer", "local"),
        ("strike_staking", "mainnet"),
    ] {
        let (output, printed) = prepare(&config, deployment, &transfer_args().to_string());
        assert!(!output.status.success());
        assert_eq!(printed["error"]["code"], "unknown_protocol");
        assert_eq!(
            printed["error"]["details"]["protocol"],
            format!("{}/{}", deployment.0, deployment.1)
        );
    }

    let (output, printed) = prepare(&config, ("transfer", "preprod"), "{\"quantity\": 12345");
    assert!(!output.status.success());
    assert_eq!(printed["error"]["code"], "invalid_arguments");
    let message = printed["error"]["message"].as_str().unwrap();
    assert!(
        message.starts_with("invalid arguments: --args is not valid JSON"),
        "{message}"
    );
    assert!(!message.contains("12345"), "{message}");
}

#[test]
fn prepare_loads_without_selections() {
    // The request reaches argument validation, past loading the configuration.
    let config = config_selecting("prepare-unselected", &registrations("valid"), "");
    let mut args = transfer_args();
    args["tax"] = serde_json::json!(1);
    let (output, printed) = prepare(&config, ("transfer", "preprod"), &args.to_string());
    assert!(!output.status.success());
    assert_eq!(printed["error"]["code"], "invalid_arguments", "{printed}");
}

/// A configuration serving the valid fixture bundles on `listen`, with
/// `auth` as the `[auth]` table body.
fn http_config(name: &str, listen: &str, auth: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.toml"));
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../fluent-core/tests/fixtures/registrations/valid");
    let text = format!(
        "[server]\nlisten = \"{listen}\"\n\n[registrations]\ndir = {}\n\n\
         [networks.preprod]\ntrp_url = \"http://127.0.0.1:9\"\n\n[auth]\n{auth}\n\n\
         {SELECT_TRANSFER}",
        toml::Value::String(dir.display().to_string())
    );
    std::fs::write(&path, text).expect("write configuration");
    path
}

#[test]
fn serve_requires_exactly_one_transport() {
    let config = http_config("serve-transport", "127.0.0.1:0", "mode = \"none\"");
    let config = config.to_str().expect("UTF-8 path");
    for args in [
        vec!["serve", "--config", config],
        vec!["serve", "--stdio", "--http", "--config", config],
    ] {
        let output = fluent(&args, &[]);
        assert!(!output.status.success(), "{args:?}");
        assert!(stderr(&output).contains("--stdio"), "{}", stderr(&output));
    }
}

#[test]
fn serve_refuses_a_selection_that_names_no_eligible_deployment() {
    let config = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("serve-ineligible.toml");
    let dir = registrations("valid");
    let text = format!(
        "[registrations]\ndir = {}\n\n[networks.preprod]\ntrp_url = \"http://127.0.0.1:9\"\n\n\
         [auth]\nmode = \"none\"\n\n\
         [[selections]]\nregistration = \"transfer\"\nprofile = \"mainnet\"\n",
        toml::Value::String(dir.display().to_string())
    );
    std::fs::write(&config, text).expect("write configuration");
    let output = fluent(
        &["serve", "--stdio", "--config", config.to_str().unwrap()],
        &[],
    );
    assert!(!output.status.success());
    let err = stderr(&output);
    assert!(
        err.contains("registration transfer/mainnet is unavailable"),
        "{err}"
    );
    assert!(
        err.contains("eligible: strike_staking/preprod, transfer/preprod"),
        "{err}"
    );
}

#[test]
fn serve_http_refuses_an_open_server_on_every_interface() {
    let config = http_config("serve-open", "0.0.0.0:0", "mode = \"none\"");
    let output = fluent(
        &[
            "serve",
            "--http",
            "--config",
            config.to_str().expect("UTF-8 path"),
        ],
        &[],
    );
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("refusing to serve 0.0.0.0:0"),
        "{}",
        stderr(&output)
    );
}

#[cfg(unix)]
#[test]
fn serve_http_stops_gracefully_on_sigterm() {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    let port = TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a free port")
        .port();
    let config = http_config(
        "serve-sigterm",
        &format!("127.0.0.1:{port}"),
        "mode = \"token\"\ntoken_env = \"FLUENT_API_TOKEN\"",
    );
    let mut child = Command::new(env!("CARGO_BIN_EXE_fluent"))
        .args(["serve", "--http", "--config"])
        .arg(&config)
        .env_clear()
        .env("FLUENT_API_TOKEN", "t")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn fluent serve --http");

    // Wait for `/healthz` to answer.
    let deadline = Instant::now() + Duration::from_secs(30);
    let health = loop {
        let answer = TcpStream::connect(("127.0.0.1", port)).and_then(|mut stream| {
            stream.write_all(
                b"GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
            )?;
            let mut answer = String::new();
            stream.read_to_string(&mut answer)?;
            Ok(answer)
        });
        match answer {
            Ok(answer) => break answer,
            Err(_) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            Err(err) => panic!("fluent never answered /healthz: {err}"),
        }
    };
    assert!(health.starts_with("HTTP/1.1 200"), "{health}");
    assert!(health.contains(env!("CARGO_PKG_VERSION")), "{health}");

    let killed = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .expect("run kill");
    assert!(killed.success());
    let deadline = Instant::now() + Duration::from_secs(30);
    let status = loop {
        if let Some(status) = child.try_wait().expect("wait for fluent") {
            break status;
        }
        assert!(Instant::now() < deadline, "fluent ignored SIGTERM");
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut logs = String::new();
    child
        .stderr
        .take()
        .expect("stderr")
        .read_to_string(&mut logs)
        .expect("read stderr");
    assert!(status.success(), "{status}: {logs}");
    assert!(logs.contains("SIGTERM received"), "{logs}");
    assert!(!logs.contains("\"t\""), "{logs}");
}

#[test]
fn admin_revokes_and_prints_a_user() {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = dir.path().join("fluent.sqlite");
    let config = admin_config(
        dir.path(),
        &format!("[store]\nsqlite_path = {}\n", toml_string(&store)),
    );
    let config = config.to_str().unwrap();

    let output = fluent(
        &["admin", "selections", "--config", config, "--sub", "alice"],
        &[],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let printed: serde_json::Value = serde_json::from_str(&stdout(&output)).expect("JSON");
    assert_eq!(printed, serde_json::json!({"user": null, "selections": []}));

    let output = fluent(
        &["admin", "revoke", "--config", config, "--sub", "alice"],
        &[],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let revoked: serde_json::Value = serde_json::from_str(&stdout(&output)).expect("JSON");
    assert_eq!(revoked["sub"], "alice");
    assert!(revoked["revoked_at"].is_i64(), "{revoked}");

    let output = fluent(
        &["admin", "selections", "--config", config, "--sub", "alice"],
        &[],
    );
    let printed: serde_json::Value = serde_json::from_str(&stdout(&output)).expect("JSON");
    assert_eq!(printed["user"]["revoked_at"], revoked["revoked_at"]);
}

#[test]
fn admin_requires_a_store() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config = admin_config(dir.path(), "");
    let output = fluent(
        &[
            "admin",
            "revoke",
            "--config",
            config.to_str().unwrap(),
            "--sub",
            "alice",
        ],
        &[],
    );
    assert!(!output.status.success());
    assert!(stderr(&output).contains("[store]"), "{}", stderr(&output));
}

/// A minimal configuration in `dir`, with `extra` appended.
fn admin_config(dir: &Path, extra: &str) -> PathBuf {
    let config = dir.join("fluent.toml");
    std::fs::write(
        &config,
        format!(
            "[registrations]\ndir = {}\n\n\
             [networks.preprod]\ntrp_url = \"http://127.0.0.1:9\"\n\n\
             [auth]\nmode = \"none\"\n\n{SELECT_TRANSFER}\n{extra}",
            toml_string(dir)
        ),
    )
    .expect("write config");
    config
}

fn toml_string(path: &Path) -> String {
    toml::Value::String(path.display().to_string()).to_string()
}
