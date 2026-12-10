---
name: bodega-market
description: Prepares unsigned Bodega prediction-market transactions that buy YES or NO positions, submit winning shares for their reward, or open a new market; use when the user wants to bet on or claim from a Bodega market, or an operator wants to create one.
license: Apache-2.0
revision: 1
dependencies:
  - id: wallet-address
    description: The user's own base address (payment key plus stake key) on the deployment's network, copied from their wallet. It becomes the User party, and its two key hashes fill user_pkh and user_stake_key.
    required_for: [buy_position_yes, buy_position_no, submit_reward_yes, submit_reward_no, sell_position_yes, sell_position_no, create_market]
  - id: market-info
    description: The market's project info UTxO (the one holding its PROJECT_INFO_NFT) and its decoded ProjectInfoDatum, read from a chain explorer or the Bodega market page. It gives project_info_ref, the position script hash, the share policy id, the candidate names, the admin fee, the envelope amount, the deadline and the payment asset.
    required_for: [buy_position_yes, buy_position_no, submit_reward_yes, submit_reward_no, sell_position_yes, sell_position_no]
  - id: market-pool-state
    description: The market's prediction UTxO (the one holding its PROJECT_PREDICTION_NFT) and its decoded PredictionDatum (yes_price, no_price, yes_shares, no_shares), read from a chain explorer or the Bodega market page at the time of preparation.
    required_for: [buy_position_yes, buy_position_no, sell_position_yes, sell_position_no]
  - id: share-balance
    description: How many YES or NO share tokens of this market the user's wallet holds, read from their wallet or a chain explorer.
    required_for: [submit_reward_yes, submit_reward_no, sell_position_yes, sell_position_no]
  - id: market-creation-parameters
    description: The complete parameter set for a new market (auth token script and policy id, seed UTxO, market identity outref, position script hash, share policy id, oracle token, redeemer indexes, pool funding and initial prices), produced by the operator's Bodega market tooling.
    required_for: [create_market]
---
# Bodega Market

## Purpose

Bodega is a prediction market on Cardano. Each market asks a yes-or-no
question. Users queue a position at the market's position script with a
datum describing what they want; a licensed batcher later processes the
queue against the market's pool, mints or burns share tokens and pays the
user. A winning share pays 1 ADA, less the market's admin fee, once the
market resolves. Prices follow a
logarithmic market scoring rule (LMSR): the YES and NO prices always add up
to about 1 ADA per share.

The transactions you prepare only queue a request or open a market; the
batcher's fills, refunds and payouts happen later, outside this protocol:

- `buy_position_yes`: queue an order to buy YES shares, paying ADA.
- `buy_position_no`: queue an order to buy NO shares, paying ADA.
- `submit_reward_yes`: lock YES shares so the batcher burns them and pays the reward after resolution.
- `submit_reward_no`: lock NO shares so the batcher burns them and pays the reward after resolution.
- `sell_position_yes`: queue a refund request on YES shares. No sale through it is documented on the protocol's live deployments, and it locks no shares.
- `sell_position_no`: queue a refund request on NO shares. No sale through it is documented on the protocol's live deployments, and it locks no shares.
- `create_market`: open a new market (operator only): mint its two NFTs, lock the BODEGA pledge, fund the pool and pay the open fee.

## Before you start

1. Pick the transaction from what the user asks:
   - "bet on", "buy", "back" an outcome → `buy_position_yes` or
     `buy_position_no`, by the side the user names. Never pick the side
     yourself; if the user names an outcome in words, match it to the
     market's candidate names (YES is the first candidate, NO the second)
     and confirm.
   - "sell", "exit", "cash out before the end": this skill knows no
     documented way to sell shares before the market resolves. Tell the
     user so, and that `sell_position_yes` and `sell_position_no` are not a
     working sale: no sale through them is documented on the protocol's
     live deployments, the transaction locks no shares, and the ADA it locks
     at the position script may not come back. Prepare one only if the
     user, having heard this, still asks for it.
   - "claim", "redeem my winnings" after the market resolved →
     `submit_reward_yes` or `submit_reward_no`, for the side that won.
   - "create a market" → `create_market`, only for an operator who has the
     full parameter set (dependency `market-creation-parameters`).
2. Identify the market. The user names it by its question or its page;
   obtain its project info UTxO and datum (dependency `market-info`). Every
   market has its own position script, share policy and candidate names, so
   never reuse values from another market.
3. Check the market's payment asset. If the datum's payment policy id is not
   empty, the market is paid in a token instead of ADA: say these
   transactions only support ADA-paid markets and stop.
4. Check the market's deadline (POSIX milliseconds in the datum). Buying and
   selling are for markets before their deadline; claiming is for a market
   that has resolved. If the timing does not fit the request, tell the user
   and stop.
5. Check every address the user gives against the deployment's network,
   which the consumer states. If an address belongs to another network, say
   so and stop; never switch networks to fit the address. The user's address
   must be a base address with both a payment key and a stake key: a script
   address, an enterprise address without a stake part, or a stake address
   cannot be used.

## Units

- **Lovelace.** Every ADA amount is in lovelace, a whole number:
  1 ADA = 1,000,000 lovelace. Convert what the user says ("25 ADA" is
  `25000000`) and repeat it back in both units before preparing.
- **Shares.** `buy_amount` and `share_amount` count whole shares. One share
  is one unit of the market's share token; a winning share pays
  1,000,000 lovelace.
- **Prices.** `yes_price`, `no_price` and `unit_price` are lovelace per
  share. Read as a probability, 500,000 is 50%.
- **Admin fee.** The market's admin fee and an order's fee field are in
  basis points of 10,000: `200` is 2%. A buy pays both, as a share of what
  the shares cost: at `200` and `200` the fee is 4% of the cost. A claim
  pays the market's admin fee per share: at `200`, 20,000 lovelace per
  share.
- **Deadlines.** `cm_deadline` and the datum's deadline are POSIX
  milliseconds.
- **Token names and hashes.** Every `Bytes` argument is hex. Candidate names
  are the hex of their text: "B_CC01_YES" is `425f434330315f594553`.
- **BODEGA.** `cm_pledge_amount` is in BODEGA base units. This skill does not
  confirm the token's decimals; take the base-unit amount from the
  operator's parameters and never convert it yourself.
- The network fee is in lovelace, chosen by the resolver, and appears in the
  summary.

## Argument preparation

Common to the six user transactions:

- `User` (party): the user's own address (dependency `wallet-address`). It
  pays, and receives the change.
- `PositionScript` (party): the market's position script address: the
  script address on the deployment's network whose payment credential is
  the datum's `position_script_hash`, with no stake part. Build it from the
  datum, or copy it from the market page and check it carries that hash.
- `user_pkh`: the payment key hash (28 bytes, hex) of the user's address.
- `user_stake_key`: the stake key hash (28 bytes, hex) of the user's
  address. The batcher pays the user back at the address these two hashes
  form, so both must come from the same address as `User`.
- `project_info_ref`: the project info UTxO as `<tx hash>#<index>`
  (dependency `market-info`). The resolver reads the market identity from
  its datum, so you do not pass it.
- `batcher_fee_amount`: the batcher fee in lovelace, 700,000 on the
  markets observed so far; use the market's value when it states another.

The deployment supplies the protocol constants (NFT token names, the BODEGA
policy and token name, the protocol settings and script references, the
batcher policy) and the parties `PredictionScript`, `ProjectInfoScript`,
`ProtocolTreasury` and `Batcher`. Never ask the user for them. The resolver
selects the user's UTxOs, sets the validity window (about ten minutes from
preparation) and computes the fee.

### `buy_position_yes`

- `User`, `PositionScript`, `user_pkh`, `user_stake_key`,
  `project_info_ref`, `batcher_fee_amount`: as above.
- `buy_amount`: how many YES shares to buy. Ask the user. If they give an
  ADA budget instead, compute the share count with them from the price and
  confirm it.
- `admin_fee_percent`: the order's fee field, in basis points. The batcher
  charges it on top of the market's admin fee. Set it to the market's admin
  fee from the datum. A user may have a lower personal fee tier; use it only
  when the user or the market page states it.
- `unit_price`: the average LMSR price per share for this purchase, in
  lovelace. With `b` the datum's `amm_param`, `q_old` the pool's
  `yes_shares`, `q_other` its `no_shares` and `q_new = q_old + buy_amount`:
  `cost = b * ln(e^(q_new/b) + e^(q_other/b)) - b * ln(e^(q_old/b) + e^(q_other/b))`
  in ADA, and `unit_price = round(cost * 1,000,000 / buy_amount)`. For a
  small order it is close to the pool's `yes_price` (dependency
  `market-pool-state`).
- `total_lovelace`: the ADA the position carries, computed by you because
  the protocol cannot multiply. With `fee_bp` the market's admin fee from
  the datum plus the order's `admin_fee_percent`, `cost = buy_amount * unit_price`,
  and `envelope_amount` the datum's envelope amount (2,000,000 on the
  markets observed so far):
  `total_lovelace = floor(cost * (10,000 + fee_bp) / 10,000) + batcher_fee_amount + envelope_amount`.
  The fee is a share of the cost, not a sum per share: at `fee_bp` 400 it
  is 4% of the cost. Show the user the cost, the fee, the batcher fee, the
  envelope and the total, each in ADA. The transaction does not check this
  total; the batcher checks it when it processes the order, and an order
  that does not cover the cost and the fee may stay unfilled at the
  position script, with no documented way for the user to cancel it.

The user's address must hold `total_lovelace` plus the network fee.

### `buy_position_no`

Prepare it exactly as `buy_position_yes`, for NO shares: `buy_amount` is a
number of NO shares, and `unit_price` uses `no_shares` as `q_old` and
`yes_shares` as `q_other`; for a small order it is close to `no_price`.

### `submit_reward_yes`

- `User`, `PositionScript`, `user_pkh`, `user_stake_key`,
  `project_info_ref`, `batcher_fee_amount`: as above.
- `share_policy_id`: the market's share policy id from the datum.
- `candidate_name`: the YES candidate's token name from the datum, hex.
- `share_amount`: how many YES shares to submit. Ask the user; it must not
  exceed what their wallet holds (dependency `share-balance`).
- `envelope_amount`: the datum's envelope amount, in lovelace.

The position carries `envelope_amount + batcher_fee_amount` lovelace and the
shares. Prepare it only after the market resolved for YES. The batcher pays
later: per winning share 1,000,000 lovelace less the market's admin fee
(`admin_fee_percent * 100` lovelace per share), plus the envelope back. In
lovelace, the user receives
`share_amount * (1,000,000 - admin_fee_percent * 100) + envelope_amount`;
the batcher fee is spent.

### `submit_reward_no`

Prepare it exactly as `submit_reward_yes`, with the NO candidate's token
name, for a market that resolved for NO.

### `sell_position_yes`

Prepare it only when the user asks for it after hearing what "Before you
start" says about selling. It queues a refund request whose datum names the
share amount; the transaction does not move any shares, and the protocol
documents no batcher step that acts on it.

- `User`, `PositionScript`, `user_pkh`, `user_stake_key`,
  `project_info_ref`, `batcher_fee_amount`: as above.
- `share_amount`: how many YES shares the request names. Ask the user; it
  must not exceed what their wallet holds (dependency `share-balance`). The
  shares stay in the user's wallet.
- `envelope_amount`: the datum's envelope amount, in lovelace.
- `admin_fee_percent`: as for `buy_position_yes`.
- `unit_price`: the pool's current `yes_price` (dependency
  `market-pool-state`), read at preparation time.

The position carries `envelope_amount + batcher_fee_amount` lovelace and no
shares. Tell the user this ADA may not come back.

### `sell_position_no`

Prepare it exactly as `sell_position_yes`, for NO shares, with the pool's
current `no_price` as `unit_price`.

### `create_market`

Prepare it only for a market operator. Every value comes from the operator's
market creation parameters (dependency `market-creation-parameters`); never
compute, derive or default any of them, and ask for each one that is
missing.

#### Parameters

- `User` (party): the operator's own address (dependency `wallet-address`).
  It pays the pool funding, the open fee and the info UTxO, provides the
  BODEGA pledge, and needs a pure-ADA UTxO for collateral.
- Minting: `cm_authtoken_policy_id`, `cm_authtoken_script` (the script
  bytes, hex), `cm_seed_outref_tx`, `cm_seed_outref_idx`, `cm_info_out_idx`,
  `cm_pred_out_idx`, `cm_settings_ref_idx`, `cm_treasury_out_idx`. The seed
  UTxO must sit at the operator's address and be spent by this
  transaction: the minting policy checks it. The transaction names no input
  for it, so the resolver's selection of the operator's UTxOs must include
  it; confirm the seed is listed among the inputs of the summary.
- Identity and owner: `cm_outref_tx`, `cm_outref_idx`, `cm_owner_pkh`,
  `cm_owner_stake_key`, `cm_project_name` (hex).
- Market configuration: `cm_deadline` (POSIX milliseconds),
  `cm_payment_policy_id` and `cm_payment_token_name` (both empty for ADA),
  `cm_batcher_policy_id`, `cm_position_script_hash`, `cm_share_policy_id`,
  `cm_oracle_policy_id`, `cm_oracle_token_name`, `cm_admin_fee_percent`
  (basis points), `cm_envelope_amount` (lovelace), `cm_amm_param` (the LMSR
  `b`), `cm_candidate_yes_name`, `cm_candidate_no_name` (hex).
- Amounts: `cm_pledge_amount` (BODEGA base units), `cm_open_fee`,
  `cm_prediction_total_lovelace`, `cm_initial_pool`, `cm_info_lovelace`
  (lovelace), `cm_initial_yes_price` and `cm_initial_no_price` (lovelace per
  share, adding up to about 1,000,000).

The deployment supplies the parties `ProjectInfoScript`, `PredictionScript`
and `ProtocolTreasury`, the protocol settings reference and the BODEGA token.

## External dependencies

- `wallet-address`: the user's own base address. You cannot see their
  wallet. When they cannot give it, say: "I can't see your wallet, so I need
  your address to prepare this. Copy it from your wallet's receive screen;
  it must be an address with a stake key on this network."
- `market-info`: the market's project info UTxO and datum. When you cannot
  read it, say: "I need this market's on-chain configuration to prepare the
  order. Please share the market's page or its project info UTxO
  (transaction hash and index) so I can read it."
- `market-pool-state`: the market's current pool datum. When you cannot
  read it, say: "I need the market's current YES and NO prices to price this
  order, and I can't read them. Please share the current prices and share
  counts from the market page."
- `share-balance`: how many shares the user holds. When you cannot read it,
  say: "I can't see how many shares you hold. Please check your wallet and
  tell me how many YES or NO shares of this market you have."
- `market-creation-parameters`: the operator's full parameter set. When it
  is incomplete, say: "Creating a market needs every parameter from your
  Bodega market tooling, and I can't derive them. Please provide the
  missing values: <list>."

If preparation fails because inputs cannot be found or funds are short, say:
"Your address doesn't hold enough ADA (or shares) for this order plus the
network fee, or its funds aren't visible to the resolver yet."

If `create_market` fails while evaluating the minting policy, say: "The
market's minting policy rejected the transaction. The most likely cause is
that the seed UTxO was not spent: check it still sits at your address,
unspent, and that the parameters name it exactly."

## After preparation

The consumer returns an unsigned transaction and a summary decoded from
those exact bytes. Tell the user what it shows:

- For a buy, a sell request or a claim: one output to the market's
  position script carrying the position's lovelace (and, for a claim, the
  shares), with an inline datum recording the market, the user's key
  hashes, the kind of position, the amount, the batcher fee, the order's fee
  field and the unit price (both 0 for a claim); a change output back to
  the user; the market's project info UTxO as a reference input; the
  network fee. Nothing is minted.
- For `create_market`: the two market NFTs minted, the protocol settings
  UTxO as a reference input, the seed UTxO among the inputs, a pure-ADA
  collateral input from the operator's address, the project info output
  with its NFT and the BODEGA pledge, the prediction output with its NFT and
  the pool funding, the open fee to the protocol treasury, and the change.

The summary proves what these bytes would do if signed and submitted now. It
does not prove the batcher will fill the order, at what final price, or that
the market is the one the user meant. Before signing, the user must check
in their wallet that it is on the deployment's network and that the change
returns to their own address, and:

- for a buy, a sell request or a claim, that the destination is the
  market's position script and the ADA amount, shares and fee are what they
  agreed to;
- for `create_market`, that the project info, prediction and treasury
  outputs carry the agreed pledge, pool funding and open fee, and that the
  collateral and the seed are their own UTxOs.

Say plainly that nothing has been signed or submitted. The transaction is
valid for about ten minutes from preparation; if it is not signed and
submitted by then, prepare it again. The user imports the transaction into
a wallet that signs unsigned transactions, reviews it, then signs and
submits it. Until then nothing moves; after it, the order waits for the
batcher.

## Do not

- Do not invent or guess any value: an address, a key hash, a UTxO
  reference, a price, an amount, a token name or a creation parameter. Ask,
  or read it from the source this skill names.
- Do not reuse a value from another market or from an example.
- Do not say the order was filled, the bet was placed, the reward was paid,
  or the transaction was signed, submitted or completed. You prepared an
  unsigned transaction; the user's wallet signs and submits it, and the
  batcher fills it later.
- Do not choose a network silently or prepare for an address on another
  network. If the network is unclear, ask.
- Do not pick a side, a market or an amount for the user, or give betting
  advice.
- Do not prepare these transactions for a market paid in a token other than
  ADA.
- Do not describe `sell_position_yes` or `sell_position_no` as a sale, or
  say the batcher will take or pay for the shares.
- Do not ask for a seed phrase, mnemonic or private key, and refuse one if
  offered.
