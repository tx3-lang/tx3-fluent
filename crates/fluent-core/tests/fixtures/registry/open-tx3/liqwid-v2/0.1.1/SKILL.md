---
name: liqwid-v2
description: Prepares an unsigned supply of ADA to the Liqwid V2 ADA lending market, which mints qADA to the supplier, with open-tx3/liqwid-v2; use when the user wants to supply, deposit or lend ADA on Liqwid and receive qADA.
license: Apache-2.0
revision: 1
dependencies:
  - id: wallet-address
    description: The user's own bech32 payment address on the deployment's network, copied from their wallet, whose payment part is a key, not a script. It pays the ADA and the fee, posts the collateral, and receives the qADA and the change.
    required_for: [supply_ada]
  - id: payment-key-hash
    description: The 28-byte payment key hash of the user's address, in hex, decoded from the address or shown by the wallet. It is the transaction's required signer.
    required_for: [supply_ada]
  - id: market-state
    description: The ADA market's current state, read from a chain indexer or explorer right before preparing — one current action UTxO holding the action token, the current UTxO holding the market state token, and the exchange pair in that market state UTxO's datum. The action token, the market state token and the addresses holding them are per deployment; read them from the Deployment section of the protocol's README (https://github.com/open-tx3/liqwid-protocols/tree/v0.1.1/liqwid-v2), or ask the user for them or for the two UTxO references.
    required_for: [supply_ada]
---
# Supply ADA to the Liqwid V2 ADA market

## Purpose

Liqwid is a lending protocol on Cardano. A supplier deposits ADA into the ADA
market and receives qADA, a receipt token redeemable for ADA plus the interest
the market accrues. A supply spends one of the market's action UTxOs, returns
it with the deposit added and records the deposit in its datum, and mints
qADA to the supplier at the exchange rate the market state fixed at its last
batch. A later batch, run by Liqwid, folds the deposits into the market state.

Transactions:

- `supply_ada`: deposit `supply_lovelace` lovelace into the ADA market and
  mint `floor(supply_lovelace × exchange_qada ÷ exchange_lovelace)` qADA to
  the supplier.

You prepare an unsigned transaction. Nothing is signed or submitted.

## Before you start

1. Read this skill to the end before preparing `supply_ada`.
2. Use `supply_ada` only when the user wants to put ADA into Liqwid's ADA
   market and receive qADA. Stop and say this protocol cannot do it when the
   user wants to:
   - withdraw or redeem qADA for ADA;
   - borrow, repay or manage a loan;
   - supply any asset other than ADA, or use another Liqwid market.
3. The consumer states which network the deployment is on. Check every
   address the user gives against that network. When an address belongs to
   another network, stop and say so; never switch networks on your own.
   Testnet addresses look alike across testnets, so ask the user to confirm
   the testnet when the address format cannot tell.
4. Ask for a payment address, not a stake address, and one whose payment
   part is a key: the payment key hash must sign, so a script address cannot
   supply.
5. Agree the amount with the user and show the qADA they will receive, as
   Argument preparation computes it, before preparing.

## Units

- **ADA amounts are lovelace**: 1 ADA = 1,000,000 lovelace.
  `supply_lovelace` and `exchange_lovelace` are lovelace integers. Convert
  what the user says: "100 ADA" is `100000000`, "0.5 ADA" is `500000`. An
  ADA amount has at most six decimal places; when the user gives more, ask
  which amount they mean.
- **qADA amounts are base units**: `exchange_qada` and the minted quantity
  count qADA's smallest unit. Display units divide by 10 to the power of
  qADA's decimals. Read the decimals from the token's registered metadata;
  when they are not confirmed, show the base-unit amount and say the display
  amount is unconfirmed.
- Repeat both amounts back before preparing, for example "100 ADA
  (100,000,000 lovelace) for 4,305,236,194 base units of qADA".
- **Compute with exact integers.** The exchange pair is far larger than
  floating-point numbers hold exactly. Multiply first, then divide, and
  round down. Pass every amount to the transaction as an exact integer.
- The network fee is lovelace, and you do not choose it.

## Argument preparation

The deployment supplies the `ActionScript` party (the ADA market's action
validator address) and the environment values `qada_policy`,
`action_script_ref`, `qada_script` and `market_params_ref`. Do not ask the
user for them, and never replace them.

### `supply_ada`

#### Parties

- `Supplier`: the user's own payment address (dependency `wallet-address`).
  It pays the deposit and the fee, posts the collateral, signs, and receives
  the qADA with its change. The wallet must hold a few ADA more than
  `supply_lovelace`, for the fee and the minimum ADA of the output that
  carries the qADA, and an ADA-only UTxO of at least 5 ADA, which the
  resolver uses as collateral.
- `ActionScript`: supplied by the deployment.

#### Signer

- `supplier_pkh`: the payment key hash of the `Supplier` address
  (dependency `payment-key-hash`), 28 bytes as 56 hex digits. Take it from
  the same address the user gave; when you cannot decode it reliably, ask the
  user to read it from their wallet.

#### Amount

- `supply_lovelace`: the ADA the user deposits, in lovelace. Ask the user;
  never pick it.

#### Market references

Read these right before preparing (dependency `market-state`). Every supply
spends the action UTxO it uses and recreates it, and every batch spends the
action UTxOs and the market state UTxO and replaces them, so values read
earlier may already be spent.

- `action_utxo`: one current UTxO at the `ActionScript` address that holds
  the market's action token, as `txhash#index`. Any one of them works.
- `market_state_utxo`: the current UTxO holding the ADA market's state
  token, as `txhash#index`.

The action token and the market state token identify these UTxOs. They
differ per deployment and are not among the values the deployment supplies,
so obtain them, in this order:

1. Read them from the Deployment section of the protocol's README, which
   ships with the protocol and is also at
   https://github.com/open-tx3/liqwid-protocols/tree/v0.1.1/liqwid-v2. That section also gives the `ActionScript` address and the
   address holding the market state token, for an indexer that searches by
   address. Use the row for the deployment the consumer names.
2. When you cannot read the README, ask the user for the two tokens, or for
   the current `action_utxo` and `market_state_utxo` references.
3. When neither works, say the `market-state` sentence under External
   dependencies and stop.

#### Exchange pair

- `exchange_lovelace` and `exchange_qada`: read both from the datum of the
  `market_state_utxo` you pass, and from nowhere else. That datum is a list;
  its field 9, counting from 0, is a two-element list
  `[underlying lovelace, qADA supply]`. Element 0 is `exchange_lovelace`,
  element 1 is `exchange_qada`.

Neither the build nor the protocol's scripts check this pair against the
market:

- A pair that yields more qADA than the market rate, such as one from an
  older market state, fails: the qADA policy rejects the transaction.
- A pair that yields less, such as the two elements swapped, is accepted, and
  the user receives less qADA for the same ADA.

Compute the qADA the user receives,
`floor(supply_lovelace × exchange_qada ÷ exchange_lovelace)`, and show it
before preparing. When the user or Liqwid's own app quotes a different
amount for the same deposit, stop and read the market state again.

## External dependencies

- `wallet-address`: you cannot see the user's wallet. The user copies their
  payment address from the wallet's receive screen. When they cannot give
  it, say: "I can't see your wallet, so I need your payment address on this
  network to prepare the supply. You can copy it from your wallet's receive
  screen."
- `payment-key-hash`: decoded from the payment part of the user's address,
  or shown by a wallet that displays key hashes. When it cannot be obtained,
  say: "I need the payment key hash of your address, the key that signs this
  supply, and I can't derive it reliably from the address. Your wallet or an
  address inspector can show it."
- `market-state`: read from a chain indexer or explorer for the deployment's
  network: the UTxOs at the `ActionScript` address holding the action token,
  and the UTxO holding the market state token with its datum. Take the two
  tokens, and the addresses that hold them, from the Deployment section of
  the protocol's README, or from the user, as Market references describes.
  When the state cannot be read, say: "I can't read the ADA market's current state, so I can't
  prepare this supply. Without the current action and market state UTxOs and
  the exchange pair, the transaction would fail or mint you the wrong amount
  of qADA."

## After preparation

The result is an unsigned transaction and a summary decoded from its bytes.
Tell the user what the summary shows:

- the action UTxO spent and recreated at the `ActionScript` address with
  `supply_lovelace` more lovelace, the action token kept, and its datum's
  supplied and minted totals raised by the deposit and the qADA;
- a mint of exactly the computed qADA under `qada_policy`;
- an output to the user carrying that qADA and the change;
- the market state, market parameters and action validator as reference
  inputs, the payment key hash as required signer, the collateral, the
  validity window and the network fee.

The summary shows what these bytes would do if signed and submitted now. It
does not prove that the scripts accept them, nor that the action and market
state UTxOs are still unspent when the user signs: another supply or a batch
can spend them, and the transaction then fails, so read the market state
again and rebuild. The
validity window closes 300 slots after the chain tip at preparation; past
it, rebuild.

Tell the user to check in their wallet, before signing, that it is on the
deployment's network, that the ADA leaving the wallet is the deposit plus the
fee, that the qADA received (policy ID and amount) matches what you showed,
and that the collateral is acceptable.

Say plainly that nothing was signed or submitted: no ADA moves and no qADA is
minted until the user signs and submits in their wallet.

## Do not

- Do not invent a value: no address, key hash, UTxO, amount or exchange
  pair. Ask the user or read it from the sources above.
- Do not say the supply is complete, signed or submitted; you prepared an
  unsigned transaction.
- Do not choose a network silently. When the network is unclear, ask.
- Do not take the exchange pair from another UTxO, a cache, Liqwid's own
  API or app, or an earlier read, and do not swap its two elements.
- Do not compute the qADA with floating point or round it up.
- Do not ask the user for the deployment's values, and do not replace them.
- Do not use this protocol to withdraw, borrow, or supply anything but ADA.
- Do not ask for a seed phrase, mnemonic or private key, and refuse one if
  offered.
