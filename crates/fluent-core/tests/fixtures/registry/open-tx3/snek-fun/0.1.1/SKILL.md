---
name: snek-fun
description: Prepares unsigned snek.fun transactions that place an order to buy or sell a launched token on its bonding curve, cancel the user's own unfilled order, or launch a new token; use when the user wants to buy or sell a snek.fun token, get back the funds of an order that was not filled, or launch a token on snek.fun.
license: Apache-2.0
revision: 1
dependencies:
  - id: wallet-address
    description: The user's own base address (a payment key and a stake key) on the deployment's network, copied from their wallet. It becomes the User party, and its two key hashes fill user_pkh and user_stake_key, or creator_pkh and creator_stake_key for a launch.
    required_for: [place_buy_order, place_sell_order, cancel_order, launch_token]
  - id: deployment-values
    description: The deployment's order validator script hash, order_validator_ref, executor_fee, min_order_out_ada, sell_escrow_ada, pool_nft_policy and bonding-curve address, shown by the consumer or read from the Deployment section of the protocol's README (https://github.com/open-tx3/snek-fun-protocols/tree/v0.1.1/snek-fun) for the profile the consumer states.
    required_for: [place_buy_order, place_sell_order, cancel_order, launch_token]
  - id: order-address
    description: The user's order address on the deployment's network, whose payment part is the deployment's order validator script hash and whose stake part is the user's own stake key. Built from those two hashes; for a cancel, the address the order UTxO sits at, checked against them. It becomes the OrderScript party.
    required_for: [place_buy_order, place_sell_order, cancel_order, launch_token]
  - id: token-pool
    description: The token's live bonding-curve pool, read from a chain explorer or the token's snek.fun page at the time of preparation. A UTxO at the deployment's bonding-curve address holding a pool NFT under the deployment's pool_nft_policy, whose datum names the token's policy id and asset name as its base asset.
    required_for: [place_buy_order, place_sell_order]
  - id: token-balance
    description: How many base units of the token the user's own address (the User party) holds, read for that address from a chain explorer or from the user. A wallet's total can include other addresses of the same wallet.
    required_for: [place_sell_order]
  - id: open-order
    description: The user's unfilled order, as the transaction hash and output index of its UTxO at their order address, with its decoded datum, read from a chain explorer or the user's snek.fun order history.
    required_for: [cancel_order]
  - id: current-time
    description: The current time as POSIX milliseconds, read from the consumer, the chain tip or the user.
    required_for: [place_buy_order, place_sell_order]
  - id: launch-parameters
    description: The complete per-launch parameter set (seed UTxO, the parameterised token minting script and its policy id, the pool NFT name, the pool witness key hash, the pool's graduation threshold and every pre-summed ADA and token amount), produced by snek.fun's launch tooling for this exact seed.
    required_for: [launch_token]
---
# snek.fun

## Purpose

snek.fun is a fair-launch token launchpad on Cardano. Every token launched
on it trades on its own bonding-curve pool, where the price rises as tokens
are bought, until the token graduates: its liquidity moves to a DEX and the
pool stops trading. Users do not trade with the pool directly. They lock a
request at their own order address, and snek.fun's batcher (the permitted
executor) later fills it against the pool and pays the result to the user.

The transactions you prepare place, cancel or launch; fills happen later,
outside this protocol:

- `place_buy_order`: lock ADA in an order so the batcher buys a token for the user.
- `place_sell_order`: lock tokens, with a fixed ADA deposit, in an order so the batcher sells them for ADA.
- `cancel_order`: return the user's own unfilled order to their wallet.
- `launch_token`: mint a new token and its metadata NFT, seed its bonding-curve pool, publish its metadata and pay the launch fee.

## Before you start

1. Pick the transaction from what the user asks:
   - "buy", "ape into", "get some" of a token → `place_buy_order`.
   - "sell", "dump", "take profit" on a token → `place_sell_order`.
   - "cancel my order", "my order was not filled", "get my ADA back from
     an order" → `cancel_order`.
   - "launch", "create", "mint" a new token → `launch_token`; read step 6
     first.
2. Identify the token by its policy id and asset name. Many tokens share a
   ticker, so a ticker or a name alone is not enough: confirm the policy id
   with the user. Never pick a token for the user, and give no advice on
   whether to buy or sell.
3. For a buy or a sell, check that the token still trades on its bonding
   curve (dependency `token-pool`). If you find no live pool for it, the
   token has graduated or was not launched here: say so and stop, because
   the batcher will not fill the order.
4. Check every address the user gives against the deployment's network,
   which the consumer states. If an address belongs to another network, say
   so and stop; never switch networks to fit the address. The user's
   address must be a base address with both a payment key and a stake key:
   the order records both and pays the result back to them. A script
   address, an enterprise address without a stake part, or a stake address
   cannot be used.
5. Before preparing a buy or a sell, tell the user that the order sets no
   price limit: they receive whatever the bonding curve gives when the
   batcher fills it, and that can be much less than the price they see now
   if others trade first. Tell them too what the order costs besides the
   trade: a fixed ADA deposit locked with it, of which, in the fills seen
   on chain, part comes back with the result and the batcher keeps the
   rest, and a batcher fee: a percentage of the trade that the batcher
   sets off-chain and the order does not fix (1.3% in recent fills, 1%
   earlier, and it may change). Prepare it only if they accept that.
6. Before preparing `cancel_order` or `launch_token`, tell the user what
   this protocol version cannot do, and prepare one only if they still ask
   for it:
   - `cancel_order` does not list the owner's key as a required signer.
     The cancels of snek.fun orders seen on chain do, so the order
     validator may reject this one when it is submitted. If it is rejected, the user can
     cancel the order in snek.fun's app.
   - `launch_token` mints under two scripts, the new token's and the pool
     NFT's, but carries no collateral input, leaves out the pool NFT's
     script and attaches the token's script under the wrong Plutus
     version. The network will reject it as prepared. Tell the user to
     launch through snek.fun's app.

## Units

- **Lovelace.** Every ADA amount is in lovelace, a whole number:
  1 ADA = 1,000,000 lovelace. Convert what the user says ("69 ADA" is
  `69000000`) and repeat it back in both units before preparing.
- **Token amounts.** `token_amount`, `initial_buy_tokens` and
  `curve_tokens_remaining` count the token's base units. snek.fun's token
  metadata records no decimals, so take the base-unit count from the user's
  wallet or a chain explorer. If the wallet shows the amount with decimals,
  ask the user for the raw base-unit count; never convert with a guessed
  number of decimals.
- **The order's deposit.** A buy order locks a fixed deposit of
  `executor_fee + min_order_out_ada` on top of the ADA it spends; a sell
  order locks `sell_escrow_ada` with its tokens. The deployment supplies
  all three, in lovelace. Their names do not say who gets them: in the
  fills seen on chain, part of the deposit came back to the user with the
  result and the batcher kept the rest, plus a percentage of the trade
  that it sets off-chain and the order does not fix: 1.3% in recent fills,
  1% earlier, and it may change. Never tell the user that either value is
  the batcher's fee or the ADA they get back.
- **Pre-summed amounts.** The protocol cannot add or multiply its own
  values, so you compute the sums it needs:
  `total_escrow_ada = ada_input + executor_fee + min_order_out_ada`. A
  launch takes its ADA and token amounts already summed in its parameters.
- **Time.** `deadline_ms` is POSIX milliseconds (seconds × 1,000).
- **Hex.** Every `Bytes` argument is hex without a prefix. Key hashes,
  script hashes and policy ids are 28 bytes (56 hex digits) and transaction
  hashes 32 bytes (64 hex digits). An asset name is the hex of its text:
  "Dixie" is `4469786965`. `empty_bytes` is always the empty string.
- **UTxO references.** `order_utxo` and `seed_utxo` are written
  `<tx hash>#<output index>`.
- The network fee is in lovelace, chosen by the resolver, and appears in
  the summary.

## Argument preparation

The deployment binds the order validator reference (`order_validator_ref`),
the order constants (`executor_fee`, `min_order_out_ada`,
`sell_escrow_ada`, `permitted_executor`), the curve and launch constants,
and the parties `BondingCurveScript`, `MetadataScript` and `FeeAddress`,
and the transaction fills them in; never ask the user for them. You still
need some of their values (dependency `deployment-values`): the order
validator's script hash to build and check the order address,
`pool_nft_policy` and the bonding-curve address to find the token's pool,
and the three deposit values to compute `total_escrow_ada` and tell the
user what the order locks. When the consumer shows them, use them.
Otherwise read them from the Deployment section of the protocol's README,
which ships with the protocol and is also at
https://github.com/open-tx3/snek-fun-protocols/tree/v0.1.1/snek-fun. Use
the section for the profile the consumer states, and no other. If you
cannot read the README, or it has no section for that profile, say so and
stop.

Common to every transaction:

- `User` (party): the user's own address (dependency `wallet-address`).
  It pays the transaction and receives the change.
- `OrderScript` (party): the user's order address (dependency
  `order-address`): a base address on the deployment's network whose
  payment part is the order validator's script hash and whose stake part
  is the stake key hash of `User`. Build it from those two hashes, or check
  every part of one you are given against them: ADA sent to an address
  with another payment part is out of reach of the batcher and of
  `cancel_order`. Each transaction below says how it uses it.

Common to `place_buy_order` and `place_sell_order`:

- `user_pkh`: the payment key hash of the `User` address, hex.
- `user_stake_key`: the stake key hash of the `User` address, hex. The
  order records both hashes as its owner, and the batcher pays the result
  to the address they form. Decode the `User` address yourself and check
  that both values are its own key hashes before preparing; never take
  them from another address the user pastes. If they differ, say so and
  stop.
- `token_policy`, `token_name`: the token's policy id and asset name, hex,
  as the pool's datum names them (dependency `token-pool`).
- `empty_bytes`: the empty string. It encodes ADA's asset id in the order.
- `deadline_ms`: the current time (dependency `current-time`) plus
  300,000 (five minutes). The order's datum calls this field a deadline,
  but the orders snek.fun's own app places carry a time within minutes of
  their placement, and the batcher has filled orders after that time
  passed. Do not present it to the user as an expiry or a protection.
- `OrderScript`: the order's destination.

The resolver selects the user's UTxOs and computes the fee.

### `place_buy_order`

- `User`, `OrderScript`, `user_pkh`, `user_stake_key`, `token_policy`,
  `token_name`, `empty_bytes`, `deadline_ms`: as above.
- `ada_input`: the lovelace the batcher spends buying the token. Ask the
  user how much ADA they want to spend; it must be more than zero, since
  an order that spends nothing still locks the deposit.
- `total_escrow_ada`: `ada_input + executor_fee + min_order_out_ada`, the
  ADA the order locks. For example, with a deposit of 2,600,000 lovelace,
  spending 69 ADA locks 71,600,000 lovelace. Show the user, each in ADA,
  the amount spent, the fixed deposit and the total locked, and repeat
  that the batcher keeps part of the deposit and takes a percentage of the
  amount spent (1.3% in recent fills; it may change).

The user's address must hold `total_escrow_ada` and the network fee, and
what it has left must still form a valid change output: at least about
1 ADA, more when the change carries other tokens. You cannot see its
balance, so you learn that it falls short only when preparation fails.
Then tell the user their address does not hold enough ADA for this
amount, the deposit, the network fee and a valid change output, or its
funds are not yet visible to the resolver, and ask them to spend less
(still more than zero) or add ADA to this address. State no figure for
what is missing. Repeat the new amount and its breakdown back, and
prepare only once they accept it.

### `place_sell_order`

- `User`, `OrderScript`, `user_pkh`, `user_stake_key`, `token_policy`,
  `token_name`, `empty_bytes`, `deadline_ms`: as above.
- `token_amount`: how many base units of the token to sell. Ask the user;
  it must be more than zero and must not exceed what the `User` address
  holds (dependency `token-balance`). A wallet that spreads its funds
  across several addresses can show a larger total than that address
  holds.

The order locks `token_amount` of the token and the deployment's
`sell_escrow_ada`, the sell order's fixed deposit; you do not pass it.
Show the user both, and that the batcher takes a percentage of the ADA
the sale gives (1.3% in recent fills; it may change). The user's address
must hold the tokens, `sell_escrow_ada` and the network fee, with enough
left for a valid change output as for a buy. If preparation fails for
lack of funds, tell the user this address may hold fewer than
`token_amount` of the token or too little ADA, or its funds are not yet
visible to the resolver. Ask them to sell fewer tokens or move the
tokens to this address if the tokens may be short, and to add ADA to
this address if the ADA may be short. State no figure for what is
missing. Repeat a new amount back, and prepare only once they accept it.

### `cancel_order`

- `order_utxo`: the order's UTxO as `<tx hash>#<index>` (dependency
  `open-order`). Check it is still unspent and that its datum's owner key
  hash (the last field, and the payment key in the owner address) is the
  payment key hash of the user's address. If any check fails, say so and
  stop: an order that was filled is gone, and only its owner can cancel
  it.
- `OrderScript` (party): the address the order UTxO sits at. It must be
  the user's order address: check that its payment part is the order
  validator's script hash and its stake part the user's stake key hash. If
  not, say so and stop. The transaction does not pay to it, but the
  consumer requires it.
- `User` (party): the order owner's own address (dependency
  `wallet-address`). It receives the refund and the change, pays the fee,
  and must hold a separate UTxO with only ADA for collateral.

The deployment supplies the order validator's reference script through
`order_validator_ref`.

### `launch_token`

Prepare it only when the user asks after hearing step 6 of "Before you
start". Every value comes from the launch parameters (dependency
`launch-parameters`); never compute, derive or default any of them, and
ask for each one that is missing. The token's minting script is
parameterised by the seed UTxO, so every value below belongs to exactly one
seed.

#### Identity and minting

- `User` (party): the creator's own address (dependency `wallet-address`).
  It pays the launch, holds the seed and receives the creator's tokens and
  the change.
- `OrderScript` (party): the creator's order address, built as above from
  the order validator's script hash and `creator_stake_key`. The
  transaction does not use it, but the consumer requires it.
- `seed_utxo`: the seed UTxO at the creator's address, as
  `<tx hash>#<index>`. The transaction spends it.
- `seed_tx`, `seed_idx`: the same seed's transaction hash and output index.
- `token_policy`: the policy id of the token minting script applied to the
  seed.
- `token_script`: that applied script, CBOR in hex.
- `token_name`: the new token's asset name, hex.
- `metadata_nft_name`: the asset name of its metadata NFT under the same
  policy, hex.
- `pool_nft_name`: the pool NFT's asset name for this seed, hex.

#### Metadata

- `ticker`, `description`, `logo_cid` (the logo's IPFS CID), `twitter`,
  `discord`, `telegram`, `website`: the hex of their text; an unused social
  is the empty string. Ask the user for the text and confirm it.
- `launch_type`: the launch type from the parameters.
- `metadata_version`: the metadata version from the parameters.

#### Pool

- `creator_pkh`, `creator_stake_key`: the payment and stake key hashes of
  the creator's address.
- `pool_witness_pkh`: the pool's witness key hash.
- `ada_cap_thresh_for_pool`: the pool's graduation threshold, in lovelace.

#### Amounts

- `launch_fee_ada`: the launch fee, in lovelace.
- `metadata_min_ada`, `creator_min_ada`: the ADA carried by the metadata
  output and the creator's token output, in lovelace.
- `pool_seed_ada`: the ADA that seeds the pool, in lovelace.
- `initial_buy_tokens`: the tokens the creator receives, in base units.
- `curve_tokens_remaining`: the tokens deposited at the pool, in base
  units. With `initial_buy_tokens` it must add up to the deployment's
  `token_emission`.
- `empty_bytes`: the empty string.

The deployment supplies the pool NFT policy, the curve constants, the
permitted executor, the factory witness and the parties
`BondingCurveScript`, `MetadataScript` and `FeeAddress`.

## External dependencies

- `wallet-address`: the user's own base address. You cannot see their
  wallet. When they cannot give it, say: "I can't see your wallet, so I
  need your address to prepare this. Copy it from your wallet's receive
  screen; it must be an address with a stake key on this network."
- `deployment-values`: use the consumer's values, or read them from the
  Deployment section of the protocol's README, as Argument preparation
  describes. When neither gives them, say: "I can't find this deployment's
  order validator and deposit values, so I can't build your order address
  or tell you what the order locks. I won't prepare it without them,
  because ADA sent to a wrong order address can't be recovered."
- `order-address`: build it from the order validator's script hash and
  the user's stake key hash; for a cancel, take it from the order UTxO and
  check it against them. You need no earlier order. When the order
  validator's script hash is missing, the `deployment-values` sentence
  applies.
- `token-pool`: the token's live pool. When you cannot read it, say: "I
  can't confirm this token still trades on its snek.fun bonding curve.
  Please share the token's snek.fun page or its policy id so I can check
  before preparing an order."
- `token-balance`: how many tokens the user's address holds. When you
  cannot read it, say: "I can't see how many of this token your address
  holds. Please look up this address in a chain explorer and tell me the
  amount in base units; your wallet's total may include other addresses."
- `open-order`: the user's unfilled order. When you cannot read it, say:
  "I need the order you want to cancel. Please share its transaction hash
  and output index from your snek.fun order history or a chain explorer."
- `current-time`: the current time. When you cannot read it, say: "I need
  the current time to fill in the order. Please tell me the current date
  and time with its time zone."
- `launch-parameters`: the full launch parameter set. When it is
  incomplete, say: "Launching a token needs every parameter from snek.fun's
  launch tooling for your chosen seed, and I can't derive them. Please
  provide the missing values: <list>."

If preparation fails because inputs cannot be found or funds are short,
say: "Your address doesn't hold enough ADA (or tokens) for this
transaction, the network fee and a valid change output, or its funds
aren't visible to the resolver yet."

## After preparation

The consumer returns an unsigned transaction and a summary decoded from
those exact bytes. The summary shows the inputs, the outputs (each one's
address, ADA and tokens), the network fee, anything minted, the validity
range and the required signers. It does not decode datums, redeemers,
reference inputs or collateral. Tell the user what the summary shows:

- For `place_buy_order`: one output to the user's order address carrying
  `total_escrow_ada`, a change output back to the user, and the network
  fee. Nothing is minted and no signer is required.
- For `place_sell_order`: the same, with the tokens and `sell_escrow_ada`
  in the order output.
- For `cancel_order`: the order UTxO among the inputs, an output refunding
  its whole value to the user's address, the change and the network fee,
  and no required signer (step 6 of "Before you start").
- For `launch_token`: the seed among the inputs, the pool NFT, the token
  supply and the metadata NFT minted, the metadata output, the launch fee,
  the pool output with the pool NFT and the curve's tokens, the creator's
  tokens and the change.

The rest is written from your arguments and the deployment's values, and
the summary does not show it. For a buy or a sell, list the order datum's
values you passed, labelled as your arguments and not as what the summary
proves: the owner's payment and stake key hashes, the input and output
assets, the amount, and the deadline. For a cancel, say that the cancel
redeemer, the order validator's reference script and the collateral are
added from the deployment and the user's address, and are not shown.

The summary proves the outputs, change, fee, mint and required signers
these bytes would produce if signed and submitted now. It does not prove
the batcher will fill the order, at what price, or that the token is the
one the user meant. Before signing, the user must check in their wallet
that it is on the deployment's network and that the change returns to
their own address, and:

- for a buy or a sell, that the order goes to their own order address
  (the order script with their own stake key) and carries the ADA and
  tokens they agreed to; where the wallet shows the order's datum, that
  its owner key hashes are their own;
- for `cancel_order`, that the refund goes to their own address;
- for `launch_token`, that every output carries the agreed amounts.

Say plainly that nothing has been signed or submitted. The user imports the
transaction into a wallet that signs unsigned transactions, reviews it,
then signs and submits it. If the wallet reports an input as already spent,
prepare it again. Until it is submitted nothing moves; after it, an order
waits for the batcher. An order still unfilled after a while can be
cancelled in snek.fun's app, or with `cancel_order` after hearing step 6
of "Before you start".

## Do not

- Do not invent or guess any value: an address, a key hash, a policy id,
  an asset name, a UTxO reference, an amount or a launch parameter. Ask, or
  read it from the source this skill names.
- Do not reuse a value from another user, another token or an example.
- Do not say the order was filled, the tokens were bought or sold, the
  token was launched, or the transaction was signed, submitted or
  completed. You prepared an unsigned transaction; the user's wallet signs
  and submits it, and the batcher fills an order later.
- Do not choose a network silently or prepare for an address on another
  network. If the network is unclear, ask.
- Do not pick a token or an amount for the user, quote an expected price
  or amount received, or give trading advice.
- Do not prepare an order for a token without a live bonding-curve pool.
- Do not build an order address with any stake key but the user's own, or
  with any payment part but the order validator script.
- Do not present `deadline_ms` as an expiry or a protection.
- Do not present the datum, the redeemer, the reference input or the
  collateral as shown or proven by the summary.
- Do not prepare `cancel_order` or `launch_token` without first telling
  the user what step 6 of "Before you start" says.
- Do not ask for a seed phrase, mnemonic or private key, and refuse one if
  offered.
