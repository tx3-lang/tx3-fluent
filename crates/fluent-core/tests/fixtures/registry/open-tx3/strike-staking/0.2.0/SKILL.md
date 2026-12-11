---
name: strike-staking
description: Prepares unsigned transactions that open, top up or close a STRIKE staking position, which earns ADA rewards, with open-tx3/strike-staking; use when the user wants to stake STRIKE, add STRIKE to their stake, or withdraw their staked STRIKE and ADA rewards.
license: Apache-2.0
revision: 1
dependencies:
  - id: wallet-address
    description: The user's own payment address on the deployment's network, copied from their wallet, whose payment part is a key, not a script. It pays the STRIKE, the ADA and the fee, posts the collateral, and receives the change and, on withdrawal, the position's STRIKE and ADA.
    required_for: [stake, add_stake, withdraw_stake]
  - id: payment-key-hash
    description: A 28-byte payment key hash, in hex, of a key the user's wallet holds. For stake it is the key of the user's address, decoded from the address or shown by the wallet; for add_stake and withdraw_stake it is the owner the position records, which the user confirms the wallet account they sign with holds, or whose address is theirs and checked to carry it. It is the transaction's required signer and the position's owner.
    required_for: [stake, add_stake, withdraw_stake]
  - id: stake-position
    description: The user's current staking position, read from a chain indexer or explorer right before preparing — the UTxO that holds the owner token whose asset name is the user's payment key hash, under the policy of the credential tokens their stake minted, and whose datum names that key hash as owner. The user may give its reference instead.
    required_for: [add_stake, withdraw_stake]
---
# Stake STRIKE with Strike Finance

## Purpose

Strike Finance's staking protocol locks STRIKE tokens in a staking script
and pays the staker rewards in ADA. Opening a position mints two credential
tokens under the protocol's credential policy: a tracker token, shared by
every position of the deployment, and an owner token whose asset name is
the staker's payment key hash. Both stay locked in the position with the
STRIKE and its ADA; neither goes to the staker's wallet. The position's
datum records the owner's payment key hash, the time it was opened and the
credential policy. The protocol's operator adds ADA rewards to positions
from time to time, by spending each position and recreating it with more
ADA, so a position's reference changes even when the user does nothing.

Transactions:

- `stake`: open a new position that locks `amount` STRIKE and 2.5 ADA and
  mints the tracker and owner tokens into it.
- `add_stake`: add `additional_amount` STRIKE to an existing position,
  keeping its datum, its tokens and the ADA it holds.
- `withdraw_stake`: close a position, burn its tracker and owner tokens, and
  return all its STRIKE and ADA, rewards included, to the user.

You prepare an unsigned transaction. Nothing is signed or submitted.

## Before you start

1. Read this skill to the end before preparing any transaction.
2. Pick the transaction from the request:
   - the user wants to start staking STRIKE, or has no position yet:
     `stake`;
   - the user has a position and wants to stake more STRIKE: `add_stake`;
   - the user wants their STRIKE back, wants to stop staking, or wants to
     collect their rewards: `withdraw_stake`. It closes the whole position;
     say so before preparing it.

   Stop and say the transactions this skill prepares cannot do it when the
   user wants to:
   - withdraw only part of their STRIKE, or collect rewards while keeping
     the position open;
   - stake any token other than STRIKE, or move STRIKE between positions;
   - trade, or use any other Strike Finance product.
3. The consumer states which network the deployment is on. Check every
   address the user gives against that network. When an address belongs to
   another network, stop and say so; never switch networks on your own.
   Testnet addresses look alike across testnets, so ask the user to confirm
   the testnet when the address format cannot tell.
4. Ask for a payment address, not a stake address, and one whose payment
   part is a key: the payment key hash must sign, so a script address cannot
   stake.
5. Agree the STRIKE amount with the user, in both display units and base
   units, before preparing `stake` or `add_stake`.

## Units

- **STRIKE amounts are base units.** `amount` and `additional_amount` count
  the staking token's smallest unit. Display units divide by 10 to the
  power of the token's decimals. Read the decimals from the token's
  registered metadata; when they are not confirmed, ask the user for the
  base-unit amount and say the display amount is unconfirmed. With 6
  decimals, "10 STRIKE" is `10000000` and "0.5 STRIKE" is `500000`. A STRIKE
  amount has no more decimal places than the token's decimals; when the user
  gives more, ask which amount they mean.
- **ADA amounts are lovelace**: 1 ADA = 1,000,000 lovelace. `stake` locks
  2,500,000 lovelace (2.5 ADA) in the position; the protocol's script
  requires at least that much. The collateral is at least 5,000,000
  lovelace (5 ADA).
- Repeat every amount back before preparing, for example "10 STRIKE
  (10,000,000 base units) and 2.5 ADA locked in a new position".
- Pass every amount to the transaction as an exact integer. Never pass a
  display amount.
- The network fee is lovelace, and you do not choose it.

## Argument preparation

The deployment supplies the `StakingScript` party (the staking script's
address) and the environment values `staking_policy_id`,
`staking_asset_name`, `mint_policy_id`, `tracker_asset_name` and
`strike_script_ref`. Do not ask the user for them, and never replace them.

### `stake`

#### Parties

- `Staker`: the user's own payment address (dependency `wallet-address`).
  It pays the STRIKE, the 2.5 ADA locked in the position and the fee, posts
  the collateral, signs, and receives the change. The wallet must hold at
  least `amount` STRIKE, a few ADA more than 2.5 for the fee and the minimum
  ADA of the change output that carries the STRIKE left over, and an
  ADA-only UTxO of at least 5 ADA, which the resolver uses as collateral.
- `StakingScript`: supplied by the deployment.

#### Signer and owner

- `owner_pkh`: the payment key hash of the `Staker` address (dependency
  `payment-key-hash`), 28 bytes as 56 hex digits. It becomes the required
  signer, the owner token's asset name and the owner recorded in the
  position. Take it from the same address the user gave; when you cannot
  decode it reliably, ask the user to read it from their wallet. Later
  top-ups and the closing need this key's signature, whichever address of
  the same wallet account pays for them.

#### Amount

- `amount`: the STRIKE the user stakes, in base units. Ask the user; never
  pick it.

The position's opening time is not an argument: the transaction records
the chain tip's time at preparation.

### `add_stake`

#### Parties

- `Staker`: the user's own payment address (dependency `wallet-address`).
  It pays the extra STRIKE and the fee, posts the collateral, signs, and
  receives the change. The wallet must hold at least `additional_amount`
  STRIKE, a few ADA for the fee and the change, and an ADA-only UTxO of at
  least 5 ADA for collateral.
- `StakingScript`: supplied by the deployment.

#### Signer

- `owner_pkh`: the owner recorded in the position's datum, a key the
  user's wallet holds (dependency `payment-key-hash`). It is usually the
  payment key hash of the `Staker` address; settle it as Finding the
  position describes, and stop only where that step stops.

#### Position

- `staking_utxo`: the user's position, as `txhash#index` (dependency
  `stake-position`). Find it as described under Finding the position
  below.

#### Amount

- `additional_amount`: the STRIKE added to the position, in base units. Ask
  the user; never pick it.

#### Finding the position

Read the position right before preparing `add_stake` or `withdraw_stake`.
The operator's reward payouts and the user's own top-ups spend the position
and recreate it under a new reference, so a reference read earlier may
already be spent.

The position is the UTxO that holds one owner token: the token whose asset
name is the owner's payment key hash, under the credential policy. The
owner is usually the key of the `Staker` address, but a wallet with several
addresses may have opened the position from another of them. Find it in
this order:

1. When the user gives a position reference, use it, and check it as
   described below.
2. Otherwise, find the credential policy in the transaction history of the
   user's addresses: the `Staker` address and any other address the user
   names as theirs. The transaction that opened their position minted two
   tokens under one policy, one of them named by the payment key hash of
   the address that staked, and sent both to the staking script's address;
   each later top-up sent the same two tokens there again. That policy is
   the credential policy. Then ask a chain indexer or explorer for the UTxO
   that currently holds the token with that policy and, as asset name, the
   payment key hash of the address that staked. When the `Staker`
   address's history shows no stake, ask the user whether they staked from
   another address or account of the same wallet, and search that
   address's history too. When the history shows positions owned by more
   than one of the user's keys, list each with its STRIKE and ADA and ask
   the user which position they mean.
3. When neither works, ask the user for the position reference, which a
   chain explorer shows as the UTxO holding their owner token.
4. When the user cannot give it either, say the `stake-position` sentence
   under External dependencies and stop.

Then settle `owner_pkh` from the owner the position's datum records:

- When it equals the payment key hash of the `Staker` address, use it.
- When it differs, show the user the datum's owner hash and ask them to
  confirm that the wallet account they sign with holds that key, for
  example because they opened the position from another address of that
  account. When they confirm, use it as `owner_pkh` and keep `Staker` as
  the address they gave; that account signs for both keys. Another
  account of the same wallet app holds other keys and cannot sign.
- When they cannot confirm, use as `Staker` an address of theirs whose
  payment key hash is that owner: the address that found the position in
  step 2 when it has that key hash, else one they give. Decode its payment
  part and use it only when it is a key whose hash equals the owner, on
  the deployment's network; otherwise say so and ask again, since
  `withdraw_stake` sends the whole position to `Staker`. Then use that
  owner as `owner_pkh`, and tell the user to sign with the wallet account
  that holds that address. Tell them too that the transaction spends only
  from that address, which must itself hold what Parties lists (for
  `add_stake`, the STRIKE to add), and that `withdraw_stake` returns the
  position to that address, not to the one they gave.
- When they can do neither, stop and say that only the wallet holding the
  position's owner key can top it up or close it.

Before using the position, check that:

- it is unspent;
- it holds exactly one owner token named `owner_pkh` and one tracker token,
  both under the same policy, with STRIKE and at least 2.5 ADA;
- its datum's owner is `owner_pkh`, and its datum's policy is the policy of
  those two tokens.

When any check fails, stop and say which. When more than one unspent UTxO
holds an owner token named `owner_pkh`, list each with its STRIKE and ADA,
and ask the user which position they mean.

### `withdraw_stake`

#### Parties

- `Staker`: the user's own payment address (dependency `wallet-address`).
  It pays the fee, posts the collateral, signs, and receives everything the
  position holds: all its STRIKE and all its ADA, rewards included. The
  wallet must hold a few ADA for the fee and an ADA-only UTxO of at least
  5 ADA for collateral.

#### Signer

- `owner_pkh`: the owner recorded in the position's datum and the owner
  token's asset name, a key the user's wallet holds (dependency
  `payment-key-hash`). It is usually the payment key hash of the `Staker`
  address; settle it as `add_stake` › Finding the position describes,
  and stop only where that step stops.

#### Position

- `staking_utxo`: the position to close, as `txhash#index` (dependency
  `stake-position`). Find it as `add_stake` › Finding the position
  describes.

Tell the user the STRIKE and the ADA the position holds now: all of it
returns to their address, and their wallet pays the fee.

## External dependencies

- `wallet-address`: you cannot see the user's wallet. The user copies their
  payment address from the wallet's receive screen. When they cannot give
  it, say: "I can't see your wallet, so I need your payment address on this
  network to prepare the staking transaction. You can copy it from your
  wallet's receive screen." For `add_stake` and `withdraw_stake`, the
  address the user staked from is simplest, but any address of the same
  wallet account works once the position's owner is settled.
- `payment-key-hash`: decoded from the payment part of the user's address,
  or shown by a wallet that displays key hashes; for `add_stake` and
  `withdraw_stake`, the owner the position's datum records, once the user
  confirms the wallet account they sign with holds it or gives its
  address. When it cannot be obtained,
  say: "I need the payment key hash of your address, the key that signs this
  transaction and owns the position, and I can't derive it reliably from
  the address. Your wallet or an address inspector can show it."
- `stake-position`: read from a chain indexer or explorer for the
  deployment's network, or given by the user, as `add_stake` › Finding
  the position describes. When it cannot be found, say: "I can't find
  your current staking position, so I can't prepare this transaction. I
  need the reference of the UTxO that holds your owner token; a chain
  explorer shows it, and it changes each time rewards are paid into the
  position."

## After preparation

The result is an unsigned transaction and a summary decoded from its bytes.
Tell the user what the summary shows:

- for `stake`: a mint of exactly one tracker token and one owner token,
  named by `owner_pkh`, under `mint_policy_id`; one output to the
  `StakingScript` address holding `amount` STRIKE, both tokens and
  2.5 ADA, with a datum naming `owner_pkh`, the opening time and that
  policy; the change to the user;
- for `add_stake`: the position spent and recreated at the
  `StakingScript` address with `additional_amount` more STRIKE, the same
  tokens, the same ADA and the same datum; the change to the user;
- for `withdraw_stake`: the position spent; a burn of exactly its tracker
  token and its owner token; one output to the user carrying the
  position's STRIKE and ADA plus the user's change;
- in each, the reference input carrying the protocol's script,
  `owner_pkh` as required signer, the collateral and the network fee.

For `add_stake`, check that the position is recreated at the address it
came from, and for `withdraw_stake`, that the burned tokens are under the
policy of the tokens the position holds. When either differs, the position
belongs to another deployment: stop and tell the user.

The summary shows what these bytes would do if signed and submitted now. It
does not prove that the scripts accept them, nor that the position is still
unspent when the user signs: a reward payout can spend it, and the
transaction then fails, so read the position again and rebuild. For
`stake`, the validity window closes 200 slots after the chain tip at
preparation; past it, rebuild.

Tell the user to check in their wallet, before signing, that it is on the
deployment's network, that the STRIKE and ADA leaving or reaching the
wallet match what you showed, that the fee is acceptable, and that the
collateral is acceptable.

Say plainly that nothing was signed or submitted: no STRIKE is locked or
returned until the user signs and submits in their wallet.

## Do not

- Do not invent a value: no address, key hash, position reference, policy
  or amount. Ask the user or read it from the sources above.
- Do not say the transaction is complete, signed or submitted; you prepared
  an unsigned transaction.
- Do not choose a network silently. When the network is unclear, ask.
- Do not use a position reference read before the latest reward payout, or
  a position whose owner is not `owner_pkh`.
- Do not present `withdraw_stake` as a partial withdrawal or a reward
  claim that keeps the position open: it closes the position.
- Do not promise a reward amount or rate; the operator decides the payouts.
- Do not ask the user for the deployment's values, and do not replace them.
- Do not ask for a seed phrase, mnemonic or private key, and refuse one if
  offered.
