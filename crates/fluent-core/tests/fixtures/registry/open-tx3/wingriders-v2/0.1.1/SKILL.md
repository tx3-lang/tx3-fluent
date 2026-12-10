---
name: wingriders-v2
description: Prepares an unsigned WingRiders V2 swap request that offers ADA to the deployment's pinned ADA/token pool for at least a minimum amount of that pool's token with open-tx3/wingriders-v2; use when the user wants to swap ADA for that token on WingRiders.
license: Apache-2.0
revision: 1
dependencies:
  - id: wallet-address
    description: The user's own bech32 base address on the deployment's network, copied from their wallet, with a key payment part and a key stake part. It pays the request and the fee, receives the change, signs, and receives the swapped token and the refunded deposit.
    required_for: [place_swap_request]
  - id: deployment-values
    description: The deployment's pool token (policy ID, asset name and number of decimals), the agent fee and the deposit ("oil"). Use the consumer's values when it shows them; otherwise read them from the Deployment section of the protocol's README (https://github.com/open-tx3/wingriders-protocols/tree/v0.1.1/wingriders-v2) for the deployment the consumer names, or, when you cannot read it, ask the user to paste that section verbatim.
    required_for: [place_swap_request]
  - id: swap-quote
    description: The amount of the pool token the pool would pay now for the chosen ADA amount, quoted by WingRiders' own app for that pool on the deployment's network, or the least amount the user states they accept.
    required_for: [place_swap_request]
  - id: current-time
    description: The current time, to set the request's deadline in POSIX milliseconds, from a clock you can read or from the user's device.
    required_for: [place_swap_request]
---
# Swap ADA through a WingRiders V2 swap request

## Purpose

WingRiders is an automated market maker on Cardano. A V2 swap takes two
transactions. First the user locks a request at the WingRiders V2 request
validator: the ADA they offer, a refundable deposit ("oil") and the agent's
fee, with a datum naming the pool's two assets, the direction, the minimum
they accept and a deadline. Then a WingRiders agent applies the request
against the pool in its own transaction and pays the swapped token and the
deposit back to the user. This protocol covers the first transaction only,
on the one pool the deployment pins: ADA for that pool's token.

Transactions:

- `place_swap_request`: lock `offer_lovelace` plus the deposit plus the agent
  fee at the request validator, asking for at least `min_receive` of the
  pool's token before `deadline_ms`.

You prepare an unsigned transaction that only places the request. Nothing is
signed or submitted, and the swap itself happens later, if at all.

## Before you start

1. Read this skill to the end before preparing `place_swap_request`.
2. Use `place_swap_request` only when the user wants to pay ADA and receive
   the token of the pool this deployment pins. Stop and say this protocol
   cannot do it when the user wants to:
   - sell the token for ADA, or trade any other pair or pool;
   - receive an exact amount of the token for a variable amount of ADA;
   - add or remove liquidity, or stake;
   - cancel or reclaim a request already placed (they do that in
     WingRiders' own app, or another tool that builds the reclaim; a
     wallet alone cannot, and neither can this protocol).
3. Name the pool token to the user (Argument preparation) and stop when it
   is not the token they want.
4. The consumer states which network the deployment is on. Check every
   address the user gives against that network. When an address belongs to
   another network, stop and say so; never switch networks on your own.
   Testnet addresses look alike across testnets, so ask the user to confirm
   the testnet when the address format cannot tell.
5. The user's address must be a base address with a key payment part and a
   key stake part. Stop and say this protocol cannot place the request when
   the user gives a stake (reward) address, an enterprise address without a
   stake part, a pointer address or a script address: the request records
   the user's payment and stake key hashes as the address that receives the
   swap.
6. Explain once that the request is not the swap: the ADA leaves the wallet
   when the request is placed, and the token arrives only when an agent
   applies it.

## Units

- **ADA amounts are lovelace**: 1 ADA = 1,000,000 lovelace.
  `offer_lovelace` is a lovelace integer. Convert what the user says:
  "10 ADA" is `10000000`, "2.5 ADA" is `2500000`. An ADA amount has at most
  six decimal places; when the user gives more, ask which amount they mean.
- **Pool token amounts are base units**: `min_receive` counts the token's
  smallest unit. A display amount is the base amount divided by 10 to the
  power of the token's decimals (dependency `deployment-values`). With 0
  decimals the two are the same; with 6, "850 tokens" is `850000000`. When
  the decimals are not confirmed, show the base-unit amount and say the
  display amount is unconfirmed.
- **The deposit and the agent fee are lovelace** the deployment supplies.
  The request locks `offer_lovelace` plus both. The deposit comes back with
  the swapped token; the agent keeps its fee.
- **The network fee is lovelace**; you do not choose it, and it is known only
  once the transaction is prepared. Quote the fee the summary shows.
- **`deadline_ms` is POSIX time in milliseconds**, not seconds: the current
  time in seconds times 1,000, plus the wait in milliseconds (one hour is
  3,600,000). A value in seconds is a moment in 1970, and an agent can never
  apply that request.
- **Slippage tolerance is a percentage** the user chooses: 1% reduces the
  quoted amount by one hundredth.
- **Key hashes are hex**: `owner_pkh` and `owner_stake_key` are 28 bytes
  each, 56 hex digits.
- Repeat every amount back in both units before preparing, for example
  "100 ADA (100,000,000 lovelace) for at least 35,000 tokens (35,000 base
  units)".

## Argument preparation

The deployment binds the `RequestScript` party (the request validator's
address), the pool token (`pool_asset_b_policy` and `pool_asset_b_name`), the
agent fee (`agent_fee`) and the deposit (`oil`), and the transaction fills
them in; you do not pass them and never replace them. You still need the
values of the token, its decimals, the fee and the deposit, to tell the user
what they receive and what the request locks (dependency
`deployment-values`). When the consumer shows them, use them. Otherwise
obtain them, in this order:

1. Read them from the Deployment section of the protocol's README, which
   ships with the protocol and is also at
   https://github.com/open-tx3/wingriders-protocols/tree/v0.1.1/wingriders-v2.
   Use the section for the deployment the consumer names, and no other. Read
   the token's decimals from its registered metadata when the section does
   not give them.
2. When you cannot read the README yourself, ask the user to open that link
   and paste its Deployment section for the deployment the consumer names,
   verbatim. Take the values only from that section.
3. Without the pool token, say the `deployment-values` sentence under
   External dependencies and stop: you could not tell the user what they
   receive or in what unit. Without the agent fee or the deposit you can
   still prepare: tell the user the request locks `offer_lovelace` plus a fee
   and a deposit you could not read, then take the total from the request
   output in the summary and ask the user to confirm it before signing.

### `place_swap_request`

#### Parties

- `Owner`: the user's own base address (dependency `wallet-address`). It
  pays the request and the network fee from one or more of its UTxOs, signs,
  and receives the change. The request names the same keys as its
  beneficiary, who receives the swapped token and the deposit, and as its
  owner, the only key that may reclaim it.
- `RequestScript`: supplied by the deployment.

#### Key hashes

Derive both from the `Owner` address; do not ask the user for them.

- `owner_pkh`: the payment part of the `Owner` address, the user's payment
  key hash. The transaction lists it as the required signer.
- `owner_stake_key`: the stake part of the `Owner` address, the user's stake
  key hash.

A hash that is not the user's sends the swapped token elsewhere, or locks
the request where the user cannot reclaim it. When you cannot decode the
address reliably, say so and stop; never take a hash the user types instead.

Check the two hashes before preparing, because nothing later does: the
summary does not show the datum, and the change goes to the `Owner` address
itself. Encode a base address from them: the header byte for a key payment
part and a key stake part on the deployment's network, then `owner_pkh`,
then `owner_stake_key`, in bech32 with the same prefix as the user's
address. It must equal the user's address character for character. When it
differs, or you cannot encode it, say so and stop: a wrong stake hash sends
the swapped token and the deposit to an address the user's wallet does not
track.

#### Amounts

- `offer_lovelace`: the ADA the user offers, in lovelace, excluding the
  deposit and the agent fee. Ask the user; never pick it. Tell them before
  preparing that the request locks `offer_lovelace` plus `oil` plus
  `agent_fee`, stating that total in ADA, and that the address they gave
  needs, on this network, that total plus about 2 ADA for the network fee
  and the change. The request is paid only from that address, not from the
  wallet's other addresses. The margin is needed but not always enough on
  its own: the preparing service pays from the UTxOs at that address whose
  ADA is closest to the total, and the change gets the rest, with any
  tokens those UTxOs carry. After preparation checks the change for this.
- `min_receive`: the least pool token the user accepts, in base units. Get
  the quoted amount for `offer_lovelace` (dependency `swap-quote`), ask the
  user for their slippage tolerance as a percentage, and take the quoted
  amount reduced by that percentage, rounded down. Never pick the tolerance
  yourself. When the tolerance is above 5%, ask the user to confirm it once
  more: "50" may mean 0.5%. Repeat the quote, the tolerance and the minimum
  together, in both units. A minimum above what the pool can pay leaves the
  request unfilled; a minimum far below it lets the request fill at a poor
  price.

#### Deadline

- `deadline_ms`: the last moment an agent may apply the request, in POSIX
  milliseconds (Units). Ask the user how long the request may wait to be
  filled; when they have no preference, propose three hours and confirm it.
  Compute it from the current time (dependency `current-time`) just before
  preparing, and repeat it back as a date and time with its time zone. It
  must lie in the future when the request lands. A request still unfilled at
  its deadline stays locked until the user reclaims it in WingRiders' own
  app.

When preparing reports insufficient funds, the result does not show how much
the address holds. When you could not read the fee or the deposit, you
cannot tell how much ADA the request needs: say so, and stop. Otherwise ask
the user how much ADA their wallet can spend. When that covers the total
plus the 2 ADA margin, with a little to spare for the payment's own fee,
say: "This request is paid only from the address you gave me. Send <total
plus margin> ADA, on this network, to that exact address, <Owner address>,
then ask me to prepare the request again." Otherwise say: "Your wallet does
not hold enough ADA for this request. The address you gave me needs <total
plus margin> ADA."

When the user says they sent it, ask them to wait until their wallet shows
the payment confirmed at that address; do not ask them to send it again.
Then get a new quote and minimum for `offer_lovelace` with the same
tolerance, repeat them back in both units, and prepare again. When preparing
still reports insufficient funds after the payment is confirmed, stop.

## External dependencies

- `wallet-address`: you cannot see the user's wallet. The user copies their
  base address from the wallet's receive screen. When they cannot give it,
  say: "I can't see your wallet, so I need your address on this network to
  prepare the swap request. You can copy it from your wallet's receive
  screen."
- `deployment-values`: use the consumer's values when it shows them;
  otherwise read them from the Deployment section of the protocol's README
  for the deployment the consumer names; otherwise ask the user to paste
  that section verbatim from the tagged link, as Argument preparation
  describes. When none of these gives the pool token, say: "I can't find
  which token this deployment's pool trades against ADA, so I can't tell you
  what you would receive or set a safe minimum. Let's stop here."
- `swap-quote`: ask the user for WingRiders' own quote for this ADA amount
  on this pool and network, or read it there yourself when you can, never
  from another network or pool. When no quote can be obtained, say: "I can't
  get a current quote for this pool, so I won't guess a minimum. Tell me the
  least amount of the token you accept for this ADA, or let's stop here."
  Use a minimum the user states only after repeating it back in both units.
- `current-time`: read it from a clock you can trust, or ask the user for
  the current date and time with their time zone. When it cannot be
  obtained, say: "I need the current time to set this request's deadline,
  and I won't guess it. Tell me the date and time where you are, or let's
  stop here."

## After preparation

The result is an unsigned transaction and a summary decoded from its bytes.
Tell the user what the summary shows:

- one output holding only lovelace, exactly `offer_lovelace` plus `oil` plus
  `agent_fee`: the request;
- an output returning the change to the user's address;
- `owner_pkh` as the required signer, and the network fee. No script runs in
  this transaction.

When you told the user a total and the request output's lovelace differs
from it, the deployment's fee or deposit differs from the values you
obtained. Tell the user that the summary's amount is what the request locks.
The pool token came from the same source as those values, so it may not be
this deployment's either: tell the user not to sign, and obtain the values
again from the consumer or the README at the tagged link for the deployment
the consumer names. Before preparing again:

- name the pool token to the user, and stop when it is not the one they
  want;
- tell them the new total in ADA;
- get a new quote and minimum for `offer_lovelace` with the same tolerance,
  in that token's base units;
- repeat the token, the total, the quote and the minimum back in both
  units.

Then prepare again. When the request output and the total you told them
still differ, stop.

When you could not read the fee or the deposit, the summary's amount is the
total: ask the user to confirm it before signing. When you read the request
validator's address from the README or a pasted section, check the request
output's address against it, and when they differ, tell the user not to
sign.

Check the change output against its minimum. Change holding only ADA needs
about 1 ADA. Change that also carries tokens needs about 1 ADA, plus about
0.15 ADA for each distinct policy among its tokens, plus, for each asset
(each policy and asset name), about 0.05 ADA and about 0.0045 ADA per byte
of its asset name (two hex digits make one byte). For example, change
carrying three tokens of three policies, each with a 32-byte name, needs
about 1 + 0.45 + 3 × 0.194 = 2.03 ADA. These figures err high. Below its
minimum the network rejects the transaction, so tell the user not to sign,
and give the shortfall (that minimum less the change) in ADA. Then offer
what helps:

- **Change holding only ADA.** Offer to lower `offer_lovelace` by the
  shortfall rounded up to a whole ADA.
- **Change carrying tokens.** Offer both remedies and let the user choose.
  One is a single payment holding only ADA, of the request total plus the
  2 ADA margin, on this network, to the exact `Owner` address, after which
  you prepare again as for insufficient funds (Argument preparation): the
  preparing service ranks that payment ahead of UTxOs carrying tokens, and
  it covers the total alone, so its change holds only ADA. The other is to
  lower `offer_lovelace` by the shortfall rounded up to a whole ADA.

Never offer a lower `offer_lovelace` of zero or less. When lowering would
bring it there and no other remedy applies, say this address cannot fund
the request as its UTxOs stand, and stop. When the user lowers the amount,
ask them to confirm it, get a new quote and minimum for it with the same
tolerance, repeat them back, and prepare again. Different UTxOs may be
picked at every preparation, so check the change again after every
preparation. When the user wants none of the remedies offered, stop.

The request's datum is written from the arguments you passed and from the
values the deployment supplies. Unless the summary shows it decoded, it
proves nothing about the datum. List the datum values you passed as your
arguments, never as proven: the user's payment and stake key hashes as
beneficiary and owner, a swap from ADA to the pool token of at least
`min_receive`, and the deadline. Tell the user that the swapped token and
the deposit go to the address made of those two hashes, which you checked
against their address before preparing, and that the stake hash in the
datum is not verified unless their wallet shows the datum.

The summary shows what these bytes would do if signed and submitted now. It
does not prove that the request will fill: an agent applies it only when the
pool can pay at least `min_receive` before `deadline_ms`, and the pool price
can move before then. A request that does not fill stays locked, holding the
ADA, until the user reclaims it in WingRiders' own app.

Tell the user to check in their wallet, before signing, that it is on the
deployment's network, that the ADA leaving the wallet is the request total
plus the network fee, and that the fee is acceptable. Ask them to check the
minimum and the deadline there only when their wallet shows the request's
datum.

Say plainly that nothing was signed or submitted: no ADA moves and no request
exists until the user signs and submits in their wallet.

## Do not

- Do not invent a value: no address, key hash, token, amount, quote,
  slippage tolerance, deadline or time. Ask the user or read it from the
  sources above.
- Do not say the request is placed, the swap is complete, or that anything
  is signed or submitted; you prepared an unsigned transaction.
- Do not promise that the request will fill, or at what price.
- Do not choose a network silently. When the network is unclear, ask.
- Do not pass `owner_pkh` or `owner_stake_key` from anywhere but the `Owner`
  address the user gave.
- Do not write `deadline_ms` in seconds, or set it in the past.
- Do not round `min_receive` up, or raise it above the quoted amount.
- Do not ask the user for the deployment's values as bare numbers or hashes,
  and do not replace them.
- Do not use this protocol to sell the token, to trade another pair, or to
  cancel or reclaim a request.
- Do not ask for a seed phrase, mnemonic or private key, and refuse one if
  offered.
