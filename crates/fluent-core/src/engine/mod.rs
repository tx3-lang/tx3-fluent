//! The transaction preparation engine.
//!
//! [`Engine::prepare`] turns a [`PrepareRequest`] (a registration slug, a TII
//! profile, a transaction name and the caller's arguments) into a
//! [`PreparedTransaction`] or a classified [`FluentError`]:
//!
//! 1. find the eligible deployment of the registration on that profile
//!    (`unknown_protocol`, naming the deployment id), then the transaction
//!    (`unknown_transaction`);
//! 2. check the arguments against the transaction's tool input schema and the
//!    values the deployment profile binds ([`arguments`]);
//! 3. resolve through the Rust SDK against the network's TRP endpoint, within
//!    `limits.resolver_timeout_secs` (`resolver_timeout`); resolver errors
//!    are classified as [`resolver`] describes;
//! 4. decode the returned CBOR with [`summary::decode`], which reads the CBOR
//!    only, and check the resolver's transaction hash against the hash of the
//!    body bytes (`internal` when they differ).
//!
//! The SDK client of each deployment is built once, when the engine is,
//! against its network's endpoint, with the `dmtr-api-key` header when the
//! network's `trp_api_key_env` is set, and with the deployment profile
//! selected; so the SDK sends the profile's environment values as arguments.
//! A request clones that client and binds the caller's parties to it. Nothing
//! is signed or submitted.
//!
//! Nothing the engine logs contains an argument value or an API key.

pub mod arguments;
pub mod resolver;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tracing::{debug, warn};
use tx3_sdk::facade::{self, Party, ResolvedTx, Tx3Client};

use crate::config::{Config, NetworkConfig};
use crate::envelope::{PreparedTransaction, ProtocolRef};
use crate::error::FluentError;
use crate::registration::{Catalog, Deployment, deployment_id};
use crate::summary;

pub use arguments::{ArgumentRules, CheckedArguments};
use resolver::Resolution;

/// The header that carries a network's TRP API key.
pub const API_KEY_HEADER: &str = "dmtr-api-key";

/// A request to prepare one transaction.
#[derive(Debug, Clone, PartialEq)]
pub struct PrepareRequest {
    /// The registration slug.
    pub registration: String,
    /// The TII profile of the deployment.
    pub profile: String,
    /// The transaction name, as the TII spells it.
    pub tx: String,
    /// The caller's arguments: a JSON object keyed as the tool's input
    /// schema.
    pub args: Value,
}

/// Prepares unsigned transactions for the catalog's eligible deployments.
///
/// Built once at startup from the configuration's networks and limits and
/// the loaded [`Catalog`]; immutable afterwards.
pub struct Engine {
    /// Deployments by id.
    deployments: BTreeMap<String, Slot>,
    resolver_timeout: Duration,
}

/// What the engine holds for one deployment.
enum Slot {
    Ready(Box<Target>),
    /// Its SDK client or an input schema could not be built.
    Broken(String),
}

/// A deployment the engine can prepare transactions for.
struct Target {
    deployment: Deployment,
    client: Tx3Client,
    transactions: BTreeMap<String, ArgumentRules>,
}

impl Engine {
    /// Builds the engine: one SDK client per eligible deployment, against the
    /// resolver `config` defines for its network, and the argument rules of
    /// each of its transactions. A deployment on a network `config` has no
    /// resolver for is not eligible, and is left out.
    ///
    /// A deployment whose client or argument rules cannot be built is kept
    /// and reported by [`Engine::prepare`] as `registration_unavailable`; the
    /// others are unaffected.
    pub fn new(config: &Config, catalog: &Catalog) -> Engine {
        let deployments = catalog
            .deployments()
            .filter_map(|deployment| {
                let id = deployment.id();
                let resolver = config.networks.get(deployment.network().as_str())?;
                let slot = match Target::new(deployment.clone(), resolver) {
                    Ok(target) => Slot::Ready(Box::new(target)),
                    Err(reason) => {
                        warn!(deployment = %id, %reason, "deployment unavailable");
                        Slot::Broken(reason)
                    }
                };
                Some((id, slot))
            })
            .collect();

        Engine {
            deployments,
            resolver_timeout: Duration::from_secs(config.limits.resolver_timeout_secs),
        }
    }

    /// Prepares the transaction `request` names; see the [module
    /// documentation](self) for the steps and their errors.
    pub async fn prepare(
        &self,
        request: PrepareRequest,
    ) -> Result<PreparedTransaction, FluentError> {
        let PrepareRequest {
            registration: slug,
            profile,
            tx,
            args,
        } = request;
        let id = deployment_id(&slug, &profile);
        let target = match self.deployments.get(&id) {
            None => return Err(FluentError::UnknownProtocol { protocol: id }),
            Some(Slot::Broken(reason)) => {
                return Err(FluentError::RegistrationUnavailable {
                    registration: id,
                    reason: reason.clone(),
                });
            }
            Some(Slot::Ready(target)) => target,
        };
        let Some(rules) = target.transactions.get(&tx) else {
            return Err(FluentError::UnknownTransaction {
                protocol: id,
                transaction: tx,
            });
        };
        let checked = rules.check(&args)?;

        let network = target.deployment.network().as_str();
        let resolution = Resolution {
            registration: &id,
            network,
        };
        debug!(deployment = %id, %tx, %network, "resolving transaction");
        let resolved = tokio::time::timeout(self.resolver_timeout, target.resolve(&tx, checked))
            .await
            .map_err(|_| {
                warn!(deployment = %id, %network, "resolver timed out");
                FluentError::ResolverTimeout {
                    timeout_secs: self.resolver_timeout.as_secs(),
                }
            })?
            .map_err(|error| resolver::classify(error, resolution))?;

        let decoded = summary::decode(&resolved.tx_hex)?;
        if !decoded.tx_hash.eq_ignore_ascii_case(&resolved.hash) {
            warn!(
                deployment = %id,
                resolver_tx_hash = %resolved.hash,
                computed_tx_hash = %decoded.tx_hash,
                "resolver transaction hash differs from the body hash"
            );
            return Err(FluentError::internal_with_details(
                "the resolver's transaction hash differs from the hash of the body it returned",
                json!({
                    "resolver_tx_hash": resolved.hash,
                    "computed_tx_hash": decoded.tx_hash,
                }),
            ));
        }
        debug!(deployment = %id, %tx, tx_hash = %decoded.tx_hash, "prepared transaction");

        let deployment = &target.deployment;
        let registration = deployment.registration();
        let protocol = &registration.manifest().protocol;
        Ok(PreparedTransaction::new(
            ProtocolRef {
                scope: protocol.scope.clone(),
                name: protocol.name.clone(),
                version: protocol.version.clone(),
                registration_slug: slug,
                profile,
                registration_revision: deployment.revision().to_string(),
                tii_digest: registration.tii_digest().to_string(),
            },
            tx,
            network,
            decoded.tx_hash,
            resolved.tx_hex,
            decoded.transaction,
        ))
    }
}

impl Target {
    /// Builds the SDK client and every transaction's argument rules, or says
    /// why they cannot be built.
    fn new(deployment: Deployment, resolver: &NetworkConfig) -> Result<Target, String> {
        let registration = Arc::clone(deployment.registration());
        let mut builder = registration
            .protocol()
            .clone()
            .client()
            .trp_endpoint(&resolver.trp_url);
        if let Some(key) = resolver
            .trp_api_key_env
            .as_ref()
            .and_then(|env| env.value())
        {
            builder = builder.with_header(API_KEY_HEADER, key);
        }
        let client = builder
            .with_profile(deployment.profile())
            .build()
            .map_err(|err| format!("cannot build the SDK client: {err}"))?;

        let transactions = registration
            .tii()
            .transactions
            .keys()
            .map(|tx| {
                ArgumentRules::new(registration.tii(), tx, deployment.profile())
                    .map(|rules| (tx.clone(), rules))
            })
            .collect::<Result<_, _>>()?;

        Ok(Target {
            deployment,
            client,
            transactions,
        })
    }

    /// Resolves `tx` with the caller's parties bound and `checked.args` as
    /// arguments.
    async fn resolve(
        &self,
        tx: &str,
        checked: CheckedArguments,
    ) -> Result<ResolvedTx, facade::Error> {
        let mut client = self.client.clone();
        for (name, address) in checked.parties {
            client = client.with_party(name, Party::address(address))?;
        }
        client.tx(tx)?.args(checked.args).resolve().await
    }
}
