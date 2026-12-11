---
name: indigo
description: Prepares unsigned Indigo V3 transactions with open-tx3/indigo, staking INDY (stake, add, withdraw part, unstake, each paying out the pending ADA reward) and managing an existing ADA-collateral CDP (deposit ADA, repay, withdraw ADA, borrow more iAsset, close); use when the user wants to stake, add to, withdraw or unstake INDY on Indigo, or deposit to, repay, withdraw from, borrow against or close their Indigo CDP.
license: Apache-2.0
revision: 1
dependencies:
  - id: wallet-address
    description: The user's own payment address on the deployment's network, copied from their wallet, whose payment part is a key, not a script. It pays the amounts and the fee, posts the collateral, and receives the change, the INDY, the iAsset or the ADA the transaction returns.
    required_for: [create_staking, adjust_staking, withdraw_staking, unstake, adjust_cdp_mint, adjust_cdp_burn, close_cdp, withdraw_cdp, borrow_cdp]
  - id: payment-key-hash
    description: The 28-byte payment key hash of the user's address, in hex, decoded from the address or shown by the wallet. It is the transaction's required signer and the owner recorded on the position or CDP.
    required_for: [create_staking, adjust_staking, withdraw_staking, unstake, adjust_cdp_mint, adjust_cdp_burn, close_cdp, withdraw_cdp, borrow_cdp]
  - id: staking-state
    description: The current Staking Manager UTxO and its datum (total stake and snapshot ADA), and, for an existing position, the user's Staking Position UTxO with its datum and staked INDY, read from a chain indexer or explorer right before preparing. The tokens and the address that identify them are per deployment; read them from the Deployment section of the protocol's README (https://github.com/open-tx3/indigo-protocols/tree/v3.0.1/indigo), or ask the user for the UTxO references.
    required_for: [create_staking, adjust_staking, withdraw_staking, unstake]
  - id: cdp-state
    description: The user's CDP UTxO with its address, lovelace and datum (owner, iAsset, collateral asset, debt), one plain Interest Collection UTxO, and the iAsset's configuration, collateral-asset state and interest oracle UTxOs, read from a chain indexer or explorer right before preparing. The tokens and addresses that identify them are per deployment; read them from the Deployment section of the protocol's README, or ask the user for the UTxO references.
    required_for: [adjust_cdp_mint, adjust_cdp_burn, close_cdp, withdraw_cdp, borrow_cdp]
  - id: interest-settlement
    description: The settlement time, the new interest accumulator and the accrued interest of the CDP at that time, as Indigo's own interest computation (its app or SDK) produces them from the interest oracle and the CDP datum. They are not read from one UTxO and cannot be estimated.
    required_for: [adjust_cdp_mint, adjust_cdp_burn, close_cdp, withdraw_cdp, borrow_cdp]
  - id: pyth-price-update
    description: A fresh signed Pyth price update for the CDP's iAsset and collateral pair (the message bytes and its time), the price numerator and denominator Indigo's feed validator derives from it, and that feed validator's reward address and reference script UTxO, obtained through Indigo's own price flow (its app or SDK) and under about four minutes old when preparing.
    required_for: [withdraw_cdp, borrow_cdp]
  - id: treasury-state
    description: One current Treasury UTxO and the debt-minting fee for the borrow, which the iAsset's configuration sets, as Indigo's own computation (its app or SDK) produces it.
    required_for: [borrow_cdp]
---
# Stake INDY and manage an ADA-collateral CDP on Indigo V3

## Purpose

Indigo is a synthetic-asset protocol on Cardano. A user locks ADA in a
collateralised debt position (CDP) and mints iAssets (iUSD, iBTC, iETH and
others) against it; every change to a CDP settles the interest it has accrued
to Indigo's Interest Collection validator. Holders of INDY, Indigo's
governance token, stake it in a position and earn ADA rewards from protocol
revenue. A Stability Pool lets iAsset holders absorb liquidations; this
interface describes its request transactions but cannot build them yet.

Transactions:

- `create_staking`: open a new staking position with `indy_amount` INDY.
- `adjust_staking`: add INDY to an existing position and collect its pending
  ADA reward.
- `withdraw_staking`: take part of the INDY out of a position and collect its
  pending ADA reward.
- `unstake`: close a position, returning all its INDY and its pending ADA
  reward.
- `adjust_cdp_mint`: deposit more ADA collateral into the user's CDP.
- `adjust_cdp_burn`: repay part of the CDP's iAsset debt.
- `close_cdp`: repay all the CDP's debt and take back all its ADA collateral.
- `withdraw_cdp`: take ADA collateral out of the CDP, under a price check.
- `borrow_cdp`: mint more iAsset against the CDP, under a price check, paying
  a debt-minting fee.
- `create_sp_account`: open a Stability Pool account. Not buildable; see its
  subsection.
- `adjust_sp_account`: deposit to or withdraw from a Stability Pool account.
  Not buildable; see its subsection.
- `close_sp_account`: close a Stability Pool account. Not buildable; see its
  subsection.

You prepare an unsigned transaction. Nothing is signed or submitted.

## Before you start

1. Read this skill to the end before preparing any transaction.
2. Match the request to one transaction:
   - stake INDY for the first time, or open another position:
     `create_staking`;
   - add INDY to a position: `adjust_staking`;
   - take some INDY out and keep the position: `withdraw_staking`;
   - take all INDY out, or close the position: `unstake`;
   - claim only the pending ADA reward: there is no claim transaction; say
     so, and offer `adjust_staking`, `withdraw_staking` or `unstake`, each of
     which pays it out;
   - add ADA collateral to a CDP: `adjust_cdp_mint`;
   - repay part of a CDP's debt: `adjust_cdp_burn`;
   - repay everything and get the ADA back: `close_cdp`;
   - take ADA collateral out of a CDP: `withdraw_cdp`;
   - borrow or mint more iAsset from a CDP: `borrow_cdp`.
3. Stop and say this interface cannot do it when the user wants to:
   - open a new CDP; this interface has no transaction for it;
   - use a CDP whose collateral is not ADA;
   - deposit to, withdraw from or close a Stability Pool account (see the
     Stability Pool subsections);
   - liquidate or redeem against a CDP, swap iAssets, or vote;
   - add INDY to, or withdraw part of, a position that holds vote locks.
4. The consumer states which network the deployment is on. Check every
   address the user gives against that network. When an address belongs to
   another network, stop and say so; never switch networks on your own.
   Testnet addresses look alike across testnets, so ask the user to confirm
   the testnet when the address format cannot tell.
5. Ask for a payment address, not a stake address, and one whose payment
   part is a key: the payment key hash signs every transaction here. The
   wallet also needs an ADA-only UTxO of at least 5 ADA, which the resolver
   uses as collateral, besides the ADA the transaction spends.
6. A position or CDP belongs to the key hash in its datum. Prepare a
   transaction on an existing position or CDP only when that owner equals
   the user's payment key hash; otherwise stop and say the wallet does not
   own it.
7. Agree the user's own amount with them before preparing, and show what
   they will pay and receive, as Argument preparation computes it. For a CDP
   transaction, the part that depends on the accrued interest comes from
   settlement values obtained only after that agreement, immediately before
   preparing; show it with the prepared transaction, and when the user does
   not accept it, obtain fresh values and prepare again.

## Units

- **ADA amounts are lovelace**: 1 ADA = 1,000,000 lovelace. Convert what the
  user says: "100 ADA" is `100000000`, "0.5 ADA" is `500000`. An ADA amount
  has at most six decimal places; when the user gives more, ask which amount
  they mean. `collateral_change`, `new_collateral`, `reward_lovelace` and
  every UTxO's ADA are lovelace.
- **INDY and iAsset amounts are base units**: `indy_amount`,
  `adjust_amount`, `withdraw_amount`, `unstake_amount`, `old_total_stake`,
  `minted_change`, `mint_to_user`, `burn_amount`, `interest_fee`,
  `new_minted_total`, `debt_adjustment` and `treasury_fee` count the token's
  smallest unit. Display units divide by 10 to the power of the token's
  decimals. Read the decimals from the token's registered metadata; when
  they are not confirmed, show the base-unit amount and say the display
  amount is unconfirmed.
- **Snapshot ADA** (`current_snapshot_ada`, `snapshot_ada`) is a scaled
  counter, not an amount: the reward of a position is
  `floor((manager snapshot − position snapshot) × staked INDY ÷ 10^12)`
  lovelace, with staked INDY in base units.
- **The interest accumulator** (`accumulator`) is a scaled counter with no
  unit. Pass it exactly as Indigo's interest computation gives it. It is far
  above 2^53 (9,007,199,254,740,992), and a host that parses arguments as
  floating-point numbers silently rounds an integer that large; After
  preparation says how to check the transaction for it.
- **Times** (`timestamp_ms`, `pyth_timestamp_ms`) are POSIX milliseconds.
- Repeat amounts back before preparing, for example "100 INDY
  (100,000,000 base units)" or "50 ADA (50,000,000 lovelace)".
- **Compute with exact integers.** Several values here exceed what
  floating-point numbers hold exactly. Multiply first, then divide, and
  round down. Pass every amount as an exact integer, as a JSON number, never
  as a string.
- The network fee is lovelace, and you do not choose it.

## Argument preparation

The deployment supplies the parties `CdpScript`, `StabilityPoolScript`,
`StakingScript`, `InterestCollectorScript`, `PythStateWithdraw` and
`TreasuryScript`, and every environment value: the iAsset, CDP NFT, staking
manager, staking position and INDY policies and token names, and the
reference script UTxOs. Do not ask the user for them, and never replace them.

`User` is always the user's own payment address (dependency
`wallet-address`), and `owner_pkh` is always its payment key hash
(dependency `payment-key-hash`), 28 bytes as 56 hex digits. Take it from the
same address the user gave; when you cannot decode it reliably, ask the user
to read it from their wallet.

The parties `CdpUserAddr` and `FeedValidator` are given per call. Only the
CDP transactions use `CdpUserAddr`, and only `withdraw_cdp` and `borrow_cdp`
use `FeedValidator`. When a transaction that does not use one still needs a
value for it, pass the `User` address; the transaction ignores it.

Read every UTxO right before preparing. Each transaction here spends shared
UTxOs (the Staking Manager, an Interest Collection UTxO, a Treasury UTxO)
that any other user's transaction can spend first; a reference read earlier
may already be spent. Pass a UTxO reference as `txhash#index`.

### `create_staking`

- `User`, `owner_pkh`: as above. The wallet must hold `indy_amount` INDY and
  a few ADA for the fee and the new position's minimum ADA, besides the
  collateral.
- `indy_amount`: the INDY to stake, in base units. Ask the user; never pick
  it.
- `manager_utxo`: the current Staking Manager UTxO, the one UTxO at the
  `StakingScript` address holding the staking manager token (dependency
  `staking-state`).
- `old_total_stake`: the total stake in that UTxO's datum. The datum is
  constructor 0 holding constructor 0 of `[total stake, constructor 0 of
  [snapshot ADA]]`; take the first field.
- `current_snapshot_ada`: the snapshot ADA in the same datum, the second
  field's only element.

Take both numbers from the datum of the `manager_utxo` you pass, and from
nowhere else. The new position starts at the manager's snapshot, so it has
no reward yet.

### `adjust_staking`

- `User`, `owner_pkh`: as above. The wallet must hold `adjust_amount` INDY;
  the fee and the change's minimum ADA come from the wallet's ADA less what
  the reward covers, so a position with no pending reward needs about 3 ADA
  besides the collateral.
- `indy_asset_name`: the deployment's INDY token name in hex. Take it from
  the INDY row of the README's Deployment section for the network the
  consumer states (`494e4459`, which is `INDY`, where that section lists
  it), or from the INDY name the consumer shows for the deployment. When neither gives it,
  stop and say the INDY token of this deployment is not known; do not ask
  the user for it.
- `adjust_amount`: the INDY to add, in base units, greater than zero. Ask the
  user.
- `manager_utxo`, `old_total_stake`, `snapshot_ada`: the current Staking
  Manager UTxO and the total stake and snapshot ADA from its datum, as in
  `create_staking` (dependency `staking-state`).
- `position_utxo`: the user's Staking Position UTxO, at the `StakingScript`
  address, holding a staking position token, whose datum owner is
  `owner_pkh`. Its datum is constructor 1 holding constructor 0 of
  `[owner, locked amounts, constructor 0 of [snapshot ADA]]`. When the user
  has several positions, ask which one.
- `reward_lovelace`: `floor((snapshot_ada − position snapshot ADA) × staked
  INDY ÷ 10^12)`, with the staked INDY the position UTxO's INDY quantity.
  Show it to the user.
- `position_locked`: the position's locked amounts, which must be empty:
  pass an empty list. When the position's datum lists any lock, stop and say
  this interface cannot change a vote-locked position.

### `withdraw_staking`

- `User`, `owner_pkh`: as above. The wallet needs no INDY; the fee and the
  change's minimum ADA come from its ADA less what the reward covers.
- `indy_asset_name`: the deployment's INDY token name, as in
  `adjust_staking`.
- `withdraw_amount`: the INDY to take out, in base units, greater than zero
  and less than the position's staked INDY. When the user wants all of it,
  use `unstake` instead.
- `manager_utxo`, `old_total_stake`, `snapshot_ada`, `position_utxo`,
  `reward_lovelace`, `position_locked`: as in `adjust_staking`, including the
  stop on a vote-locked position.

### `unstake`

- `User`, `owner_pkh`: as above. The wallet needs a few ADA for the fee.
- `manager_utxo`, `old_total_stake`, `snapshot_ada`, `position_utxo`: as in
  `adjust_staking`.
- `unstake_amount`: the position's staked INDY, exactly the INDY quantity in
  `position_utxo`.
- `reward_lovelace`: `floor((snapshot_ada − position snapshot ADA) ×
  unstake_amount ÷ 10^12)`. Show it to the user.

The position token is burned and the user receives the position's INDY, its
ADA and the reward.

### `adjust_cdp_mint`

#### The CDP and its references

Every CDP transaction starts from the same reads (dependency `cdp-state`):

- `cdp_utxo`: the user's CDP UTxO, at the CDP script's payment credential,
  holding the CDP token, whose datum owner is `owner_pkh`. Its datum is
  constructor 0 holding constructor 0 of `[owner, iAsset name, collateral
  asset, debt, interest]`. When the user has several CDPs, ask which one, by
  iAsset and amounts.
- The collateral asset in that datum must be ADA (an empty policy and an
  empty name); otherwise stop, as Before you start says.
- `iasset_name`: the iAsset name in that datum, in hex, for example
  `69555344` for iUSD.
- `CdpUserAddr`: the address of `cdp_utxo` itself. Copy it from the UTxO;
  never build it.
- `collector_utxo`: one current UTxO at the `InterestCollectorScript`
  address. Use a plain one, not the UTxO holding the interest admin token,
  which the collector refuses to spend.
- `iasset_config_utxo`, `iasset_state_utxo` (also `collateral_asset_utxo`)
  and `interest_oracle_utxo`: the current reference UTxOs carrying this
  iAsset's configuration, its collateral-asset state and its interest
  oracle. The protocol's README names how to find them.

The settlement values come from Indigo's interest computation for this CDP
at this time (dependency `interest-settlement`):

- `timestamp_ms`: the settlement time, the current time in POSIX
  milliseconds. In `adjust_cdp_mint`, `adjust_cdp_burn` and `close_cdp` the
  transaction is valid from the chain tip at preparation for 600 slots, and
  the time must fall inside that window, so it must not be earlier than the
  tip when you prepare; `withdraw_cdp` and `borrow_cdp` set their own window
  from the price update.
- `accumulator`: the interest accumulator at `timestamp_ms`.
- `interest_fee`: the iAsset interest the CDP accrued since its datum's
  interest snapshot, minted to the Interest Collection validator.

Never approximate these three: the validator recomputes them and rejects
the transaction when they differ.

Obtain the settlement values last: after the user has agreed their own
amount and after every other read, immediately before preparing. Then check
the bounds below, compute the amounts that depend on them and prepare at
once, without waiting on the user in between. When the user changes the
amount, or anything else delays preparation, obtain them again; never
prepare with settlement values from before a pause, since the chain tip
moves past them and the transaction is then rejected.

The transaction builder cannot mint or burn an amount of zero. When
`interest_fee` is `0` (a CDP with no debt, or one settled moments ago),
`adjust_cdp_mint` and `withdraw_cdp`, which mint only the interest, cannot
be built now. Stop and say so. A CDP with debt can try again once interest
has accrued; a CDP with no debt never accrues any, so through this
interface it can only take a borrow (`borrow_cdp`). Either way, Indigo's
app can make the change.

#### Arguments

- `User`, `owner_pkh`: as above. The wallet must hold `collateral_change`
  lovelace plus the fee, besides the collateral.
- `collateral_change`: the ADA to deposit, in lovelace, greater than zero.
  Ask the user.
- `interest_fee` must be greater than zero; when it is `0`, stop, as above.
- `minted_change`: `0`. `mint_to_user`: `0`.
- `new_collateral`: the lovelace in `cdp_utxo` plus `collateral_change`.
- `new_minted_total`: the datum's debt plus `interest_fee`.
- `price_oracle_idx`: the `OracleVoid` variant, constructor 2 with no
  fields.

### `adjust_cdp_burn`

Read the CDP, its references and the settlement values as in
`adjust_cdp_mint`.

- `User`, `owner_pkh`: as above. The wallet must hold the repaid iAsset
  (`burn_amount + interest_fee`) and a few ADA for the fee.
- The repay: ask the user how much iAsset to repay, in base units. It must
  exceed `interest_fee` and be less than the debt plus `interest_fee`, so
  some debt stays. To repay everything, use `close_cdp`, which also returns
  the ADA; never repay the whole debt here, since a CDP left with no debt
  can then only take a borrow through this interface: it cannot be closed,
  topped up or withdrawn from here.
- `minted_change`: minus the repay.
- `collateral_change`: `0`.
- `burn_amount`: the repay minus `interest_fee`; the rest of the repay pays
  the interest to the collector.
- `new_minted_total`: the datum's debt plus `minted_change` plus
  `interest_fee`.
- `new_collateral`: the lovelace in `cdp_utxo`, unchanged.
- `price_oracle_idx`: `OracleVoid`, constructor 2 with no fields.

### `close_cdp`

Read the CDP, its references and the settlement values as in
`adjust_cdp_mint`; this transaction takes no accumulator and no iAsset
configuration.

- `User`, `owner_pkh`: as above. The wallet must hold `burn_amount +
  interest_fee` of the iAsset and a few ADA for the fee.
- `burn_amount`: the whole debt in the CDP's datum. When that debt is `0`,
  stop: the transaction builder cannot burn an amount of zero, so this
  interface cannot close a CDP that has no debt. Say so, and point the user
  to Indigo's app.
- `interest_fee`, `timestamp_ms`: the settlement values.
- `collateral_asset_utxo`, `interest_oracle_utxo`: the collateral-asset state
  and interest oracle reference UTxOs.

The CDP token and the debt are burned, and all the CDP's ADA returns to the
user.

### `withdraw_cdp`

Read the CDP, its references and the settlement values as in
`adjust_cdp_mint`; `collateral_asset_utxo` is the collateral-asset state
UTxO. `timestamp_ms` must fall inside the price update's window below, not
a 600-slot window. `interest_fee` must be greater than zero; when it is `0`,
stop, as `adjust_cdp_mint` says.

- `User`, `owner_pkh`: as above. The wallet needs a few ADA for the fee.
- The withdrawal: ask the user how much ADA to take out, in lovelace. The
  CDP must stay above the iAsset's minimum collateral ratio at the current
  price, or the validator rejects the transaction; Indigo's app shows the
  most that can be withdrawn.
- `collateral_change`: minus the withdrawal.
- `new_collateral`: the lovelace in `cdp_utxo` minus the withdrawal.
- `new_minted_total`: the datum's debt plus `interest_fee`.

The price check takes a fresh Pyth price update (dependency
`pyth-price-update`):

- `pyth_message`: the signed price update message, as bytes.
- `pyth_timestamp_ms`: the update's time in POSIX milliseconds. The
  transaction is valid from 20 seconds before it to 280 seconds after it, so
  prepare it at once and tell the user to sign within that window.
- `feed_price_a`, `feed_price_b`: the price numerator and denominator the
  feed validator derives from that message.
- `FeedValidator`: the reward address of the Pyth feed validator for the
  CDP's iAsset and collateral pair; the collateral-asset state datum names
  its script hash.
- `feed_val_ref`: the reference UTxO carrying that feed validator's script.

Never reuse an older price update, and never compute the price pair
yourself.

### `borrow_cdp`

Read the CDP, its references, the settlement values and the price update as
in `withdraw_cdp`; `timestamp_ms` must fall inside the price update's window.
For both, obtain the price update and the settlement values last, as
`adjust_cdp_mint` says, and prepare at once.
A zero `interest_fee` does not stop a borrow, since it mints the borrowed
iAsset as well.

- `User`, `owner_pkh`: as above. The wallet needs a few ADA for the fee.
- `debt_adjustment`: the iAsset to borrow, in base units, greater than zero.
  Ask the user. The CDP must stay above the iAsset's minimum collateral ratio
  at the current price, or the validator rejects the transaction.
- `treasury_utxo` and `treasury_fee`: one current Treasury UTxO and the
  debt-minting fee for this borrow (dependency `treasury-state`). The user
  receives `debt_adjustment − treasury_fee`; show both.
- `cdp_txhash`, `cdp_idx`: the transaction hash and output index of
  `cdp_utxo`. `treasury_txhash`, `treasury_idx`: those of `treasury_utxo`.
  Split each reference exactly; they must match the UTxOs passed.
- `new_minted_total`: the datum's debt plus `debt_adjustment` plus
  `interest_fee`.
- `new_collateral`: the lovelace in `cdp_utxo`, unchanged.

### `create_sp_account`

Not buildable. A Stability Pool account records snapshot values larger than
the transaction builder can encode, so this transaction cannot be prepared.
Do not prepare it and do not ask for its arguments; say the Stability Pool
is not available through this interface and point the user to Indigo's own
app.

### `adjust_sp_account`

Not buildable, for the same reason as `create_sp_account`. Do not prepare it
and do not ask for its arguments.

### `close_sp_account`

Not buildable, for the same reason as `create_sp_account`. Do not prepare it
and do not ask for its arguments.

## External dependencies

- `wallet-address`: you cannot see the user's wallet. The user copies their
  payment address from the wallet's receive screen. When they cannot give
  it, say: "I can't see your wallet, so I need your payment address on this
  network to prepare this Indigo transaction. You can copy it from your
  wallet's receive screen."
- `payment-key-hash`: decoded from the payment part of the user's address,
  or shown by a wallet that displays key hashes. When it cannot be obtained,
  say: "I need the payment key hash of your address, the key that signs this
  transaction, and I can't derive it reliably from the address. Your wallet
  or an address inspector can show it."
- `staking-state`: read from a chain indexer or explorer for the
  deployment's network: the UTxO at the `StakingScript` address holding the
  staking manager token, and the user's position UTxO there holding a
  staking position token, with their datums. Take the tokens and the address
  from the Deployment section of the protocol's README, which ships with the
  protocol and is also at
  https://github.com/open-tx3/indigo-protocols/tree/v3.0.1/indigo, or ask
  the user for the UTxO references. When the state cannot be read, say: "I
  can't read Indigo's current staking state, so I can't prepare this. Without
  the current Staking Manager and position UTxOs and their datums, the
  transaction would fail or pay the wrong reward."
- `cdp-state`: read from a chain indexer or explorer for the deployment's
  network, finding each UTxO as the CDP subsection of `adjust_cdp_mint`
  describes and the README's Deployment section identifies, or ask the user
  for the UTxO references. When the state cannot be read, say: "I can't read
  your CDP and Indigo's current interest and configuration UTxOs, so I can't
  prepare this. A transaction built from stale or guessed references would
  fail."
- `interest-settlement`: produced by Indigo's own interest computation (its
  app or SDK) for this CDP at the settlement time; ask the user, or a tool
  the consumer offers, for the three values. When they cannot be obtained,
  say: "I can't compute the interest your CDP has accrued exactly, and
  Indigo's validator rejects any estimate, so I can't prepare this CDP
  change. Indigo's app can make it for you."
- `pyth-price-update`: produced by Indigo's own price flow (its app or SDK)
  from Pyth's price service, under about four minutes before preparing (the
  transaction expires 280 seconds after the update); ask the user, or a
  tool the consumer offers, for the message, its time, the price pair and the
  feed validator. When they cannot be obtained, say: "This change needs a
  fresh signed price update from Pyth that I can't obtain, so I can't prepare
  it. Indigo's app can make it for you."
- `treasury-state`: the Treasury UTxO read from a chain indexer at the
  `TreasuryScript` address, and the fee from Indigo's own computation for
  this borrow; ask the user, or a tool the consumer offers. When they cannot
  be obtained, say: "I can't determine the current Treasury UTxO and the
  debt-minting fee for this borrow, so I can't prepare it."

## After preparation

The result is an unsigned transaction, as bytes. A consumer may also show a
summary of its inputs and outputs: addresses, ADA and tokens. Such a
summary shows no datum, so it cannot show a total stake, a debt or an
accumulator. Tell the user what the summary shows, where it shows it:

- for a staking transaction: the Staking Manager spent and returned to the
  same address, with the reward paid out of its ADA; the position created,
  updated or closed, with its INDY and the position token minted or burned;
  and the INDY, the reward and the change the user receives;
- for a CDP transaction: the CDP spent and returned to the same address with
  its new ADA (or its token burned on a close); the iAsset minted or burned;
  the Interest Collection UTxO spent and returned with `interest_fee` more
  iAsset; for a borrow, the Treasury returned with `treasury_fee`; for a
  price-checked change, the two zero-amount withdrawals that run the price
  check;
- the required signer, the collateral, the validity window where there is
  one, and the network fee.

The summary shows what these bytes would do if signed and submitted now. It
does not prove that the scripts accept them, nor that the shared UTxOs are
still unspent when the user signs: another user's transaction can spend the
Staking Manager, the Interest Collection UTxO or the Treasury UTxO first, and
the transaction then fails, so read the state again and rebuild.
`create_staking` has no validity window. The other staking transactions and
the deposit, repay and close transactions are valid for 600 slots after the
tip at preparation; a withdrawal or borrow only until 280 seconds after its
price update. Past the window, rebuild.

For every CDP transaction that takes an `accumulator`, check that the
transaction's bytes carry the exact value Indigo's computation gave you:

- Convert the accumulator to hexadecimal with exact integer arithmetic (a
  code tool if you have one; never by estimate). A value from 2^32 up to
  2^64 is written in the bytes as `1b` followed by that hex padded to 16
  digits. For example, `424028677343797503` is `1b05e273d5dfa7e0ff`; the
  rounded `424028677343797500` would be `1b05e273d5dfa7e0fc`.
- Look for that sequence in the transaction's bytes, in hex. When it is
  absent, the host rounded the value: stop, discard the transaction, and say
  it cannot be prepared exactly through this host. Do not retry with the
  value as a string, and do not let the user sign it.
- When you cannot run the check (you cannot read the bytes, cannot convert
  the value exactly, or the value is outside that range), never say it
  passed. Tell the user plainly that the host may have rounded the
  accumulator, that Indigo's validator then rejects the transaction when it
  is submitted, and that nothing is lost if it is.

Tell the user to check in their wallet, before signing, that it is on the
deployment's network, that the tokens and ADA leaving the wallet are what
they agreed plus the fee, that what they receive (policy ID, token and
amount) matches what you showed, and that the collateral is acceptable.

Say plainly that nothing was signed or submitted: no ADA, INDY or iAsset
moves, and no position or CDP changes, until the user signs and submits in
their wallet.

## Do not

- Do not invent a value: no address, key hash, UTxO, amount, datum field,
  accumulator, interest, fee, price or price message. Ask the user or read it
  from the sources above.
- Do not say a transaction is complete, signed or submitted; you prepared an
  unsigned transaction.
- Do not choose a network silently. When the network is unclear, ask.
- Do not estimate the accumulator, the interest, the debt-minting fee or the
  price pair, and do not reuse a price update past its window.
- Do not prepare `adjust_cdp_mint` or `withdraw_cdp` when `interest_fee` is
  `0`, `close_cdp` on a CDP with no debt, or an `adjust_cdp_burn` that repays
  the whole debt.
- Do not offer a transaction whose bytes lack the exact accumulator you
  passed, and do not say the accumulator was checked when you could not
  check it.
- Do not prepare a CDP change with settlement values obtained before the
  user agreed the amount or before any other pause.
- Do not take datum values from another UTxO, a cache or an earlier read;
  take them from the UTxO you pass.
- Do not compute with floating point, and do not round a reward up.
- Do not prepare `create_sp_account`, `adjust_sp_account` or
  `close_sp_account`, and do not open a new CDP.
- Do not act on a position or CDP whose owner is not the user's payment key
  hash or on a CDP whose collateral is not ADA, and do not prepare
  `adjust_staking` or `withdraw_staking` on a position that holds vote locks.
- Do not ask the user for the deployment's values, and do not replace them.
- Do not ask for a seed phrase, mnemonic or private key, and refuse one if
  offered.
