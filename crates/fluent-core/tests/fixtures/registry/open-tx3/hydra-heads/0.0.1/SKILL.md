---
name: hydra-heads
description: Prepares unsigned Cardano transactions that model the layer-1 lifecycle of a Hydra Head (open it, commit, collect, deposit, increment, recover, decrement, close, contest, fan out or abort); use when a head participant or operator asks to prepare one of these steps, or a user asks to deposit funds into an open head.
license: Apache-2.0
revision: 1
dependencies:
  - id: wallet-address
    description: The user's own address on the deployment's network, copied from their wallet. It becomes the Participant party, which provides collateral, signs the transaction and receives the change, and in init, commit and deposit also funds it.
    required_for: [init, commit, abort, collect_com, deposit, increment, recover, decrement, close, contest, fanout]
  - id: validator-addresses
    description: The addresses of the head's four validators (µHead, µInitial, µCommit, µDeposit) on the deployment's network, each a script address with no stake part whose payment credential is that validator's script hash, from the head's operators or the published script hashes of the Hydra release the head runs.
    required_for: [init, commit, abort, collect_com, deposit, increment, recover, decrement, close, contest, fanout]
  - id: head-policy
    description: The head's identifier (the currency symbol of its HeadPolicy minting policy, fixed by the seed UTxO that opens the head) and the reference script UTxO carrying that policy, from the head's operators or their Hydra tooling.
    required_for: [init, abort, fanout]
  - id: head-parameters
    description: The parameters the participants agreed for a new head, as their hydra-nodes are configured, namely each participant's Hydra verification key and Cardano payment key hash, in the same order, and the contestation period.
    required_for: [init]
  - id: head-utxos
    description: The head's live UTxOs and their decoded datums, read from a chain explorer or the head's hydra-node, namely the state UTxO holding its ST token, the µInitial UTxOs holding participation tokens, and pending µCommit and µDeposit UTxOs.
    required_for: [commit, abort, collect_com, deposit, increment, recover, decrement, close, contest, fanout]
  - id: utxo-cbor
    description: The canonical CBOR encoding of the UTxOs being committed or deposited, and their total lovelace, produced by the head's hydra-node or the user's Hydra tooling.
    required_for: [commit, deposit]
  - id: snapshot
    description: A confirmed snapshot from the head's hydra-node, namely its number, the hash of its UTxO set and the participants' multi-signature over it (for collect_com, the hash of the initial committed UTxO set).
    required_for: [collect_com, increment, decrement, close, contest]
  - id: min-utxo-lovelace
    description: The lovelace each new output must hold to meet the network's minimum-UTxO rule under its current protocol parameters (for abort and a step that pays its fee from the head, the change output's minimum), from the head's hydra-node, its operators or a transaction builder.
    required_for: [init, commit, abort, deposit, collect_com, increment, decrement, close, contest, fanout]
---
# Hydra Heads

## Purpose

Hydra is Cardano's layer-2 state-channel protocol. A head is a private
ledger that a fixed set of participants open by locking funds on layer 1,
run off-chain, and close to settle the result back on layer 1. A state
token (ST) minted for the head marks its state UTxO at the µHead
validator; each participant holds a participation token (PT). The
off-chain snapshots and their signatures are produced by the participants'
hydra-nodes, never by this protocol.

This protocol models the layer-1 transactions of a head's lifecycle in a
simplified form: one PT bundle instead of one output per participant, one
µCommit UTxO collected or refunded, one consolidated fanout output. Its
datums and redeemers are the protocol's own model, not the exact shapes the
validators of a given Hydra release read. A hydra-node normally builds,
signs and posts these transactions itself.

- `init`: open a head: spend a seed UTxO, mint the ST, create the head state UTxO and the PT bucket at µInitial.
- `commit`: move a participant's PT from µInitial to µCommit, locking the funds they bring into the head.
- `abort`: cancel a head before it opens: burn the ST and PTs and refund one pending commit.
- `collect_com`: absorb a µCommit UTxO into the head state UTxO, opening the head.
- `deposit`: lock funds at µDeposit for an open head to pull in (an incremental commit).
- `increment`: pull a deposit into the open head under a newer snapshot.
- `recover`: return a deposit to the participant after its deadline passed unclaimed.
- `decrement`: release funds from the open head to a layer-1 address under a newer snapshot.
- `close`: post a confirmed snapshot and start the contestation period.
- `contest`: post a newer snapshot to a closed head before its deadline.
- `fanout`: after the deadline, pay out the final snapshot's funds and burn the ST and PTs.

## Before you start

1. Pick the transaction from what the user asks:
   - "deposit", "add funds to", "top up" an open head → `deposit`.
   - "get my deposit back", "reclaim a deposit" after its deadline →
     `recover`.
   - "open", "start", "init" a head → `init`; then each participant's
     `commit`; then `collect_com`, or `abort` to cancel before it opens.
   - "pull in a deposit" → `increment`; "withdraw", "decommit", "release
     funds" without closing → `decrement`.
   - "close" the head → `close`; "contest" a closed head → `contest`;
     "finalize", "fan out", "settle" after the deadline → `fanout`.
   If the request does not name a step, ask which one; never pick a
   lifecycle step for the user.
2. Tell the user, before you prepare anything, that these transactions are
   a simplified model of Hydra's layer-1 transactions and that their datums
   and redeemers do not match the validators that current Hydra releases
   publish. A transaction that runs a Hydra validator or minting policy
   will most likely be rejected when it is prepared or submitted. `deposit`
   runs none: it only pays to the µDeposit address, so it can be submitted,
   and funds locked there under a datum the validator cannot read may never
   come back. The same holds for whatever `commit` locks, should it ever be
   accepted. `init` is never accepted: it pays out participation tokens it
   does not mint. In `collect_com`, `increment`, `decrement`, `close`,
   `contest` and `fanout` the user pays nothing in: the fee comes out of
   the head's own funds, part of which goes to the user as change. Prepare
   one only if the user, having heard this, still asks for it; for real
   funds, point them to their head's hydra-node, which builds these steps
   itself.
3. Identify the head. The user names it by its identifier (the head ID, a
   policy id) or through its operators. Read its state UTxO and datum
   (dependency `head-utxos`) and check the state fits the step: `commit`,
   `collect_com` and `abort` need a head that is still initializing;
   `deposit`, `increment`, `decrement` and `close` an open head; `contest`
   a closed head before its deadline; `fanout` a closed head after it. If
   it does not fit, tell the user and stop. For `deposit`, the check is
   that the head is open; if you cannot read its state, ask the user to
   confirm it with the head's operators before preparing.
4. Check every address the user gives against the deployment's network,
   which the consumer states. If an address belongs to another network, say
   so and stop; never switch networks to fit the address. The participant's
   address must have a payment key, since it signs; a script address or a
   stake address cannot be used.
5. Check that the user is a participant of the head (their payment key hash
   is in its parameters) for every step but `deposit` and `recover`. If not,
   say only a participant can prepare it and stop.

## Units

- **Lovelace.** Every ADA amount is in lovelace, a whole number:
  1 ADA = 1,000,000 lovelace. Convert what the user says ("10 ADA" is
  `10000000`) and repeat it back in both units before preparing.
- **Milliseconds.** `contestation_period` is a duration in milliseconds:
  10 minutes is `600000`.
- **POSIX time.** `deadline` is a point in time in POSIX milliseconds (since
  1970-01-01 UTC). Convert a date the user gives and repeat it back as a UTC
  date and time.
- **Slots.** `deadline_slot` is a slot number of the deployment's network.
  Convert a POSIX time to a slot with that network's start time and slot
  length; if you cannot, ask the user for the slot.
- **Counts.** `pt_count` and `pt_burn_count` count participation tokens;
  snapshot numbers are whole numbers that only grow.
- **Bytes.** Every `Bytes` argument is hex: key hashes and the head ID are
  28 bytes, UTxO-set hashes 32 bytes. A recipient typed as `Bytes`
  (`refund_recipient`, `release_recipient`, `fanout_recipient`) is the raw
  bytes of the address, the bech32 address decoded, not its text.
- **UTxO references.** A `UtxoRef` is `<tx hash>#<index>`.
- The network fee is in lovelace, chosen by the resolver, and appears in the
  summary.

## Argument preparation

Common to every transaction:

- `Participant` (party): the user's own address (dependency
  `wallet-address`). It provides collateral, signs the transaction and
  receives the change. Only in `init`, `commit` and `deposit` does it also
  pay the outputs and the fee; in every other step the fee comes out of
  the script UTxOs the transaction spends.
- `HeadScript`, `InitialScript`, `CommitScript`, `DepositScript`
  (parties): the µHead, µInitial, µCommit and µDeposit validator addresses
  (dependency `validator-addresses`). Use only the ones the transaction
  names below. Check each carries the expected validator's script hash.
- `head_id`: the head ID, taken from the head's datum or its ST token's
  policy id.
- `params` (where taken): the head parameters record exactly as the
  current head datum carries it: `contestation_period`, `parties`,
  `participants` and `head_id`. Never edit them.
- `pt_count` (where taken): the number of PTs on the head state UTxO
  being spent, which the new head output carries on (or `fanout` burns).
  `init` and `collect_com` define it in their subsections.
- `head_ref` (where taken): the head state UTxO, the one holding the ST
  (dependency `head-utxos`).

The deployment supplies the ST token name and the reference script UTxOs
of the µHead, µInitial, µCommit and µDeposit validators. Never ask the user
for them. The resolver selects the participant's UTxOs and computes the
fee.

**Paying the fee from the head.** In `collect_com`, `increment`, `decrement`,
`close`, `contest` and `fanout`, every spent input belongs to a validator
and the participant's UTxO is only collateral, which pays nothing. The fee
and a change output must therefore come out of the head's own lovelace. A
head output set to the head's whole value leaves the transaction
unbalanced, and the ledger rejects it whatever ADA the user holds. Tell the
user, before preparing, that a real head validator rejects any head value
going to the fee or to the preparer's change, and that whoever prepares
this step receives part of the head's funds as change. If they still ask:

- Ask the user for a fee margin in ADA: the lovelace that leaves the head
  for the fee and the change. It must cover the network fee and leave a
  change output of at least the network's minimum-UTxO lovelace
  (dependency `min-utxo-lovelace`). Never choose it yourself. `fanout`
  needs one only in the case its subsection names.
- The head output amounts the subsections below give already have the
  margin taken off; do not subtract it again.
- After preparation, check the summary. In `collect_com`, `decrement`,
  `close` and `contest`, the fee must be below the margin, and the change
  is the margin less the fee. In `increment` the fee must be below the
  margin plus any part of the deposit not pulled in, and the change is
  that sum less the fee. In `fanout` there is no fee-below-margin test,
  with or without a shortfall margin: the change is the head's lovelace
  less the `fanout_lovelace` passed (the payout, less any shortfall
  margin) less the fee. In every step, the change output must be at least
  the minimum-UTxO lovelace and no larger than the funds spent. When any of
  these fails, the transaction does not balance: say so (see External
  dependencies) and do not hand it over.

### `init`

Parties: `Participant`, `HeadScript`, `InitialScript`.

This model's `init` cannot balance: the µInitial output carries `pt_count`
PTs, but the transaction mints only the ST, so the ledger rejects it at
submission. Tell the user this and stop; prepare it only if they still
ask, as an example that will not be accepted.

- `seed_ref`: a UTxO at the participant's address that this transaction
  spends; it makes the head ID unique. Ask the user to choose one from
  their wallet.
- `head_id` and `head_policy_ref`: the head ID computed from that seed and
  the reference script UTxO carrying the head's minting policy (dependency
  `head-policy`). Never compute or guess the head ID yourself.
- `contestation_period`: in milliseconds, as the participants agreed
  (dependency `head-parameters`).
- `parties`: the participants' Hydra verification keys, hex, one per
  participant (dependency `head-parameters`).
- `participants`: the participants' Cardano payment key hashes, hex, in the
  same order as `parties` (dependency `head-parameters`).
- `head_utxo_lovelace` and `initial_utxo_lovelace`: the lovelace the head
  state output and the µInitial output hold (dependency
  `min-utxo-lovelace`).
- `pt_count`: the number of participants. Count `participants` yourself; it
  must equal the length of both lists.

The head state output carries the ST and an initial datum with the
parameters and the seed; the µInitial output carries `pt_count` PTs, whose
token name in this model is the head ID and which nothing mints.

### `commit`

Parties: `Participant`, `InitialScript`, `CommitScript`.

- `head_id`: as above.
- `party`: the user's own Hydra verification key, hex, as listed in the
  head parameters' `parties`.
- `initial_pt_ref`: the µInitial UTxO holding the user's PT (dependency
  `head-utxos`).
- `committed_cbor` and `committed_lovelace`: the canonical CBOR of the
  UTxOs the user brings into the head and their total lovelace (dependency
  `utxo-cbor`). The resolver funds the commit from any of the participant's
  UTxOs; it does not necessarily spend the ones `committed_cbor` describes.
- `commit_utxo_lovelace`: the extra lovelace the µCommit output holds
  (dependency `min-utxo-lovelace`).
- `new_commit_ref_tx` and `new_commit_ref_idx`: the µCommit output this
  same transaction creates; it is the first output, so the index is `0`.
  The transaction hash cannot be known in advance, because it changes with
  the redeemer that carries it. Tell the user this model cannot name its
  own output correctly and that a validator checking it rejects the
  transaction; prepare it only if they still ask, with the hash they give.

### `abort`

Parties: `Participant`, `HeadScript`, `CommitScript`, `InitialScript`.

This model refunds exactly one pending µCommit UTxO and burns the PTs of
one µInitial UTxO. If the head has more of either, tell the user it cannot
be aborted by this transaction and stop.

- `head_id`, `head_ref`: as above; the head must still be initializing.
- `head_policy_ref`: the reference script UTxO of the head's minting policy
  (dependency `head-policy`).
- `commit_ref`: the pending µCommit UTxO (dependency `head-utxos`).
- `initial_ref`: the µInitial UTxO whose PTs are burned (dependency
  `head-utxos`).
- `refund_lovelace`: the whole lovelace of `commit_ref`, read from the
  UTxO itself (its datum carries no amount): what the committer brought
  plus the minimum-UTxO lovelace they added. It returns to the committer.
- `refund_recipient`: the committer's address, as raw address bytes in
  hex. Ask the user and confirm it belongs to whoever committed.
- `pt_burn_count`: the number of PTs held by `commit_ref` and
  `initial_ref` together.

The fee comes out of the lovelace of the head and µInitial UTxOs, and
whatever they hold beyond it goes to the participant as change; tell the
user. If they hold less than the fee plus a minimum-UTxO change output,
the transaction does not balance: say so and stop.

### `collect_com`

Parties: `Participant`, `HeadScript`, `CommitScript`.

This model collects exactly one µCommit UTxO. If the head has commits in
more than one UTxO, tell the user it cannot be opened by this transaction
and stop.

- `head_id`, `head_ref`, `params`: as above; take `params` from the
  initial datum.
- `commit_ref`: the µCommit UTxO (dependency `head-utxos`).
- `pt_count`: the PTs `commit_ref` holds, one in this model. The
  initializing head UTxO holds none, so a larger count does not balance.
- `initial_utxo_hash`: the hash of the committed UTxO set, from the
  participants' hydra-nodes (dependency `snapshot`).
- `head_out_lovelace`: the lovelace of the head state UTxO plus that of
  `commit_ref`, less the fee margin (see "Paying the fee from the head").

The new head output carries the ST, `pt_count` PTs and an open datum at
snapshot `0`.

### `deposit`

Parties: `Participant`, `DepositScript`.

Repeat the warning from "Before you start" before preparing it: this is a
plain payment that runs no validator, and the deposit leaves µDeposit only
through `increment` or `recover`, both checked against its datum.

- `head_id`: the ID of the open head the user wants to deposit into.
- `deadline`: in POSIX milliseconds, after which the user may `recover`
  the deposit. Ask the user; the head's operators state how long their node
  needs to pull a deposit in, and a deadline sooner than that may leave it
  unclaimed.
- `deposit_cbor` and `deposit_lovelace`: the canonical CBOR of the UTxOs
  being deposited and their total lovelace (dependency `utxo-cbor`). The
  resolver funds the deposit from any of the participant's UTxOs; it does
  not necessarily spend the ones `deposit_cbor` describes.
- `deposit_utxo_lovelace`: the extra lovelace the µDeposit output holds
  (dependency `min-utxo-lovelace`).

The µDeposit output carries `deposit_lovelace + deposit_utxo_lovelace`
with a datum of the head ID, the deadline and the CBOR. The user's address
must hold that plus the network fee.

### `increment`

Parties: `Participant`, `HeadScript`, `DepositScript`.

- `head_id`, `head_ref`, `params`, `pt_count`: as above; the head must be
  open.
- `deposit_ref`: the µDeposit UTxO being pulled in (dependency
  `head-utxos`); its datum's head ID must be this head's.
- `new_snapshot_number`, `new_utxo_hash`, `signature`: the confirmed
  snapshot that includes the deposit (dependency `snapshot`). Its number
  must be greater than the open datum's.
- `head_out_lovelace`: the lovelace the head state UTxO holds now, less
  the fee margin (see "Paying the fee from the head").
- `pulled_lovelace`: the whole lovelace of `deposit_ref`. A smaller value
  pays the difference to the participant as change.

### `recover`

Parties: `Participant`, `DepositScript`.

Prepare it only after the deposit's deadline (POSIX milliseconds in its
datum) has passed: the transaction is valid from the current slot onward.

- `deposit_ref`: the µDeposit UTxO the user deposited (dependency
  `head-utxos`). Confirm the user made that deposit: the whole deposit,
  less the fee, goes to the participant.
- `refund_lovelace`: the lovelace of `deposit_ref`. The transaction returns
  the whole deposit whatever this value says.

### `decrement`

Parties: `Participant`, `HeadScript`.

- `head_id`, `head_ref`, `params`, `pt_count`: as above; the head must be
  open.
- `new_snapshot_number`, `new_utxo_hash`, `signature`: the confirmed
  snapshot that removes the released funds (dependency `snapshot`).
- `released_lovelace`: the lovelace leaving the head, as that snapshot
  agreed.
- `release_recipient`: the address receiving it, as raw address bytes in
  hex, as that snapshot agreed.
- `head_out_lovelace`: the lovelace the head state UTxO holds now, less
  `released_lovelace` and the fee margin (see "Paying the fee from the
  head").

### `close`

Parties: `Participant`, `HeadScript`.

- `head_id`, `head_ref`, `params`, `pt_count`: as above; the head must be
  open.
- `snapshot_number`, `utxo_hash`, `signature`: the latest confirmed
  snapshot (dependency `snapshot`).
- `head_out_lovelace`: the lovelace the head state UTxO holds now, less
  the fee margin (see "Paying the fee from the head").
- `deadline`: the end of the contestation period in POSIX milliseconds:
  the current time plus `params`' `contestation_period`. Compute it and
  show it as a UTC date and time.
- `initial_contesters`: an empty list.

### `contest`

Parties: `Participant`, `HeadScript`.

Prepare it only before the closed datum's deadline; the transaction is
valid for 600 slots from preparation.

- `head_id`, `head_ref`, `params`, `pt_count`: as above; the head must be
  closed.
- `snapshot_number`, `utxo_hash`, `signature`: a confirmed snapshot newer
  than the closed datum's (dependency `snapshot`). If the user has none
  newer, there is nothing to contest; say so and stop.
- `contester`: the user's payment key hash, hex.
- `contesters`: the closed datum's contester list with `contester`
  appended.
- `deadline`: the closed datum's deadline, unchanged.
- `head_out_lovelace`: the lovelace the head state UTxO holds now, less
  the fee margin (see "Paying the fee from the head").

### `fanout`

Parties: `Participant`, `HeadScript`.

This model pays the final snapshot out as one output to one recipient. If
the final snapshot holds funds of more than one owner, tell the user this
transaction cannot pay each owner and stop.

- `head_id`, `head_ref`, `pt_count`: as above; the head must be closed and
  past its deadline.
- `head_policy_ref`: the reference script UTxO of the head's minting
  policy (dependency `head-policy`).
- `final_snapshot_number` and `final_utxo_hash`: the closed datum's
  snapshot number and UTxO hash.
- `deadline_slot`: a slot at or after the closed datum's deadline (see
  Units). An earlier slot makes the validator reject it.
- `fanout_lovelace`: the lovelace the final snapshot pays out, in full. The
  fee and the change come out of the head's lovelace above the payout (the
  extra lovelace the head carries beyond the snapshot's funds, which no
  snapshot counts): whatever the head holds beyond `fanout_lovelace`, less
  the fee, goes to the participant as change. Ask for no margin at first. If
  that surplus cannot cover the fee plus a minimum-UTxO change output (the
  check in "Paying the fee from the head" fails), tell the user the head
  cannot pay the full snapshot and its fee. Only if they still ask, take a
  fee margin they choose out of the payout, just enough for that shortfall:
  pass the payout less that margin as `fanout_lovelace`, and tell them the
  recipient is then paid less than the snapshot agreed.
- `fanout_recipient`: the owner of the final snapshot's funds, as raw
  address bytes in hex.

## External dependencies

- `wallet-address`: the user's own address. You cannot see their wallet.
  When they cannot give it, say: "I can't see your wallet, so I need your
  address to prepare this. Copy it from your wallet's receive screen; it
  must be an address with a payment key on this network."
- `validator-addresses`: the head's four validator addresses. When you
  cannot obtain them, say: "I need the addresses of this head's Hydra
  validators on this network. Please ask the head's operators, or share
  the Hydra version the head runs so they can be derived from its
  published script hashes."
- `head-policy`: the head ID and its minting policy's reference script.
  When you cannot obtain them, say: "I need this head's ID and the
  reference script of its minting policy, and I can't compute them. Please
  get them from the head's operators or their Hydra tooling."
- `head-parameters`: the participants' keys and contestation period. When
  any is missing, say: "Opening a head needs every participant's Hydra
  verification key and Cardano payment key hash, in the same order, and
  the agreed contestation period. Please provide the missing values:
  <list>."
- `head-utxos`: the head's UTxOs and datums. When you cannot read them,
  say: "I need this head's current on-chain state to prepare this step.
  Please share the head's state UTxO (transaction hash and index), or the
  UTxO this step spends, so I can read it."
- `utxo-cbor`: the CBOR of the committed or deposited UTxOs. When it is
  missing, say: "I need the canonical CBOR of the funds you are bringing
  into the head, and I can't build it myself. Please get it from your
  head's hydra-node or your Hydra tooling, with its total in ADA."
- `snapshot`: a confirmed snapshot. When it is missing, say: "This step
  needs a snapshot the head's participants have signed: its number, its
  UTxO hash and the signature. Please get them from your hydra-node."
- `min-utxo-lovelace`: the minimum lovelace of a new output, a script
  output or the change of a step that pays its fee from the head or the
  µInitial UTxO. When it is missing, say: "I need the minimum amount of
  ADA each new output must hold on this network. Please get it from your
  hydra-node or your transaction builder."

If preparation fails because the participant's inputs or collateral
cannot be found or are short, say: "Your address doesn't hold enough ADA
for this step's collateral (and, for an init, a commit or a deposit, its
outputs plus the network fee), or its funds aren't visible to the resolver
yet."

If a step that pays its fee from the head fails the check in "Paying the
fee from the head", or is rejected at submission because its value does
not balance, say: "This transaction doesn't balance. In this model the
fee comes out of the head's own funds, and what was left of them for it
was too small; adding ADA to your address won't help. Taking more of the
head's funds would grow your change (in a fanout, it would pay the
recipient less than the snapshot), and a real Hydra validator rejects that
anyway; your head's hydra-node can build this step instead."

If `init` fails or is rejected at submission, say: "This transaction pays
out participation tokens it never mints, so the ledger can't accept it.
This model can't open a head; your hydra-node opens heads itself."

If preparation fails while evaluating a validator or the minting policy,
say: "A Hydra validator rejected this transaction. This protocol models
Hydra's transactions in a simplified form that current validators may not
accept; your head's hydra-node can build this step instead."

## After preparation

The consumer returns an unsigned transaction and a summary decoded from
those exact bytes. Tell the user what it shows:

- For `deposit`: one output to the µDeposit address carrying the deposit
  and its extra lovelace, with an inline datum of the head ID, the deadline
  and the CBOR; a change output back to the user; the network fee; the
  user's key as required signer. No validator runs and nothing is minted.
- For a step that spends a head UTxO: the spent validator UTxOs with their
  redeemers, the validators' reference scripts as reference inputs, a
  collateral input from the participant, the new head output with the ST
  and PTs and its new datum (and, for `decrement`, `abort` and `fanout`,
  the payment to the recipient), the change, and the fee. Point out that
  the fee and the change come out of the head's funds, not the user's.
- For `init`: the seed among the inputs, the ST minted, the head state
  output and the µInitial output. Point out that the µInitial output's
  PTs are not among the minted tokens, which is why it will be rejected.
- For `abort` and `fanout`: the ST and PTs burned.

The summary proves what these bytes would do if signed and submitted now.
It does not prove that the head's validators accept them, that the head's
hydra-nodes will recognize the result, or that the snapshot data is the one
the participants signed. Before signing, the user must check in their
wallet that it is on the deployment's network, that the change returns to
their own address, that every validator address and recipient is the one
they expect, and that the amounts are what they agreed to.

Say plainly that nothing has been signed or submitted. The user imports
the transaction into a wallet that signs unsigned transactions, reviews it,
then signs and submits it. Until then nothing moves.

## Do not

- Do not invent or guess any value: an address, a key, a key hash, a head
  ID, a UTxO reference, a snapshot, a signature, a CBOR bundle or an
  amount. Ask, or read it from the source this skill names.
- Do not compute a head ID, a UTxO-set hash, a snapshot signature or a
  canonical CBOR encoding yourself.
- Do not say the head was opened, the funds were committed or deposited,
  the head was closed or fanned out, or the transaction was signed,
  submitted or completed. You prepared an unsigned transaction; the user's
  wallet signs and submits it.
- Do not present these transactions as the ones a hydra-node posts, or say
  a Hydra validator will accept them.
- Do not prepare `deposit` or `commit` without first telling the user that
  funds locked under this model's datums may never come back, `init`
  without telling them it cannot be accepted, or a step that spends the
  head UTxO without telling them its fee comes out of the head's funds.
- Do not choose a network silently or prepare for an address on another
  network. If the network is unclear, ask.
- Do not pick a lifecycle step, a head or an amount for the user.
- Do not ask for a seed phrase, mnemonic, private key or Hydra signing key,
  and refuse one if offered.
