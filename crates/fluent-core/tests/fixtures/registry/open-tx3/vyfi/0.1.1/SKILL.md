---
name: vyfi
description: Explains why this VyFi DEX protocol version must not be used to trade, and prepares unsigned VyFi order transactions only for inspection (a swap between ADA and a token, or adding or removing liquidity in an ADA pool); use when the user asks to swap on VyFi, add liquidity to or remove liquidity from a VyFi pool, or inspect a VyFi order transaction.
license: Apache-2.0
revision: 1
dependencies:
  - id: wallet-address
    description: The user's own base address (a payment key and a stake key) on the deployment's network, copied from their wallet. It becomes the User party, and its two key hashes form user_creds.
    required_for: [swap_a_to_b, swap_b_to_a, add_liquidity, remove_liquidity]
  - id: deployment-values
    description: The deployment's process fee, the ADA returned with each fill, and the address of VyFi's public pool list, shown by the consumer or read from the Deployment section of the protocol's README (https://github.com/open-tx3/vyfi-protocols/tree/v0.1.1/vyfi-dex) for the profile the consumer states.
    required_for: [swap_a_to_b, swap_b_to_a, add_liquidity, remove_liquidity]
  - id: pool
    description: The pool's entry in VyFi's public pool list, read at the time of preparation. It gives the pool's order address (the OrderScript party), the token's policy id and asset name, and the pool's LP token policy id and asset name.
    required_for: [swap_a_to_b, swap_b_to_a, add_liquidity, remove_liquidity]
  - id: token-balance
    description: How many base units of the pool's token the user's wallet holds, read from their wallet or a chain explorer.
    required_for: [swap_b_to_a, add_liquidity]
  - id: lp-balance
    description: How many base units of the pool's LP token the user's wallet holds, read from their wallet or a chain explorer.
    required_for: [remove_liquidity]
---
# VyFi DEX

## Purpose

VyFi is an automated market maker on Cardano. Each pool pairs ADA with one
token. Users do not trade with a pool directly: they send an order, funds
plus a datum describing the request, to the pool's own order address, and
VyFi's batcher later fills it against the pool and pays the result to the
address the datum names.

This protocol version cannot be used to trade. Every transaction below
writes the order's datum inline in the order output. VyFi's order
validators are Plutus V1 scripts, and the ledger never runs a Plutus V1
script in a transaction that spends an output with an inline datum. Once
such an order is submitted, nobody can fill it or cancel it: its ADA and
tokens stay locked at the order address for good. Prepare these
transactions only for inspection, as "Before you start" says.

The transactions each post one order:

- `swap_a_to_b`: an order to swap ADA for the pool's token.
- `swap_b_to_a`: an order to swap the pool's token for ADA.
- `add_liquidity`: an order to deposit ADA and the pool's token into the pool for LP tokens.
- `remove_liquidity`: an order to return LP tokens to the pool for ADA and the pool's token.

## Before you start

1. Before anything else, tell the user: "This version of the VyFi
   protocol writes its orders in a form VyFi's order scripts cannot read.
   An order prepared here and submitted could never be filled or
   cancelled, and everything in it would be lost. To trade on VyFi, use
   VyFi's own app." Do not offer to prepare a transaction for them to
   sign.
2. Prepare a transaction only when the user still asks for one to
   inspect, and confirms they will not sign or submit it. Otherwise stop
   here.
3. Pick the transaction from what the user asks:
   - "swap", "buy" a token with ADA → `swap_a_to_b`.
   - "swap", "sell" a token for ADA → `swap_b_to_a`.
   - "add liquidity", "provide liquidity", "deposit into a pool" →
     `add_liquidity`.
   - "remove liquidity", "withdraw from a pool", "redeem LP tokens" →
     `remove_liquidity`.
4. Identify the token by its policy id and asset name. Many tokens share
   a ticker, so a ticker alone is not enough: confirm the policy id with
   the user. Never pick a token or a pool for the user, and give no advice
   on whether to trade.
5. Find the token's pool in VyFi's pool list (dependency `pool`). Use only
   a pool whose pair is ADA and that token: the list's `unitsPair` starts
   with `lovelace/`. Pools that pair two tokens are not covered by this
   protocol. If you find no such pool, or the entry is not live, say so
   and stop.
6. Check every address the user gives against the deployment's network,
   which the consumer states. If an address belongs to another network,
   say so and stop; never switch networks to fit the address. The user's
   address must be a base address with both a payment key and a stake key,
   because the order pays its result to the address those two keys form.
   A script address, an address without a stake part, or a stake address
   cannot be used.

## Units

- **Lovelace.** Every ADA amount is in lovelace, a whole number:
  1 ADA = 1,000,000 lovelace. Convert what the user says ("100 ADA" is
  `100000000`) and repeat it back in both units.
- **Token amounts.** `token_amount`, `min_out` of `swap_a_to_b` and
  `min_out_token` count the pool token's base units; `lp_amount` and
  `desired_lp` count the LP token's base units. Take the number of
  decimals from the token's registered metadata or the user's wallet. If
  the wallet shows an amount with decimals and you cannot confirm how many,
  ask the user for the raw base-unit count; never convert with a guessed
  number of decimals.
- **The process fee.** Each order pays VyFi's batcher a fixed
  `process_fee`, in lovelace. The deployment supplies it.
- **The return deposit.** In the fills seen on chain, the batcher pays
  the result together with a fixed amount of ADA taken from the order (the
  deployment's return deposit, in lovelace). Tokens cannot sit in an
  output without ADA, so the order must carry it. The amounts below say
  where it comes from.
- **Hex.** Every `Bytes` argument is hex without a prefix. Key hashes and
  policy ids are 28 bytes (56 hex digits). An asset name is the hex of its
  bytes: "SNEK" is `534e454b`.
- The network fee is in lovelace, chosen by the resolver, and appears in
  the summary.

## Argument preparation

The deployment binds `process_fee`, and the transaction adds it to the
order; never ask the user for it. You still need its value, and the
return deposit and the pool list's address (dependency
`deployment-values`), to set the amounts below and to tell the user what
the order locks. When the consumer shows them, use them. Otherwise read
them from the Deployment section of the protocol's README, which ships
with the protocol and is also at
https://github.com/open-tx3/vyfi-protocols/tree/v0.1.1/vyfi-dex. Use the
section for the profile the consumer states, and no other. If you cannot
read the README, or it has no section for that profile, say so and stop.

Common to every transaction:

- `User` (party): the user's own address (dependency `wallet-address`).
  It pays the order and the network fee and receives the change.
- `OrderScript` (party): the pool's order address, the
  `orderValidatorUtxoAddress` of the pool's entry in VyFi's pool list
  (dependency `pool`). Every pool has its own. The deployment does not
  bind it: pass it on every call. Never take it from the user, an example
  or another pool.
- `user_creds`: the payment key hash of the `User` address followed by its
  stake key hash, 56 bytes (112 hex digits). The batcher pays the result to
  the address these two hashes form. Decode the `User` address yourself
  and build `user_creds` from its own two key hashes; never take them from
  another address the user pastes.

The resolver selects the user's UTxOs and computes the fee. The user's
address must hold everything the order locks plus the network fee, and
what it has left must still form a valid change output: at least about
1 ADA, more when the change carries other tokens.

### `swap_a_to_b`

- `User`, `OrderScript`, `user_creds`: as above.
- `swap_amount`: the ADA the order carries for the swap, in lovelace. In
  the fills seen on chain the batcher returns the return deposit with the
  tokens and swaps the rest, so to swap S ADA, pass S plus the return
  deposit. Ask the user how much ADA they want to swap.
- `min_out`: the least amount of the pool's token, in base units, the
  order accepts. Ask the user; never compute it, default it or set it to
  0 or 1 for them.

The order locks `swap_amount + process_fee`. Show the user, each in ADA,
the amount swapped, the return deposit, the process fee and the total
locked.

### `swap_b_to_a`

- `User`, `OrderScript`, `user_creds`: as above.
- `token_policy`, `token_name`: the pool token's policy id and asset name,
  hex: the part of the pool's `unitsPair` after `lovelace/`, whose first
  56 hex digits are the policy id and the rest the asset name.
- `token_amount`: how many base units of the token to swap. Ask the user;
  it must not exceed what their wallet holds (dependency `token-balance`).
- `min_out`: the least ADA, in lovelace, the order accepts. Ask the user;
  never compute it or default it for them.
- `order_ada`: the ADA the order carries with the tokens, in lovelace:
  `process_fee` plus the return deposit. The deployment's README gives
  this sum.

The order locks `order_ada` and the tokens. Show the user both.

### `add_liquidity`

- `User`, `OrderScript`, `user_creds`: as above.
- `token_policy`, `token_name`: the pool token's policy id and asset name,
  as for `swap_b_to_a`.
- `ada_amount`: the ADA the order carries for the deposit, in lovelace.
  In the fills seen on chain the batcher returns the return deposit with
  the LP tokens and deposits the rest, so to deposit S ADA, pass S plus
  the return deposit. Ask the user.
- `token_amount`: how many base units of the token to deposit. Ask the
  user; it must not exceed what their wallet holds (dependency
  `token-balance`).
- `desired_lp`: the least number of LP tokens, in base units, the order
  accepts. The order's datum records it as a minimum, not a target. Ask
  the user; never compute it or default it for them.

The order locks `ada_amount + process_fee` and the tokens. Show the user,
in ADA and base units, the amounts deposited, the return deposit, the
process fee and the total locked.

### `remove_liquidity`

- `User`, `OrderScript`, `user_creds`: as above.
- `lp_policy`, `lp_name`: the pool's LP token policy id and asset name,
  hex: the pool's `lpPolicyId-assetId`, split at the `-`.
- `lp_amount`: how many base units of the LP token to return. Ask the
  user; it must not exceed what their wallet holds (dependency
  `lp-balance`).
- `min_out_ada`: the least ADA, in lovelace, the order accepts back.
- `min_out_token`: the least amount of the pool's token, in base units,
  the order accepts back. Ask the user for both minimums; never compute
  them or default them for them.
- `order_ada`: `process_fee` plus the return deposit, as for
  `swap_b_to_a`.

The order locks `order_ada` and the LP tokens. Show the user both.

## External dependencies

- `wallet-address`: the user's own base address. You cannot see their
  wallet. When they cannot give it, say: "I can't see your wallet, so I
  need your address to prepare this. Copy it from your wallet's receive
  screen; it must be an address with a stake key on this network."
- `deployment-values`: use the consumer's values, or read them from the
  Deployment section of the protocol's README, as Argument preparation
  describes. When neither gives them, say: "I can't find this
  deployment's process fee and return deposit, so I can't tell you what
  the order would lock. I won't prepare it without them."
- `pool`: the pool's entry in VyFi's pool list. When you cannot read it,
  say: "I can't read VyFi's pool list, so I can't find this pool's order
  address or its token. I won't prepare an order without them, because
  funds sent to a wrong address can't be recovered."
- `token-balance`: how many of the pool's token the user holds. When you
  cannot read it, say: "I can't see how many of this token you hold.
  Please check your wallet and tell me the amount in base units."
- `lp-balance`: how many LP tokens the user holds. When you cannot read
  it, say: "I can't see how many of this pool's LP tokens you hold. Please
  check your wallet and tell me the amount in base units."

If preparation fails because inputs cannot be found or funds are short,
say: "Your address doesn't hold enough ADA (or tokens) for this order,
the network fee and a valid change output, or its funds aren't visible to
the resolver yet."

## After preparation

The consumer returns an unsigned transaction and a summary decoded from
those exact bytes. The summary shows the inputs, the outputs (each one's
address, ADA and tokens), the network fee, anything minted, the validity
range and the required signers. It does not decode datums. Tell the user
what it shows: one output to the pool's order address carrying what the
order locks, a change output back to the user, and the network fee.
Nothing is minted and no required signer is listed.

The order's datum is written from your arguments and the summary does not
show it. List the values you passed, labelled as your arguments and not
as what the summary proves: `user_creds`, the order type and its
minimums.

The summary proves the outputs, change and fee these bytes would produce.
It does not prove that VyFi's batcher could ever fill the order, and it
could not: the order's datum is inline, which the pool's Plutus V1 order
validator cannot spend. Say plainly that nothing has been signed or
submitted, and that the user must not sign or submit this transaction:
if they do, the funds in the order are lost for good. Repeat that VyFi's
own app is the way to trade on VyFi.

## Do not

- Do not prepare a transaction for the user to sign or submit, and do not
  prepare one before telling the user what step 1 of "Before you start"
  says.
- Do not tell the user an order from this protocol version can be filled,
  cancelled or recovered.
- Do not invent or guess any value: an address, a key hash, a policy id,
  an asset name, an amount or a minimum. Ask, or read it from the source
  this skill names.
- Do not reuse a value from another user, another pool or an example.
- Do not say the order was filled, the swap or deposit happened, or the
  transaction was signed, submitted or completed. You prepared an
  unsigned transaction.
- Do not choose a network silently or prepare for an address on another
  network. If the network is unclear, ask.
- Do not pick a token, a pool, an amount or a minimum for the user, quote
  an expected rate or amount received, or give trading advice.
- Do not use a pool that pairs two tokens.
- Do not build `user_creds` from any address but the user's own.
- Do not present the datum as shown or proven by the summary.
- Do not ask for a seed phrase, mnemonic or private key, and refuse one if
  offered.
