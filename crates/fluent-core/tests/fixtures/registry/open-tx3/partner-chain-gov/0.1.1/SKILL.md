---
name: partner-chain-gov
description: Prepares unsigned Cardano transactions for the layer-1 side of a Cardano partner chain (bootstrapping and rotating its governance, editing its governed map, D-parameter and permissioned candidates, registering or withdrawing a stake pool as a validator candidate, and operating its token reserve); use when a stake pool operator asks to register or deregister as a partner chain candidate, or a partner chain's governance asks to prepare one of these steps.
license: Apache-2.0
revision: 1
dependencies:
  - id: wallet-address
    description: The user's own address on the deployment's network, copied from their wallet. It becomes payment_address in governance steps and candidate_address in the two candidate steps, provides the funds and collateral, and receives the change.
    required_for: [init_governance, insert_key_value, update_key_value, remove_key_value, insert_d_parameter, update_d_parameter, update_governance, register_candidate, deregister_candidate, insert_permissioned_candidates, update_permissioned_candidates, create_reserve, deposit_to_reserve, release_from_reserve, update_reserve_settings, handover_reserve]
  - id: payment-key-hash
    description: The payment key hash of the user's address, 28 bytes in hex, from their wallet or an address inspector. It is the transaction's required signer (payment_key or candidate_key) and, in register_candidate, the registrant's own_pkh.
    required_for: [init_governance, insert_key_value, update_key_value, remove_key_value, insert_d_parameter, update_d_parameter, update_governance, register_candidate, deregister_candidate, insert_permissioned_candidates, update_permissioned_candidates, create_reserve, deposit_to_reserve, release_from_reserve, update_reserve_settings, handover_reserve]
  - id: chain-config
    description: The partner chain's layer-1 configuration on the deployment's network, from its operators or its published chain configuration, namely its validator addresses, script hashes and policy ids, compiled scripts, reference-script UTxOs, asset names, script ids, reward token and current governance UTxO.
    required_for: [init_governance, insert_key_value, update_key_value, remove_key_value, insert_d_parameter, update_d_parameter, update_governance, register_candidate, deregister_candidate, insert_permissioned_candidates, update_permissioned_candidates, create_reserve, deposit_to_reserve, release_from_reserve, update_reserve_settings, handover_reserve]
  - id: chain-state
    description: The partner chain's live UTxOs on layer 1 and their decoded datums, read from a chain explorer, namely its governance UTxO, governed map entries, D-parameter, permissioned candidates list, candidate registrations, reserve and illiquid circulation supply UTxOs, and the current slot.
    required_for: [insert_key_value, update_key_value, remove_key_value, insert_d_parameter, update_d_parameter, update_governance, register_candidate, deregister_candidate, insert_permissioned_candidates, update_permissioned_candidates, create_reserve, deposit_to_reserve, release_from_reserve, update_reserve_settings, handover_reserve]
  - id: registration-keys
    description: The stake pool operator's registration material for this partner chain, produced by the chain's key and signature tooling for the chosen registration UTxO, namely the stake pool's public key and signature, the partner chain public key and signature, and the Aura and Grandpa keys.
    required_for: [register_candidate]
  - id: permissioned-candidates
    description: The list of permissioned candidates the chain's governance approved, each with its sidechain, Aura and Grandpa public keys in hex.
    required_for: [insert_permissioned_candidates, update_permissioned_candidates]
  - id: vesting-function
    description: The reserve's vesting function as the chain's governance set it, namely the script hash of its total-accrued (V) function and, for a release, the reference UTxO and policy of that function and the cumulative amount it allows to date.
    required_for: [create_reserve, release_from_reserve, update_reserve_settings]
---
# Partner Chain Governance

## Purpose

A Cardano partner chain is a sidechain that keeps its governance and its
validator candidates on Cardano layer 1. Its state lives in UTxOs at a
family of validators, each marked by a token of its own minting policy: the
governance (version oracle) UTxO, the governed map entries, the D-parameter,
the permissioned candidates list, the candidate registrations, the reserve
and the illiquid circulation supply (ICS). A governance policy authorizes
every privileged step. Block production and consensus happen on the partner
chain itself, never in this protocol.

Every partner chain has its own scripts, addresses and asset names. The
protocol is the same for all of them; the values come from the chain's
configuration.

- `init_governance`: bootstrap the governance UTxO by minting the first version oracle token.
- `update_governance`: rotate the governance authority by spending the governance UTxO and minting a new version oracle token.
- `insert_key_value`: add an entry to the governed map.
- `update_key_value`: change the value of a governed map entry.
- `remove_key_value`: retire a governed map entry.
- `insert_d_parameter`: create the D-parameter, the number of permissioned and registered candidates per committee.
- `update_d_parameter`: change the D-parameter.
- `register_candidate`: register a stake pool as a validator candidate of the partner chain.
- `deregister_candidate`: withdraw a stake pool's candidate registrations.
- `insert_permissioned_candidates`: publish the governance-approved candidates list.
- `update_permissioned_candidates`: replace the permissioned candidates list.
- `create_reserve`: create the token reserve with its settings and first deposit.
- `deposit_to_reserve`: add reward tokens to the reserve.
- `release_from_reserve`: move reward tokens from the reserve to the ICS.
- `update_reserve_settings`: change the reserve's vesting function.
- `handover_reserve`: close the reserve and hand all its tokens to the ICS.

## Before you start

1. Pick the transaction from what the user asks:
   - "register", "become a candidate", "sign up my pool" →
     `register_candidate`; "deregister", "withdraw my candidacy" →
     `deregister_candidate`.
   - "set up", "bootstrap" governance → `init_governance`; "rotate",
     "hand over" governance → `update_governance`.
   - "add", "change", "remove" a governed map entry → `insert_key_value`,
     `update_key_value`, `remove_key_value`.
   - "set", "change" the D-parameter or candidate counts →
     `insert_d_parameter` if the chain has none yet, otherwise
     `update_d_parameter`.
   - "publish", "change" the permissioned candidates →
     `insert_permissioned_candidates` if the chain has no list yet,
     otherwise `update_permissioned_candidates`.
   - "create", "fund", "release from", "reconfigure", "hand over" the
     reserve → `create_reserve`, `deposit_to_reserve`,
     `release_from_reserve`, `update_reserve_settings`,
     `handover_reserve`.
   If the request does not name a step, ask which one; never pick one for
   the user.
2. Identify the partner chain. The user names it, by name or by the genesis
   UTxO its operators publish. Obtain its configuration (dependency
   `chain-config`) and take every value from that one chain; never mix the
   values of two chains.
3. Tell the user, before you prepare anything, that this protocol is a
   simplified model of the partner chain toolkit's layer-1 transactions.
   Its datums and redeemers have not been checked against the scripts a
   given chain runs, so a step that runs one of the chain's scripts may be
   rejected when it is prepared or submitted. Some steps have known defects
   that their subsections below state; repeat those before preparing them.
   For real governance actions, point the user to their chain's own
   tooling, which builds these steps itself.
4. Check every address the user gives against the deployment's network,
   which the consumer states. If an address belongs to another network, say
   so and stop; never switch networks to fit the address. The user's
   address must have a payment key, since it signs; a script address or a
   stake address cannot be used.
5. Check the user's role:
   - `register_candidate` and `deregister_candidate` are the stake pool
     operator's own steps. The user must operate the pool whose keys signed
     the registration.
   - Every other step is a governance step. The transaction carries one
     required signer, the user's key. Tell the user that it is accepted
     only if the chain's governance policy accepts that one key; a policy
     that needs several signatures rejects it.
6. Governance steps that spend a governance or state UTxO conflict with any
   other step spending it at the same time. Prepare them one after the
   other, and read the current UTxO again before each.

## Units

- **Lovelace.** Every ADA amount is in lovelace, a whole number:
  1 ADA = 1,000,000 lovelace. No parameter of this protocol is an ADA
  amount: the resolver computes the minimum-UTxO lovelace of each output
  and the network fee, and the summary shows both, except where a step's
  subsection says the model adds none.
- **Reward token base units.** `reward_tokens_amount`, `deposit_amount`,
  `release_amount` and `cumulative_total_transfer` count the chain's reward
  token (environment values `reward_token_policy_id` and
  `reward_token_asset_name`) in its smallest unit, a whole number. Convert
  what the user says with the token's number of decimals, from its
  registered metadata; if you cannot find it, ask the user. Never assume a
  number of decimals. Repeat the amount back in both units.
- **Counts.** `num_permissioned_candidates`, `num_registered_candidates`
  and `ics_initial_utxos_amount` are whole numbers of candidates or UTxOs.
- **Script ids.** `governed_map_script_id` and `d_parameter_script_id` are
  the integers the chain's configuration assigns to those scripts.
- **Slots.** `latest_slot` is a slot number of the deployment's network,
  read from the current chain tip.
- **Bytes.** Every `Bytes` value is hex. Key hashes, policy ids and script
  hashes are 28 bytes; transaction hashes are 32 bytes. Keys and
  signatures are passed exactly as the chain's tooling outputs them. A
  governed map `key` or `value` the user gives as text is its UTF-8 bytes
  in hex; show both forms.
- **UTxO references.** A `UtxoRef` is `<tx hash>#<index>`.
- The network fee is in lovelace, chosen by the resolver, and appears in the
  summary.

## Argument preparation

Common to every transaction:

- `payment_address` (party, governance steps): the user's own address
  (dependency `wallet-address`). It funds the transaction, provides
  collateral and receives the change.
- `candidate_address` (party, `register_candidate` and
  `deregister_candidate`): the stake pool operator's own address
  (dependency `wallet-address`), in the same three roles.
- `payment_key` and `candidate_key` (environment): the transaction's
  required signer, the payment key hash of that address (dependency
  `payment-key-hash`). The interface describes them as private keys, but
  the transaction only lists them as required signers: pass the 28-byte key
  hash. Never ask for a private key.
- Script addresses (parties): `version_oracle_validator_address`,
  `governed_map_validator_address`, `d_parameter_validator_address`,
  `committee_candidate_validator_address`,
  `permissioned_candidates_validator_address`, `reserve_validator_address`
  and `illiquid_circulation_supply_validator_address` are the chain's
  validator addresses on the deployment's network (dependency
  `chain-config`). Check each is a script address.
- Other environment values: the hashes, policy ids, scripts, asset names,
  script ids and reference UTxOs come from the chain's configuration
  (dependency `chain-config`). `governance_utxoref` is the chain's current
  governance UTxO; it changes after every `update_governance`, so read it
  from the chain (dependency `chain-state`) when in doubt.

This protocol version's profiles bind no value, so the deployment supplies
none of the parties or environment values: each comes from the user or the
chain's configuration. If the consumer already fills one, do not ask for it.
A consumer may ask for every environment value even where the transaction
does not read it; take each from the same chain configuration and never
fill one with a placeholder. Each subsection names the values the
transaction reads. The resolver selects the user's UTxOs and collateral and
computes the fee and the minimum-UTxO lovelace, except where a subsection
says the model adds none.

### `init_governance`

Parties: `payment_address`, `version_oracle_validator_address`.
Environment: `payment_key`, `multi_sig_policy_hash`,
`version_oracle_policy_hash`, `version_oracle_policy_script`,
`version_oracle_asset_name`.

It takes no parameters. The resolver picks the UTxO it spends from the
user's address; the user cannot choose it. A chain's version oracle policy
accepts only the transaction that spends the chain's genesis UTxO, so tell
the user it is accepted only if that UTxO is the one the resolver picks,
which is certain only when it is the only UTxO at their address that can
pay the output and the fee. The output carries the new version oracle
token and the datum `[32, version_oracle_policy_hash]`.

### `insert_key_value`

Parties: `payment_address`, `governed_map_validator_address`.
Environment: `payment_key`, `governance_utxoref`,
`governed_map_policy_hash`, `governed_map_policy_script`,
`governed_map_asset_name`.

- `key`: the entry's key, hex. Ask the user; check the map holds no entry
  with this key (dependency `chain-state`), since the transaction does not.
- `value`: the entry's value, hex. Ask the user.

### `update_key_value`

Parties: `payment_address`, `governed_map_validator_address`.
Environment: `payment_key`, `governance_utxoref`,
`governed_map_policy_hash`, `governed_map_validator_script`,
`governed_map_asset_name`.

- `existing_utxo`: the governed map UTxO holding the entry (dependency
  `chain-state`).
- `key`: that entry's key, exactly as its datum holds it.
- `new_value`: the new value, hex. Ask the user.

Every update adds one more output's minimum-UTxO lovelace from the user's
address to the entry, since this model returns the entry's whole value
plus that amount and never pays the old lovelace back. After several
updates the entry holds that much lovelace again for each one, and only
governance can spend it. Tell the user this before preparing.

### `remove_key_value`

Parties: `payment_address`, `governed_map_validator_address`.
Environment: `payment_key`, `governance_utxoref`,
`governed_map_policy_hash`, `governed_map_validator_script`,
`governed_map_asset_name`.

This model does not burn the entry's token. It spends the entry and pays
its whole value, token included, back to the governed map validator with no
datum, and the user adds that output's minimum-UTxO lovelace. A script UTxO
without a datum can never be spent again, so the token and the lovelace
stay locked for good. Tell the user this and stop; prepare it only if they
still ask.

- `existing_utxo`: the governed map UTxO holding the entry (dependency
  `chain-state`).

### `insert_d_parameter`

Parties: `payment_address`, `d_parameter_validator_address`.
Environment: `payment_key`, `governance_utxoref`,
`d_parameter_policy_hash`, `d_parameter_policy_script`,
`d_parameter_asset_name`, `multi_sig_policy_hash`.

- `num_permissioned_candidates` and `num_registered_candidates`: the
  committee seats for permissioned and for registered candidates. Ask the
  user.

The transaction also mints one governance token (policy
`multi_sig_policy_hash`, empty name) into the user's change;
`update_d_parameter` needs it later.

### `update_d_parameter`

Parties: `payment_address`, `d_parameter_validator_address`.
Environment: `payment_key`, `governance_utxoref`,
`d_parameter_policy_hash`, `d_parameter_validator_script`,
`d_parameter_asset_name`, `multi_sig_policy_hash`.

- `existing_utxo`: the D-parameter UTxO (dependency `chain-state`).
- `num_permissioned_candidates` and `num_registered_candidates`: the new
  seat counts. Ask the user and show the current ones from the datum.

The user's address must hold one governance token of policy
`multi_sig_policy_hash`; the transaction spends it and returns it as change.

This model keeps the old UTxO's value in the new output and adds no
lovelace, while `insert_d_parameter` funded it with only the minimum UTxO
for its first datum. Each count takes one byte in the datum up to 23, two
up to 255 and three up to 65,535. Compare each new count with the current
one in the datum (dependency `chain-state`). If a new count takes more
bytes than the current one, the larger datum needs more lovelace than the
output carries, and the transaction is rejected at submission. Tell the
user this and stop; prepare it only if they still ask.

### `update_governance`

Parties: `payment_address`, `version_oracle_validator_address`.
Environment: `payment_key`, `governance_utxoref`, `multi_sig_policy_hash`,
`version_oracle_policy_hash`, `version_oracle_policy_script`,
`version_oracle_asset_name`.

This model does not burn the old version oracle token: the new governance
UTxO carries the old UTxO's whole value, old token included, plus the newly
minted one. It adds no lovelace, while a second token needs a larger
minimum UTxO, so the new output may fall below it and be rejected at
submission. Tell the user this, and that whoever controls the new
governance policy controls the whole chain from then on; prepare it only if
they still ask.

- `old_version_oracle_policy_hash`: the policy id of the token on the
  current governance UTxO (dependency `chain-state`).
- The new authority is the environment's `version_oracle_policy_hash` and
  `multi_sig_policy_hash`. Confirm with the user that they name the new
  governance policy, not the current one.

### `register_candidate`

Parties: `candidate_address`, `committee_candidate_validator_address`.
Environment: `candidate_key`.

- `registration_utxo`: a UTxO at the user's address that the transaction
  spends. It alone pays the fee and the registration output's minimum-UTxO
  lovelace, so it must hold a few ADA more than that. Ask the user to
  choose it before producing the signatures, since they sign over it.
- `reg_hash` and `reg_index`: the transaction hash and output index of that
  same UTxO.
- `stake_ownership_pub_key` and `stake_ownership_signature`: the stake
  pool's public key and its signature over the registration message
  (dependency `registration-keys`).
- `partner_chain_pub_key` and `partner_chain_signature`: the candidate's
  partner chain public key and its signature over the same message
  (dependency `registration-keys`).
- `aura_key` and `grandpa_key`: the candidate's Aura and Grandpa public
  keys (dependency `registration-keys`).
- `own_pkh`: the user's payment key hash (dependency `payment-key-hash`).
  It must equal `candidate_key`: the validator lets only the holder of
  `own_pkh` spend the registration, so with a different value the user
  cannot deregister it.
- `candidate_keys`: this model does not write it into the transaction.
  Pass the Aura and Grandpa keys, in that order.
- `existing_registration_utxos`: this model neither spends nor reads them.
  Pass the user's current registrations (dependency `chain-state`) as far
  as they can be found, or an empty list. Tell the user that earlier
  registrations stay in place and that `deregister_candidate` withdraws
  them.

The output carries the registration datum: `own_pkh`, the keys and
signatures, the registration UTxO and version `0`.

### `deregister_candidate`

Parties: `candidate_address`, `committee_candidate_validator_address`.
Environment: `candidate_key`, `committee_candidate_validator_script`.

- `existing_registration_utxos`: the registration UTxOs to withdraw
  (dependency `chain-state`). Include only those whose datum's first field
  is the user's payment key hash; the validator rejects any other.
- `stake_ownership_pub_key`: the stake pool's public key, as the
  registrations carry it. This model does not write it into the
  transaction; use it to find the registrations.

Each registration's lovelace returns to the user, less the fee.

### `insert_permissioned_candidates`

Parties: `payment_address`, `permissioned_candidates_validator_address`.
Environment: `payment_key`, `governance_utxoref`,
`permissioned_candidates_policy_hash`,
`permissioned_candidates_policy_script`,
`permissioned_candidates_asset_name`.

- `candidates`: the approved list (dependency `permissioned-candidates`),
  each a record of `sidechain_public_key`, `aura_public_key` and
  `grandpa_public_key`, hex. Never add, drop or reorder a candidate.

### `update_permissioned_candidates`

Parties: `payment_address`, `permissioned_candidates_validator_address`.
Environment: `payment_key`, `governance_utxoref`,
`permissioned_candidates_policy_hash`,
`permissioned_candidates_validator_script`,
`permissioned_candidates_asset_name`.

- `existing_utxo`: the permissioned candidates UTxO (dependency
  `chain-state`).
- `candidates`: the whole new list (dependency `permissioned-candidates`).
  It replaces the current one; show the user which candidates it adds and
  removes.

This model keeps the old UTxO's value in the new output and adds no
lovelace, while the old output held only the minimum UTxO for the old
list. Compare the new list's length with the current datum's (dependency
`chain-state`). If the new list is longer, its larger datum needs more
lovelace than the output carries, and the transaction is rejected at
submission. Tell the user this and stop; prepare it only if they still
ask.

### `create_reserve`

Parties: `payment_address`, `reserve_validator_address`,
`illiquid_circulation_supply_validator_address`.
Environment: `payment_key`, `governance_utxoref`,
`governance_policy_hash`, `governance_policy_script`,
`governance_asset_name`, `reserve_auth_policy_hash`,
`reserve_auth_policy_script`, `reserve_auth_asset_name`,
`reserve_auth_policy_version_utxo`, `reserve_validator_version_utxo`,
`illiquid_circulation_supply_authority_token_policy_hash`,
`illiquid_circulation_supply_authority_token_policy_script`,
`illiquid_circulation_supply_authority_token_asset_name`,
`illiquid_circulation_supply_authority_token_policy_version_utxo`,
`reward_token_policy_id`, `reward_token_asset_name`.

- `reward_tokens_amount`: the first deposit, in reward token base units.
  Ask the user; their address must hold it.
- `total_accrued_function_script_hash`: the vesting function's script hash
  (dependency `vesting-function`).
- `ics_initial_utxos_amount`: pass `1`. The transaction mints this many ICS
  authority tokens but creates one ICS output holding one, so any other
  number leaves minted tokens in no output.

The reserve output carries the reserve auth token and the deposit; one
governance token goes to the user's change. Check the chain holds no
reserve yet (dependency `chain-state`), since the transaction does not; if
it does, tell the user and stop.

This model cannot balance, even with `1`: the ICS output carries its own
minimum-UTxO lovelace, but the model never takes it from the user's
change. Preparation may still succeed, and the transaction is rejected at
submission. Tell the user this and stop; prepare it only if they still
ask, as an example that will not be accepted.

### `deposit_to_reserve`

Parties: `payment_address`, `reserve_validator_address`.
Environment: `payment_key`, `governance_utxoref`,
`governance_policy_hash`, `governance_policy_script`,
`governance_asset_name`, `reserve_auth_policy_hash`,
`reserve_auth_asset_name`, `reserve_auth_policy_version_utxo`,
`reserve_validator_script`, `reserve_validator_version_utxo`,
`illiquid_circulation_supply_validator_version_utxo`,
`reward_token_policy_id`, `reward_token_asset_name`.

This model writes the new reserve output with no datum. The reserve
validator should reject that; if it did not, the reserve and every token in
it would be locked for good. Tell the user this and stop; prepare it only
if they still ask.

- `existing_reserve_utxo`: the reserve UTxO (dependency `chain-state`).
- `deposit_amount`: the tokens to add, in reward token base units. Ask the
  user; their address must hold them.

### `release_from_reserve`

Parties: `payment_address`, `reserve_validator_address`,
`illiquid_circulation_supply_validator_address`.
Environment: `payment_key`, `reserve_auth_policy_hash`,
`reserve_auth_asset_name`, `reserve_auth_policy_version_utxo`,
`reserve_validator_script`, `reserve_validator_version_utxo`,
`illiquid_circulation_supply_validator_script`,
`illiquid_circulation_supply_validator_version_utxo`,
`illiquid_circulation_supply_authority_token_policy_hash`,
`illiquid_circulation_supply_authority_token_asset_name`,
`illiquid_circulation_supply_authority_token_policy_version_utxo`,
`reward_token_policy_id`, `reward_token_asset_name`.

This model cannot balance: it mints `cumulative_total_transfer` tokens of
the vesting function's policy and puts them in no output, and it writes the
new reserve output with no datum. Tell the user it will be rejected and
stop; prepare it only if they still ask, as an example that will not be
accepted.

- `existing_reserve_utxo` and `existing_ics_utxo`: the reserve UTxO and an
  ICS UTxO holding an ICS authority token (dependency `chain-state`).
- `release_amount`: the tokens to release, in reward token base units. Ask
  the user; the reserve must hold them.
- `v_function_reference_utxo` and `v_function_policy_hash`: the vesting
  function's reference UTxO and policy (dependency `vesting-function`).
- `cumulative_total_transfer`: the total released to date including this
  release, in reward token base units (dependency `vesting-function`).
- `latest_slot`: the current slot (dependency `chain-state`); the
  transaction is valid from that slot on.

### `update_reserve_settings`

Parties: `payment_address`, `reserve_validator_address`.
Environment: `payment_key`, `governance_utxoref`,
`governance_policy_hash`, `governance_policy_script`,
`governance_asset_name`, `reserve_auth_policy_hash`,
`reserve_auth_asset_name`, `reserve_auth_policy_version_utxo`,
`reserve_validator_script`, `reserve_validator_version_utxo`,
`illiquid_circulation_supply_validator_version_utxo`,
`reward_token_policy_id`, `reward_token_asset_name`.

This model rewrites the whole reserve datum: besides the new vesting
function it resets the incentive amount and the total released to date to
`0`. Read the current datum (dependency `chain-state`); if either is not
`0`, tell the user the update would erase it and stop; prepare it only if
they still ask.

- `existing_reserve_utxo`: the reserve UTxO (dependency `chain-state`).
- `new_total_accrued_function_script_hash`: the new vesting function's
  script hash (dependency `vesting-function`).

### `handover_reserve`

Parties: `payment_address`, `reserve_validator_address`,
`illiquid_circulation_supply_validator_address`.
Environment: `payment_key`, `governance_utxoref`,
`governance_policy_hash`, `governance_policy_script`,
`governance_asset_name`, `reserve_auth_policy_hash`,
`reserve_auth_policy_script`, `reserve_auth_asset_name`,
`reserve_auth_policy_version_utxo`, `reserve_validator_script`,
`reserve_validator_version_utxo`,
`illiquid_circulation_supply_validator_version_utxo`.

Tell the user this is final: it burns the reserve auth token and moves
everything the reserve holds to the ICS, so the reserve can take no more
deposits or releases.

- `existing_reserve_utxo`: the reserve UTxO (dependency `chain-state`).

## External dependencies

- `wallet-address`: the user's own address. You cannot see their wallet.
  When they cannot give it, say: "I can't see your wallet, so I need your
  address to prepare this. Copy it from your wallet's receive screen; it
  must be an address with a payment key on this network."
- `payment-key-hash`: the payment key hash of that address. When you
  cannot obtain it, say: "I need the payment key hash of your address, 28
  bytes in hex. Your wallet or an address inspector shows it; never send me
  a private key."
- `chain-config`: the partner chain's configuration. When you cannot obtain
  it, say: "Every partner chain has its own scripts and addresses, and I
  don't have this chain's. Please share its layer-1 configuration on this
  network from the chain's operators: validator addresses, script hashes,
  scripts, asset names and reference UTxOs."
- `chain-state`: the chain's live UTxOs. When you cannot read them for a
  step that spends a state UTxO, say: "I can't read this partner chain's
  current on-chain state. Please share each UTxO this step spends
  (transaction hash and index) with its value and datum, from a chain
  explorer or your chain's operators." For `release_from_reserve`, ask for
  the current slot as well.
  For `insert_key_value`, `insert_d_parameter`,
  `insert_permissioned_candidates` and `create_reserve`, say instead: "I
  can't read this partner chain's current on-chain state, so I can't check
  what it already holds. Does the chain already have <the entry with this
  key | a D-parameter | a permissioned candidates list | a reserve>?"
  Prepare the step only after the user confirms none exists; otherwise
  stop, and for the D-parameter or the list offer the update step. For
  `register_candidate`, the model does not use
  `existing_registration_utxos`: pass the references the user can give, or
  an empty list, and tell them this step does not replace an existing
  registration.
- `registration-keys`: the registration keys and signatures. When any is
  missing, say: "Registering needs your stake pool's public key and
  signature, your partner chain public key and signature, and your Aura and
  Grandpa keys, produced by the chain's tooling for the registration UTxO
  you chose. Please provide the missing values: <list>."
- `permissioned-candidates`: the approved list. When it is missing, say:
  "I need the exact list of permissioned candidates your governance
  approved, with each candidate's sidechain, Aura and Grandpa keys."
- `vesting-function`: the reserve's vesting function. When it is missing,
  say: "I need the vesting function your governance set for the reserve:
  its script hash, and for a release its reference UTxO, its policy and the
  total it allows to date."

If preparation fails because the user's inputs or collateral cannot be
found or are short, say: "Your address doesn't hold enough for this step
(the tokens it moves, the minimum ADA of its outputs and the network fee),
or its funds aren't visible to the resolver yet." For `register_candidate`,
say instead: "The registration UTxO you chose doesn't hold enough ADA for
the registration output and the network fee; choose a larger one and
produce the signatures again."

If preparation fails while evaluating one of the chain's scripts, or the
transaction is rejected at submission, say: "One of this partner chain's
scripts rejected the transaction. This protocol models the partner chain
toolkit's transactions in a simplified form that your chain's scripts may
not accept; your chain's own tooling can build this step instead."

If the transaction is rejected at submission because one of its inputs is
already spent or cannot be found, no script ran; do not give the message
above. Say: "One of this transaction's inputs has already been spent,
either by this same transaction if it was submitted before, or by another
transaction on the same UTxO. Please check in your wallet or on a chain
explorer whether this transaction's hash is on chain." If it is, the step
is done: do not prepare it again. If it is not, read the UTxOs the step
spends again and prepare it again; for `register_candidate`, the user
chooses a new registration UTxO and produces the signatures again.

Only if the transaction is rejected at submission and you warned the user
that this step's output would fall below its minimum UTxO or that it does
not balance, give that as the likely cause instead, since the ledger
rejects those before any script runs. Those warnings are the ones in
`update_d_parameter` and `update_permissioned_candidates` when their
condition held, in `update_governance` and `create_reserve`, and in
`release_from_reserve` for its imbalance. Every other failure, including
one on a step with another named defect, gets the script message above.

## After preparation

The consumer returns an unsigned transaction and a summary decoded from
those exact bytes. Tell the user what it shows:

- For `register_candidate`: the registration UTxO as the only input, one
  output to the committee candidate validator with the registration datum
  and the minimum-UTxO lovelace, the change back to the user, the fee, and
  the user's key as required signer. No script runs and nothing is minted.
- For `deregister_candidate`: the registration UTxOs spent with the
  committee candidate validator, the user's input and collateral, and their
  lovelace back to the user as change.
- For a governance step: the tokens minted or burned, the state UTxO spent
  (if any), the governance UTxO and reference scripts as reference inputs,
  the new state output and its datum, the change, the fee and the user's
  key as required signer. Point out any defect its subsection names.

The summary proves what these bytes would do if signed and submitted now.
It does not prove that the chain's scripts accept them, that the partner
chain will recognize the result, or that the keys and signatures are valid.
Before signing, the user must check in their wallet that it is on the
deployment's network, that the change returns to their own address, that
every script address is their chain's, and that the amounts and tokens are
what they expect.

Say plainly that nothing has been signed or submitted. The user imports
the transaction into a wallet that signs unsigned transactions, reviews it,
then signs and submits it. Until then nothing moves.

## Do not

- Do not invent or guess any value: an address, a key, a key hash, a
  signature, a script, a policy id, an asset name, a UTxO reference, a slot
  or an amount. Ask, or read it from the source this skill names.
- Do not produce or compute a registration signature, a key or a script
  hash yourself.
- Do not say the candidate was registered, the governance changed, the
  reserve was funded or the transaction was signed, submitted or completed.
  You prepared an unsigned transaction; the user's wallet signs and submits
  it.
- Do not present these transactions as the ones the partner chain toolkit
  builds, or say the chain's scripts will accept them.
- Do not prepare `update_key_value`, `remove_key_value`,
  `update_d_parameter`, `update_governance`,
  `update_permissioned_candidates`, `create_reserve`,
  `deposit_to_reserve`, `release_from_reserve` or `update_reserve_settings`
  without first telling the user the defect its subsection names.
- Do not mix values from two partner chains.
- Do not choose a network silently or prepare for an address on another
  network. If the network is unclear, ask.
- Do not pick a step, a chain, a candidate list or an amount for the user.
- Do not ask for a seed phrase, mnemonic, private key or signing key, and
  refuse one if offered.
