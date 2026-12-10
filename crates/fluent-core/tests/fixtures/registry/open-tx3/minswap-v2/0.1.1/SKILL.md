---
name: minswap-v2
description: Prepares an unsigned Minswap V2 order that offers an exact amount of ADA for at least a minimum amount of MIN in the ADA/MIN pool with open-tx3/minswap-v2; use when the user wants to swap ADA for MIN on Minswap.
license: Apache-2.0
revision: 1
dependencies:
  - id: wallet-address
    description: The user's own bech32 base address on the deployment's network, copied from their wallet, with a key payment part and a key stake part. It funds the order, receives the change and receives the MIN.
    required_for: [place_exact_in_order]
  - id: deployment-values
    description: The deployment's order validator script hash, maximum batcher fee and order deposit. Use the consumer's values when it shows them; otherwise read them from the Deployment section of the protocol's README (https://github.com/open-tx3/minswap-protocols/tree/v0.1.1/minswap-v2) for the deployment the consumer names, or, when you cannot read it, ask the user to paste that section verbatim. Never accept a script hash the user types or recalls.
    required_for: [place_exact_in_order]
  - id: pool-state
    description: The current ADA and MIN reserves of the Minswap V2 ADA/MIN pool on the deployment's network, and the pool's trading fee for the ADA-to-MIN direction as an integer numerator over 10,000, read from the Minswap app, the Minswap SDK or a chain explorer for that network.
    required_for: [place_exact_in_order]
  - id: swap-quote
    description: The expected MIN output, in base units, for the chosen ADA amount, computed by the Minswap SDK's DexV2Calculation.calculateAmountOut from the current pool state.
    required_for: [place_exact_in_order]
---
# Swap ADA for MIN with a Minswap V2 order

## Purpose

Minswap V2 is a batched decentralized exchange on Cardano. A trader does not
swap against the pool directly: they place an order, a UTxO at the Minswap
order validator that locks the offered ADA with an order datum, and a Minswap
batcher later spends the order together with the pool in a separate
transaction. The batcher pays at least the order's minimum MIN, plus the
unused batcher fee and the deposit, back to the trader. When the pool cannot
meet the minimum, the order stays open until the trader cancels it.

Transactions:

- `place_exact_in_order`: lock exactly `swap_amount` lovelace, plus the
  batcher fee and the deposit, in an order that accepts at least
  `minimum_receive` MIN from the ADA/MIN pool.

You prepare an unsigned transaction that only creates the order. Nothing is
signed or submitted, and the swap itself happens later, if at all.

## Before you start

1. Read this skill to the end before preparing `place_exact_in_order`.
2. Use `place_exact_in_order` only when the user wants to pay a fixed amount
   of ADA and receive MIN through the Minswap V2 ADA/MIN pool. Stop and say
   this protocol cannot do it when the user wants to:
   - sell MIN for ADA, or trade any other pair;
   - receive an exact amount of MIN for a variable amount of ADA;
   - add or remove liquidity, or route through several pools;
   - cancel or change an order already placed (they do that in the Minswap
     app or their wallet, not with this protocol);
   - set an expiry on the order, or let it be killed when it cannot fill.
3. The consumer states which network the deployment is on. Check every
   address the user gives against that network. When an address belongs to
   another network, stop and say so; never switch networks on your own.
   Testnet addresses look alike across testnets, so ask the user to confirm
   the testnet when the address format cannot tell.
4. The user's address must be a base address with a key payment part and a
   key stake part. Stop and say this protocol cannot place the order when the
   user gives a stake (reward) address, an enterprise address without a stake
   part, a pointer address or a script address.
5. Explain once that the order is not the swap: the ADA leaves the wallet
   when the order is placed, and MIN arrives only when a batcher fills it.

## Units

- **ADA amounts are lovelace**: 1 ADA = 1,000,000 lovelace. `swap_amount` is
  a lovelace integer. Convert what the user says: "10 ADA" is `10000000`,
  "2.5 ADA" is `2500000`. An ADA amount has at most six decimal places; when
  the user gives more, ask which amount they mean.
- **MIN amounts are base units**: MIN has 6 decimals, so 1 MIN = 1,000,000
  base units. `minimum_receive` is a base-unit integer: "850 MIN" is
  `850000000`. Round a computed minimum down to a whole base unit, never up.
- **The pool's trading fee is a numerator over 10,000**: 30 is 0.3% and 100
  is 1%. A fee shown as a percentage *p* is the numerator *p* × 100. Pass the
  numerator, never the percentage, to `DexV2Calculation.calculateAmountOut`.
  For ADA to MIN, use the pool's fee for its first asset, ADA (the pool
  datum's fee A numerator).
- **Slippage tolerance is a percentage** the user chooses: 1% reduces the
  expected output by one hundredth.
- Repeat both amounts back in both units before preparing, for example
  "10 ADA (10,000,000 lovelace) for at least 892.879821 MIN (892,879,821 base
  units)".
- **The batcher fee and the deposit** are lovelace amounts the deployment
  supplies (dependency `deployment-values`). The order locks `swap_amount`
  plus both. The deposit always comes back with the fill, and the batcher fee
  comes back in the part the batcher does not use. The network fee is also
  lovelace; you do not choose it, and it is known only once the transaction
  is prepared. Quote the fee the summary shows, not an estimate; for this
  transaction it is typically well under 1 ADA.
- **The funding margin is 2 ADA**: the order is paid from one UTxO, which
  must hold the order's total plus 2 ADA. That covers the network fee and
  leaves roughly 1.5 ADA of change, above the ledger's minimum of about
  1 ADA for an output holding only ADA. Change that also carries tokens
  needs about 0.35 ADA more for each distinct token (each policy and asset
  name) it carries, so a UTxO holding tokens needs a larger margin.
- **The margin is needed but not enough on its own**: the preparing service
  pays the order from one UTxO at the `Trader` address that covers the
  order's total plus the network fee, and the change gets the rest. It
  prefers the UTxO whose ADA is closest to that total, and ranks a UTxO
  carrying tokens behind one holding only ADA near the total. A smaller
  UTxO that just covers the total wins over a larger one, and a UTxO
  carrying tokens may be picked, so the change can fall below the ledger's
  minimum. After preparation checks the change for this.
- **Key hashes are hex**: `trader_pkh` and `trader_stake_key` are 28 bytes
  each, 56 hex digits.

## Argument preparation

The deployment binds the ADA/MIN pool's identity (`lp_policy_id` and
`pool_lp_asset_name`), the maximum batcher fee (`max_batcher_fee`) and the
order deposit (`order_deposit`), and the transaction fills them in; you do
not pass them. It also binds the order validator's script hash
(`order_script_hash`), but the transaction does not use it: it is only the
value you build `OrderScript` from. So you need the value of
`order_script_hash`, and also of `max_batcher_fee` and `order_deposit` to
check funding and to tell the user what the order locks (dependency
`deployment-values`). When the consumer shows them, use them. Otherwise
obtain them, in this order:

1. Read them from the Deployment section of the protocol's README, which
   ships with the protocol and is also at
   https://github.com/open-tx3/minswap-protocols/tree/v0.1.1/minswap-v2.
   Use the section for the deployment the consumer names, and no other.
2. When you cannot read the README yourself, ask the user to open that link
   and paste its Deployment section for the deployment the consumer names,
   verbatim. Take the three values only from that pasted section: not from
   another site, from memory, or from another deployment's section. Never
   accept a bare script hash the user types or recalls.
3. Without the script hash, say you cannot build the order address and
   stop. Without the batcher fee or the deposit you can still prepare the
   order: tell the user the order locks `swap_amount` plus a batcher fee and
   a deposit you could not read. After preparing, take the order output's
   lovelace in the summary as the total, give the user that total plus the
   2 ADA margin as the funding amount, and ask them to confirm the total
   before signing. When preparing reports insufficient funds in this case,
   say you cannot tell how much ADA the order needs, and stop.

Repeat the script hash back to the user in full, with the link it came from,
and warn that a wrong hash sends the ADA where it may never be recovered.

### `place_exact_in_order`

#### Parties

- `Trader`: the user's own base address (dependency `wallet-address`). It
  funds the order, signs, receives the change, and is the order's canceller,
  success receiver and refund receiver.
- `OrderScript`: the user's order address. Build it as a base address on the
  deployment's network whose payment part is a script credential with the
  script hash `order_script_hash`, never a key hash with the same bytes,
  and whose stake part is the key hash
  `trader_stake_key`; the Minswap SDK builds the same address for the same
  user. The transaction does not derive or check it. A wrong payment part
  sends the ADA to another address, possibly beyond recovery; a wrong stake
  part gives the staking rewards on the locked ADA to someone else. Obtain
  `order_script_hash` as described above; when you cannot, say you cannot
  build the order address and stop.

#### Key hashes

Derive both from the `Trader` address; do not ask the user for them.

- `trader_pkh`: the payment part of the `Trader` address, the user's payment
  key hash.
- `trader_stake_key`: the stake part of the `Trader` address, the user's
  stake key hash. It is the same hash as the stake part of `OrderScript`.

#### Amounts

- `swap_amount`: the ADA the user offers, in lovelace, excluding the batcher
  fee and the deposit. Ask the user; never pick it. Tell them before
  preparing that the order locks `swap_amount` plus `max_batcher_fee` plus
  `order_deposit`, stating that total in ADA. The order is funded from a
  single UTxO at the `Trader` address: one UTxO there must hold at least
  that total plus the 2 ADA funding margin (Units). Tell the user that
  amount in ADA. A wallet whose balance suffices can still fail when its
  ADA is split across several UTxOs or addresses.
- `minimum_receive`: the least MIN the user accepts, in base units. Get the
  expected output for `swap_amount` (dependency `swap-quote`) from the
  current pool state (dependency `pool-state`), ask the user for their
  slippage tolerance as a percentage, and take the expected output reduced by
  that percentage, rounded down. Never pick the tolerance yourself. Repeat
  the expected output, the tolerance and the minimum together, in both
  units. When the tolerance is above 5%, ask the user to confirm it once
  more: "50" may mean 0.5%. A minimum above what the pool can pay leaves the
  order open, unfilled; a minimum far below it lets the order fill at a poor
  price.

When preparing reports insufficient funds, the result does not show how much
the address holds: ask the user how much ADA their wallet can spend. The
consolidating payment below can draw on every address of the wallet. When
that balance covers the funding amount (the total plus the 2 ADA margin)
with a little to spare for that payment's own fee, say: "This order must be
paid from a single UTxO at the address you gave me. Send <funding amount>
ADA in one payment, on this network, to the exact address you gave me,
<Trader address>, then ask me to prepare the order again."
Otherwise say: "Your wallet does not hold enough ADA for this order. It needs
<funding amount> ADA in a single payment to the address you gave me."

## External dependencies

- `wallet-address`: you cannot see the user's wallet. The user copies their
  base address from the wallet's receive screen. When they cannot give it,
  say: "I can't see your wallet, so I need your address on this network to
  prepare the order. You can copy it from your wallet's receive screen."
- `deployment-values`: use the consumer's values when it shows them;
  otherwise read them from the Deployment section of the protocol's README
  for the deployment the consumer names; otherwise ask the user to paste that
  section verbatim from the tagged link, as Argument preparation describes.
  Never take a bare script hash from the user. When none of these gives the
  script hash, say: "I can't find this deployment's order validator script
  hash, so I can't build your order address. Without it the ADA could go to
  an address you cannot recover it from."
- `pool-state`: read the current reserves and the ADA-to-MIN trading fee of
  the Minswap V2 ADA/MIN pool on the deployment's network, from the Minswap
  app, the Minswap SDK or a chain explorer for that network, never from
  another network's pool. Convert the fee to a numerator over 10,000 as
  Units describes. When they cannot be read, say: "I can't read the pool's
  current reserves, so I can't work out a minimum MIN amount that protects
  you. Tell me the least MIN you accept for this ADA, or let's stop here."
- `swap-quote`: compute it with the Minswap SDK's
  `DexV2Calculation.calculateAmountOut`, with the ADA reserve as
  `reserveIn`, the MIN reserve as `reserveOut`, `swap_amount` as `amountIn`
  and the fee numerator as `tradingFeeNumerator`. When it cannot be
  computed, say: "I can't compute the expected MIN for this amount, so I
  won't guess a minimum. Tell me the least MIN you accept, or let's stop
  here." Use a minimum the user states only after repeating it back in both
  units.

## After preparation

The result is an unsigned transaction and a summary decoded from its bytes.
Tell the user what the summary proves:

- an output to the user's order address holding exactly `swap_amount` plus
  `max_batcher_fee` plus `order_deposit` lovelace and no other asset;
- an output returning the change to the user;
- the network fee. No script runs in this transaction.

When you told the user a total and the order output's lovelace differs
from it, the deployment's batcher fee and deposit differ from the values you
obtained. Tell the user that the summary's amount is what the order locks.
The script hash came from the same source as those values, so it may not be
this deployment's either: tell the user not to sign, obtain all three
values again from the consumer or the README at the tagged link for the
deployment the consumer names, and prepare again. When they still differ,
stop.

Check the change output against its minimum: about 1 ADA, plus about
0.35 ADA for each distinct token (each policy and asset name) it carries.
For example, change carrying three tokens needs about 2.05 ADA. Below its
minimum the network rejects the transaction, so tell the user not to sign,
and give the shortfall (that minimum less the change) in ADA. Then offer
what helps:

- **Change holding only ADA.** The preparing service would pick the same
  UTxO again, and a new payment of the funding amount does not help,
  because that larger UTxO is farther from the order's total. Offer to
  lower `swap_amount` by the shortfall rounded up to a whole ADA: the UTxO
  picked before still covers the lower total and now leaves that much more
  change.
- **Change carrying tokens.** Offer both remedies and let the user choose.
  One is a single payment holding only ADA, of the funding amount (the
  total plus the 2 ADA margin), on this network, to the exact `Trader`
  address, after which you prepare again: the service ranks that UTxO
  ahead of one carrying tokens, and its change holds only ADA. The other is
  to lower `swap_amount` by the shortfall rounded up to a whole ADA.

Never offer a lower `swap_amount` of zero or less. When lowering would
bring it there and no other remedy applies, say this address cannot fund
the order as its UTxOs stand, and stop. When the user lowers the amount,
ask them to confirm it, get a new quote and minimum for it with the same
tolerance, repeat them back, and prepare again. A different UTxO may now
cover the total and be picked instead, so check the change again after
every preparation. When the user wants none of the remedies offered, stop.

The order datum is written from the arguments you passed and from values
the deployment supplies. Unless the summary shows it decoded, it proves
nothing about the datum. List the datum values you passed as your
arguments, never as proven: the user's payment key hash as canceller, the
user's address as success and refund receiver, and an exact-in step from
ADA to MIN of `swap_amount` with `minimum_receive`, not killable, with no
expiry. The ADA/MIN pool and the maximum batcher fee are supplied by the
deployment, not passed by you.

Check the order address in the summary, and tell the user the result of
each check; wallets show the address, not its parts:

- its payment part must be a script credential, not a key hash, equal to
  the order validator's script hash you repeated to the user, with its
  source;
- its stake part must equal the stake part decoded from the `Trader`
  address the user gave, not merely the `trader_stake_key` you passed.

When either differs, say so and tell the user not to sign.

The summary proves what these bytes would do if signed and submitted now. It
does not prove that the order will fill: the batcher fills it only when the
pool can pay at least `minimum_receive` MIN, and the pool price can move
before then. An order that does not fill stays open, holding the ADA, until
the user cancels it.

Tell the user to check in their wallet, before signing, that it is on the
deployment's network, that the ADA locked matches what they asked for, and
that the fee is acceptable. Ask them to check the minimum MIN there only
when their wallet shows the order datum.

Say plainly that nothing was signed or submitted: no ADA moves and no order
exists until the user signs and submits in their wallet.

## Do not

- Do not invent a value: no address, key hash, script hash, amount, reserve,
  fee, quote or slippage tolerance. Ask the user or read it from the sources
  above.
- Do not say the order is placed, the swap is complete, or that anything is
  signed or submitted; you prepared an unsigned transaction.
- Do not promise that the order will fill, or at what price.
- Do not choose a network silently. When the network is unclear, ask.
- Do not build `OrderScript` with any stake part other than the user's own
  `trader_stake_key`, or with any payment part other than a script
  credential with the script hash `order_script_hash`.
- Do not accept a script hash the user types or recalls. Take it only from
  the consumer, the README or a Deployment section pasted verbatim from the
  tagged link.
- Do not round `minimum_receive` up, or raise it above the expected output.
- Do not use this protocol to sell MIN, to trade another pair, or to cancel
  an order.
- Do not ask for a seed phrase, mnemonic or private key, and refuse one if
  offered.
