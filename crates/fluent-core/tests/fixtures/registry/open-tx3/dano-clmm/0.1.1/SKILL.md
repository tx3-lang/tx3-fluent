---
name: dano-clmm
description: Prepares an unsigned swap of ADA for the other token of one Danogo concentrated-liquidity pool with open-tx3/dano-clmm; use when the user wants to swap ADA into a token through a single Danogo CLMM pool.
license: Apache-2.0
revision: 1
dependencies:
  - id: wallet-address
    description: The user's own bech32 payment address on the deployment's network, copied from their wallet. It receives the bought token and the change.
    required_for: [swap_single_pool]
  - id: wallet-utxos
    description: Two UTxOs of the user's wallet, as txhash#index, read from the wallet or a chain explorer — one that pays the swap and a second, ADA-only one of at least 5 ADA for collateral.
    required_for: [swap_single_pool]
  - id: pool-state
    description: The chosen Danogo pool's current UTxO, its address, its datum, its staking script's reward account and that account's balance, and the UTxO carrying the staking script as a reference script, read from the Danogo app, the Danogo CLMM SDK or a chain explorer.
    required_for: [swap_single_pool]
  - id: swap-quote
    description: The exact amount of the pool's token Y that the pool pays for the chosen ADA amount, computed by the Danogo CLMM SDK's calculateSwapOut from the current pool UTxO with the staking reward added to reserve X.
    required_for: [swap_single_pool]
  - id: chain-time
    description: The current slot of the deployment's network and the Danogo epoch at the chosen validity start, as the Danogo CLMM SDK's getEpoch computes it for that network.
    required_for: [swap_single_pool]
---
# Swap ADA through one Danogo CLMM pool

## Purpose

Danogo, run by Dano Finance, offers concentrated-liquidity pools (CLMM) on
Cardano. Each pool holds two tokens, X and Y, and prices swaps on a curve
bounded by two square-root prices. A swap spends the pool UTxO and pays it
back with the new reserves in the same transaction: there is no order and no
batcher step. This protocol covers one swap through one pool whose token X is
ADA, in the X-to-Y direction.

Transactions:

- `swap_single_pool`: pay `amount_in` lovelace into one pool and take exactly
  `amount_out` base units of its token Y, on the pool's first swap of the
  current Danogo epoch.

You prepare an unsigned transaction. Nothing is signed or submitted.

## Before you start

1. Read this skill to the end before preparing `swap_single_pool`.
2. Use `swap_single_pool` only when the user wants to pay ADA and receive the
   other token of one Danogo pool whose token X is ADA. Stop and say this
   protocol cannot do it when the user wants to:
   - sell the token for ADA (the Y-to-X direction);
   - route a swap over several pools;
   - add or remove liquidity;
   - swap through a pool that already swapped in the current Danogo epoch
     (its datum `last_withdraw_epoch` equals the current Danogo epoch).
3. The consumer states which network the deployment is on. Check every
   address the user gives against that network. When an address belongs to
   another network, stop and say so; never switch networks on your own.
   Testnet addresses look alike across testnets, so ask the user to confirm
   the testnet when the address format cannot tell.
4. Ask for a payment address, not a stake address: a stake address cannot
   hold or pay ADA.
5. Agree with the user on the pool before anything else: its token Y (policy
   ID and asset name) and its current pool UTxO. Several pools can trade the
   same pair at different prices.

## Units

- **ADA amounts are lovelace**: 1 ADA = 1,000,000 lovelace. `amount_in` and
  `staking_reward` are lovelace integers. Convert what the user says: "2 ADA"
  is `2000000`, "0.5 ADA" is `500000`. An ADA amount has at most six decimal
  places; when the user gives more, ask which amount they mean.
- **Token Y amounts are base units**: `amount_out` counts the token's
  smallest unit. Display units divide it by 10 to the power of the token's
  decimals. Read the decimals from the token's registered metadata; when they
  are not confirmed, show the base-unit amount and say the display amount is
  unconfirmed.
- Repeat both amounts back in both units before preparing, for example
  "2 ADA (2,000,000 lovelace) for 731,802 base units of the token".
- **The swap fee** is a flat lovelace amount the deployment's protocol
  configuration sets; the user pays it into the pool on top of `amount_in`.
  The network fee is also lovelace, and you do not choose it.
- **Slots and Danogo epochs are not amounts.** `since_slot` and `until_slot`
  are slot numbers of the deployment's network. `current_epoch` is a Danogo
  epoch, a period Danogo counts itself, not a Cardano epoch.
- **Byte arguments are hex**: `pool_index` and `config_index` are one byte
  (two hex digits), and `delta_word` is 32 bytes (64 hex digits).

## Argument preparation

The deployment supplies the pool validator's reference UTxO
(`pool_script_ref`), the protocol configuration UTxO
(`protocol_config_ref`) and the `PoolCheck` party, the pool validator's
reward account. Do not ask the user for them.

### `swap_single_pool`

#### Parties

- `Trader`: the user's own payment address (dependency `wallet-address`). It
  pays the ADA, receives token Y and the change, and is the only signer.
- `Pool`: the address of the chosen pool UTxO (dependency `pool-state`):
  the pool validator together with the pool's own staking script. Take it
  from the pool UTxO; never build it yourself.
- `PoolStaking`: the reward account of the pool's staking script (dependency
  `pool-state`), withdrawn in full into the pool.
- `PoolCheck`: supplied by the deployment.

#### Pool and wallet references

- `pool_ref`: the pool's current UTxO, `txhash#index` (dependency
  `pool-state`). Every swap through the pool spends it, so read it right
  before preparing.
- `staking_ref`: the UTxO carrying the pool's staking script as a reference
  script, `txhash#index` (dependency `pool-state`).
- `trader_utxo`: the user's UTxO that pays (dependency `wallet-utxos`). It
  must hold at least `amount_in`, plus the swap fee, plus the network fee,
  plus the minimum ADA of the change output that receives token Y; ask for
  one with at least 3 ADA more than `amount_in`. The wallet must also hold a
  second, ADA-only UTxO of at least 5 ADA, which the resolver uses as
  collateral.

#### Amounts

- `amount_in`: the ADA the user pays into the pool, in lovelace, excluding
  the swap fee. Ask the user; never pick it.
- `staking_reward`: the current balance of the `PoolStaking` reward account,
  in lovelace (dependency `pool-state`). It is withdrawn in full and belongs
  to the pool, not to the user. Use `0` only when the balance reads zero.
- `amount_out`: the exact token Y output for `amount_in` (dependency
  `swap-quote`), quoted from the current pool UTxO with `staking_reward`
  added to reserve X: pass `staking_ref` to the quote, or it leaves the
  reward out. The pool accepts only this exact amount: one unit more
  or less fails. It is not a minimum. Ask the user for the least they accept,
  and stop when the quote is below it.

#### Time

- `since_slot` and `until_slot`: the validity interval (dependency
  `chain-time`). Start shortly before the current slot and end at most 360
  slots after `since_slot`; the pool rejects a wider interval. The Danogo
  SDK uses two minutes before now to four minutes after.
- `current_epoch`: the Danogo epoch at `since_slot` (dependency
  `chain-time`). It must be greater than the pool datum's
  `last_withdraw_epoch`; when it is equal, stop as Before you start says.

#### Derived bytes

Derive these from the values above; do not ask the user for them.

- `pool_index`: the position, from 0, of `pool_ref` among the transaction's
  inputs (`pool_ref` and `trader_utxo`) sorted by transaction hash, then by
  output index. One byte in hex: `00` or `01`.
- `config_index`: the position, from 0, of `protocol_config_ref` among the
  reference inputs (`pool_script_ref`, `protocol_config_ref` and
  `staking_ref`) sorted the same way. One byte in hex. The deployment
  supplies two of the three references; when you cannot see their values,
  say you cannot derive `config_index` and stop.
- `delta_word`: `amount_in` as a 32-byte big-endian unsigned integer in hex.
  For 1,000,000 lovelace that is 58 zeros followed by `0f4240`.

## External dependencies

- `wallet-address`: you cannot see the user's wallet. The user copies their
  payment address from the wallet's receive screen. When they cannot give
  it, say: "I can't see your wallet, so I need your payment address on this
  network to prepare the swap. You can copy it from your wallet's receive
  screen."
- `wallet-utxos`: the user reads their UTxOs in a wallet that lists them, or
  on a chain explorer for their address. When they cannot give them, say:
  "I need the exact UTxO that will pay for the swap and a second ADA-only
  UTxO of at least 5 ADA for collateral, as transaction hash and output
  index. I can't read your wallet's UTxOs myself."
- `pool-state`: read from the Danogo app, the Danogo CLMM SDK or a chain
  explorer, for the pool the user chose. When it cannot be read, say: "I
  can't read the pool's current state, so I can't prepare this swap. Without
  the pool's current UTxO and its staking reward the pool would reject the
  transaction."
- `swap-quote`: computed with the Danogo CLMM SDK's `calculateSwapOut` from
  the same pool UTxO as `pool_ref`, with `staking_ref` as the pool's
  `stakingOutRef`; without it the SDK quotes as if the staking reward were
  zero, and the pool rejects that amount whenever the reward is not. When it
  cannot be computed, say: "I can't compute the exact amount the pool pays
  out, and the pool accepts only that exact amount, so I won't guess it."
- `chain-time`: the current slot from a chain explorer or the user's wallet,
  and the Danogo epoch from the Danogo CLMM SDK's `getEpoch`. When it cannot
  be obtained, say: "I can't read the current slot and Danogo epoch, so I
  can't set a validity window the pool accepts."

## After preparation

The result is an unsigned transaction and a summary decoded from its bytes.
Tell the user what the summary shows:

- the pool UTxO spent and recreated at the pool address with `amount_in`,
  the swap fee and `staking_reward` more lovelace, `amount_out` less token
  Y, and an updated datum;
- an output to the user carrying `amount_out` token Y and the change;
- a zero withdrawal from the pool validator's reward account and a
  withdrawal of `staking_reward` from the pool's staking account;
- the validity interval and the network fee.

The summary proves what these bytes would do if signed and submitted now. It
does not prove that the pool UTxO is still unspent when the user signs:
another swap through the pool spends it first and the transaction then
fails, so rebuild with fresh pool state and a fresh quote. The validity
window closes at most six minutes after it opens; past it, rebuild.

Tell the user to check in their wallet, before signing, that it is on the
deployment's network, that the ADA paid and the token received (policy ID,
asset name and amount) match what they asked for, and that the fee and
collateral are acceptable.

Say plainly that nothing was signed or submitted: no ADA and no token moves
until the user signs and submits in their wallet.

## Do not

- Do not invent a value: no address, UTxO, amount, quote, slot or epoch.
  Ask the user or read it from the sources above.
- Do not say the swap is complete, signed or submitted; you prepared an
  unsigned transaction.
- Do not choose a network silently. When the network is unclear, ask.
- Do not lower `amount_out` below the quote as a slippage margin; the pool
  rejects anything but the exact output.
- Do not pay the staking reward to the user, and do not leave it out.
- Do not widen the validity interval beyond 360 slots.
- Do not use this protocol to sell token Y, to route over several pools, or
  for a second swap through one pool in the same Danogo epoch.
- Do not ask for a seed phrase, mnemonic or private key, and refuse one if
  offered.
