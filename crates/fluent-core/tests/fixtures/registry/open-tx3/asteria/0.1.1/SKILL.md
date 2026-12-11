---
name: asteria
description: Prepares unsigned Asteria game transactions that create a ship, move it across the grid, gather fuel or sponsor tokens from pellets, mine the central Asteria prize, or quit the game; use when the user wants to play Asteria, spawn or pilot a ship, collect fuel or prize tokens, claim the Asteria reward, or retire their ship.
license: Apache-2.0
revision: 1
dependencies:
  - id: wallet-address
    description: The user's own payment address on the deployment's network, copied from their wallet. It pays the fees, and for every transaction but create_ship it must hold the ship's Pilot token.
    required_for: [create_ship, move_ship, gather_fuel, gather_token, mine_asteria, quit_game]
  - id: chain-tip
    description: The current slot of the deployment's network and the POSIX time in milliseconds that a slot maps to, read from a chain explorer or the user's own node.
    required_for: [create_ship, move_ship, gather_fuel, gather_token, mine_asteria, quit_game]
  - id: ship-counter
    description: The ship_counter field of the Asteria UTxO's datum (the UTxO at the Asteria validator that holds the admin token), read from a chain explorer.
    required_for: [create_ship]
  - id: ship-state
    description: The user's ship UTxO at the Spacetime validator, read from a chain explorer - its datum (pos_x, pos_y, ship_token_name, pilot_token_name, last_move_latest_time) and the Fuel tokens it holds.
    required_for: [move_ship, gather_fuel, gather_token, mine_asteria, quit_game]
  - id: pellet-utxo
    description: A pellet UTxO at the Pellet validator whose datum coordinates equal the ship's, with its output reference and the Fuel and sponsor tokens it holds, read from a chain explorer.
    required_for: [gather_fuel, gather_token]
  - id: asteria-pool
    description: The lovelace held by the Asteria UTxO, read from a chain explorer.
    required_for: [mine_asteria]
---
# Asteria

## Purpose

Asteria is an on-chain competitive game on Cardano. Each player pilots a ship
across a two-dimensional grid of integer coordinates, burns Fuel to move,
refuels at pellets scattered over the grid, and races to the centre `(0, 0)`
to mine part of the prize pool held by the central Asteria UTxO.

Game state lives in UTxOs at three validators: Spacetime holds every ship,
Pellet holds the pellets, and Asteria holds the prize pool and a ship counter.
A ship is identified by a Ship token locked in its UTxO; the matching Pilot
token stays in the player's wallet and proves control of the ship.

The protocol defines these transactions:

- `create_ship`: mint a Ship and Pilot token pair, pay the ship fee into the prize pool, and spawn the ship at chosen coordinates with its initial Fuel.
- `move_ship`: move the user's ship by a delta on each axis, burning Fuel equal to the distance travelled.
- `gather_fuel`: at a pellet's coordinates, move Fuel from the pellet into the ship.
- `gather_token`: at a pellet's coordinates, move Fuel into the ship and a sponsor prize token from the pellet into the user's wallet.
- `mine_asteria`: at `(0, 0)`, withdraw lovelace from the prize pool to the user and burn the ship and its Fuel.
- `quit_game`: burn the user's ship and its remaining Fuel, leaving the game.

Every transaction is prepared unsigned. Nothing is signed or submitted.

## Before you start

1. Match the request to a transaction:
   - joining the game, or a new ship: `create_ship`;
   - moving, flying or steering a ship: `move_ship`;
   - refuelling at a pellet: `gather_fuel`;
   - refuelling and collecting a pellet's sponsor token: `gather_token`;
   - claiming the prize at the centre: `mine_asteria`;
   - leaving the game: `quit_game`.

   No transaction returns a ship's lovelace to the user: `quit_game` and
   `mine_asteria` leave it in an output at the Spacetime validator. When the
   user asks for their ship's ADA back, tell them so before offering
   `quit_game`.
2. Every transaction but `create_ship` needs an existing ship. Ask which ship
   the user means when their wallet holds more than one Pilot token.
3. Check every address the user gives against the deployment's network, which
   the consumer states. When the address belongs to another network, stop and
   tell the user the address and the deployment are on different networks; do
   not prepare anything until they give an address on the deployment's
   network.
4. Ask for a payment address. A stake (reward) address cannot hold the Pilot
   token or pay fees.
5. The protocol is a game: its validators enforce every rule below, but only
   when the user's wallet or the chain checks the signed transaction.
   Preparing it does not run them. Read the chain state the transaction
   depends on before preparing it, because most arguments are derived from it
   rather than chosen, and check every rule you can before preparing.

## Units

- **Lovelace.** `mine_amount` and every ADA amount are in lovelace, a whole
  number: 1 ADA = 1,000,000 lovelace. Convert what the user says ("12.5 ADA"
  is `12500000`) and repeat it back in both units before preparing. Lovelace
  has no fractions, so ADA amounts have at most six decimal places.
- **Fuel.** `required_fuel`, `p_amount`, `fuel_amount` and `ship_fuel` count
  Fuel tokens, which have no decimals: one unit is one Fuel.
- **Sponsor tokens.** `token_amount` is in the token's base units. Read the
  token's decimals from its metadata; with `d` decimals, a display amount `x`
  is `x × 10^d` base units. When the decimals cannot be confirmed, say so and
  ask the user to confirm the base-unit amount.
- **Coordinates.** `p_pos_x`, `p_pos_y`, `p_delta_x` and `p_delta_y` are grid
  units, whole numbers that may be negative. Distance on the grid is the
  Manhattan distance `|x| + |y|`.
- **Slots and times.** `tip_slot`, `since_slot` and `until_slot` are absolute
  slot numbers of the deployment's network. `last_move_timestamp` and the
  ship datum's `last_move_latest_time` are POSIX times in milliseconds.
  Convert between them with the network's slot-to-time mapping (dependency
  `chain-tip`); never assume a slot length.
- **Token names and hashes.** `ship_name`, `pilot_name`, `token_name` and
  `token_policy_hash` are bytes, passed as hex. A ship name is the hex of its
  ASCII text: `SHIP12` is `534849503132`, `PILOT12` is `50494c4f543132`.
- **Fees.** The network fee is in lovelace and is computed when the
  transaction is resolved; never choose it.

## Argument preparation

The protocol source fixes the Spacetime, Asteria and Pellet validators, their
reference scripts, the Fuel token and the admin token that marks the genuine
Asteria and pellet UTxOs. The deployment supplies no other value. The
resolver finds the Asteria UTxO and the ship UTxO by those validators and
tokens, selects the user's UTxOs for fees and collateral, computes the fee
and builds the change output. Never ask the user for any of these.

The party `player` is the user's own payment address (dependency
`wallet-address`) in every transaction: it pays the fees and the collateral,
and receives the change. The interface also lists the party `admin`, but
none of these transactions uses it; never ask for it.

Preparation does not run the validators. A transaction that breaks a game
rule still prepares; the breach shows only when the user's wallet or the
chain checks the signed transaction, as a script failure. Before preparing,
check every rule each transaction below states with values you can read,
such as the ship's last-move time, the Fuel a move burns and a gather of at
least 1 Fuel.

The validators also enforce game rules whose values the interface does not
carry: the minimum spawn distance from the centre, the maximum speed, the
maximum Fuel a ship can hold and the share of the pool a mine may take.
Never guess a rule's value, and never state one. When the transaction you
prepare is subject to one of these rules, tell the user that the chain
checks it when they submit.

A script failure is one the user reports from their wallet or the chain, or
one the consumer reports at preparation. On a script failure, re-read the
chain state the transaction used, check the readable rules again, then check
the rule the request is most likely to break; tell the user which one and
ask for a corrected value. `gather_fuel` says how to tell a full ship
without reading the maximum.

A rejection because the validity window has closed or an input was already
spent is not a script failure: re-read the chain state. An earlier submit
of the same transaction, or the wallet's retry, may already have landed, so
before preparing again check whether the chain already shows its effect:

- `create_ship`: the address holds the Pilot token named by the
  `pilot_name` that transaction used.
- `gather_fuel` and `gather_token`: the ship's Fuel grew by the amount
  gathered since the state that transaction read, and for `gather_token`
  the address holds the sponsor token.
- `move_ship`: the ship is at the target coordinates.
- `mine_asteria` and `quit_game`: the ship no longer exists.

When it does, tell the user what the chain shows and do not prepare the
transaction again. Otherwise prepare it again with the values the user
chose.

Other preparation failures are not game rules, and none of them means the
ship is full or must move. Act on the input the failure names, whatever the
consumer calls the failure (an input it cannot resolve, or insufficient
funds):

- `payment`, `pilot` or `collateral`, the user's own address: where the
  transaction needs the Pilot token, first check that the address holds the
  one named by `pilot_name`. When it does not, ask for the address that
  holds it. Otherwise the address needs the ADA for the fee, the collateral
  and the minimum ADA of each output it receives, and besides that a
  separate UTxO holding only ADA for the collateral: a UTxO taken as
  collateral cannot also pay. When the address holds enough ADA in total,
  ask the user to send a few ADA to their own address, which makes a
  second, ADA-only UTxO, and prepare again; adding ADA is not needed. When
  it does not, ask the user to add ADA to it.
- `ship`: no ship at the Spacetime validator holds the Ship token named by
  `ship_name`. The ship was quit or mined, or the names are wrong. Re-read
  `ship-state`; when the ship no longer exists, tell the user that its Pilot
  token alone cannot play, and offer `create_ship`.
- `asteria` or `pellet`: the UTxO was spent or does not exist. Re-read it and
  prepare again; when a pellet is gone, choose another.

### `create_ship`

- `player`: the user's address. It needs enough lovelace for the network
  fee, the ship fee of 1 ADA (1,000,000 lovelace) paid into the prize pool,
  and the minimum lovelace of the ship output and the Pilot token output,
  about 6 ADA in total. It receives the new Pilot token.
- `p_pos_x`, `p_pos_y`: the spawn coordinates. Ask the user. The Manhattan
  distance `|p_pos_x| + |p_pos_y|` must be at least the game's minimum spawn
  distance, which the chain checks at submission; on a script failure, ask
  for coordinates farther from `(0, 0)`.
- `ship_name`: `SHIP` followed by the current `ship_counter` in decimal, as
  hex (dependency `ship-counter`). With a counter of 66 it is `SHIP66`, hex
  `534849503636`. Never ask the user for it.
- `pilot_name`: `PILOT` followed by the same counter, as hex: `PILOT66` is
  `50494c4f543636`. If another ship is created before the user signs, the
  counter moves on and the transaction must be prepared again. The user's
  own `create_ship` also moves it: when the address already holds that
  Pilot token, the ship exists; do not prepare another.
- `tip_slot`: the upper bound of the validity window, a slot a few minutes
  after the current tip (dependency `chain-tip`). The user must sign and
  submit before it passes. Tell them the deadline as a time.
- `last_move_timestamp`: the POSIX time in milliseconds of `tip_slot`. The
  validator rejects a value earlier than the window's end. Rounding up to the
  next second is safe; a later value delays the ship's first move until that
  time.

The ship is minted with the protocol's initial Fuel (5 Fuel) and the fee is
fixed by the protocol; neither is an argument.

### `move_ship`

- `player`: the user's address, holding the Pilot token named by
  `pilot_name`, plus lovelace for the fee.
- `ship_name`, `pilot_name`: the ship datum's `ship_token_name` and
  `pilot_token_name`, as hex (dependency `ship-state`). The Pilot token in
  the user's wallet names the ship: `PILOT12` pilots `SHIP12`.
- `p_delta_x`, `p_delta_y`: the move on each axis. Ask the user where they
  want to go and compute the deltas from the ship's current `pos_x` and
  `pos_y`: to reach `(tx, ty)`, the deltas are `tx - pos_x` and `ty - pos_y`.
- `required_fuel`: `|p_delta_x| + |p_delta_y|`, the Fuel the move burns.
  Compute it; never ask for it. The ship must hold at least that much Fuel;
  when it does not, offer a shorter move or `gather_fuel` first.
- `since_slot`: the lower bound of the validity window. It must not be
  earlier than the ship's `last_move_latest_time`: take the first slot whose
  start time is at or after it, rounding up, never down. It must not be
  later than the current tip. The earliest allowed slot gives the widest
  window for the same `until_slot`.

  **A ship that moved recently is not yet free.** The ship cannot move,
  gather or mine until its `last_move_latest_time` has passed: minutes after
  `create_ship`, and after `move_ship` the end of that move's window, which
  can be hours. When `last_move_latest_time` is later than the current tip,
  no valid `since_slot` exists yet. Tell the user the time the ship becomes
  free, and prepare the transaction after then.
- `until_slot`: the upper bound of the validity window, after the current
  tip. The window must be long enough for the distance at the game's maximum
  speed, which the chain checks at submission: a longer move needs a wider
  window. On a script failure, widen the window or shorten the move.
- `last_move_timestamp`: the POSIX time in milliseconds of `until_slot`,
  rounded up to the next second if needed.

### `gather_fuel`

- `player`: the user's address, holding the Pilot token, plus lovelace for
  the fee.
- `ship_name`, `pilot_name`: as in `move_ship` (dependency `ship-state`).
- `pellet_ref`: the output reference `<tx hash>#<index>` of a pellet whose
  datum `pos_x` and `pos_y` equal the ship's (dependency `pellet-utxo`), and
  whose datum `shipyard_policy` equals the policy ID of the user's Ship
  token. A pellet with another `shipyard_policy` belongs to another game and
  cannot be used. When no such pellet sits at the ship's coordinates, tell
  the user to move there first.
- `p_amount`: the Fuel to take. It must be at least 1 and cannot exceed the
  Fuel the pellet holds, read from the pellet's value. The ship's Fuel after
  gathering also cannot exceed the game's maximum, which you cannot read:
  never take the initial Fuel, or any other number, as that maximum. Ask the
  user how much to take; for "fill up", start from the Fuel the pellet holds.
  Tell the user the chain checks the ship's capacity at submission.
  - When the pellet holds no Fuel, neither gather transaction can be
    prepared at it: tell the user to choose another pellet. Moving first does
    not help.
  - On a script failure (see Argument preparation) for a gather on a free
    ship (see `move_ship`), re-read the pellet first. When it is spent or
    holds less than the amount asked, choose another pellet or lower the
    amount to what it holds, and prepare again.
  - When the pellet still holds at least the amount asked, the ship's
    capacity is the limit. Every new attempt is a new transaction the user
    must sign and submit, so tell them so and ask before preparing another.
    Lower the amount toward 1 by halving it, rounding down, so a few
    attempts are enough, and tell the user the ship cannot hold more than
    they asked.
  - When even 1 Fuel fails that way, the ship is full: tell the user the
    ship must burn Fuel by moving first. Another pellet does not help.
- `since_slot`: the lower bound of the validity window, chosen as in
  `move_ship`: not earlier than the ship's `last_move_latest_time`, rounded
  up to a slot, and not later than the current tip. A ship that is not yet
  free cannot gather; see `move_ship`.

### `gather_token`

- `player`: the user's address, holding the Pilot token, plus lovelace for
  the fee. It receives the sponsor token.
- `ship_name`, `pilot_name`: as in `move_ship` (dependency `ship-state`).
- `pellet_ref`: a pellet at the ship's coordinates, as in `gather_fuel`, that
  also holds a sponsor token (dependency `pellet-utxo`).
- `fuel_amount`: the Fuel to take, at least 1, under the same limits and
  with the same handling as `p_amount` in `gather_fuel`. A pellet with no
  Fuel cannot give its sponsor token: choose another pellet. A full ship
  cannot take one either: move first.
- `token_policy_hash`, `token_name`: the policy ID and asset name of the
  sponsor token, as hex, read from the pellet's value. When the pellet holds
  several, ask the user which one they want.
- `token_amount`: the amount of that token to take, in base units, at most
  what the pellet holds. Ask the user and convert as described in Units.
- `since_slot`: as in `gather_fuel`.

### `mine_asteria`

- `player`: the user's address, holding the Pilot token, plus lovelace for
  the fee. It receives `mine_amount`.
- `ship_name`, `pilot_name`: as in `move_ship` (dependency `ship-state`). The
  ship must be at `(0, 0)`; when it is not, offer `move_ship` first.
- `ship_fuel`: exactly the Fuel the ship UTxO holds now, all of which is
  burned. Read it from the ship UTxO; never ask the user.
- `mine_amount`: the lovelace to withdraw from the prize pool. It cannot
  exceed the game's maximum share of the pool's lovelace (dependency
  `asteria-pool`). Ask the user how much to claim and convert from ADA.
- `since_slot`: as in `gather_fuel`.

The Ship token and the ship's Fuel are burned. The ship's remaining lovelace
stays in an output at the Spacetime validator; it is not paid to the user.

### `quit_game`

- `player`: the user's address, holding the Pilot token, plus lovelace for
  the fee.
- `ship_name`, `pilot_name`: as in `move_ship` (dependency `ship-state`).
- `ship_fuel`: exactly the Fuel the ship UTxO holds now, all of which is
  burned. Read it from the ship UTxO; never ask the user.
- `since_slot`: the lower bound of the validity window, not later than the
  current tip.

Quitting is final: the Ship token and its Fuel are burned, and the ship's
remaining lovelace stays in an output at the Spacetime validator rather than
returning to the user. Confirm the user wants to leave the game before
preparing it.

## External dependencies

- `wallet-address`: the user's own payment address on the deployment's
  network. You cannot see the user's wallet and must not guess an address.
  When the user cannot give it, say: "I can't see your wallet, so I need the
  address you play from. You can copy it from your wallet's receive screen."
- `chain-tip`: the current slot and the slot-to-time mapping, from a chain
  explorer or the user's node. When you cannot obtain it, say: "I need the
  network's current slot to set the transaction's validity window. Please
  give me the current slot from a block explorer, or the time window you
  want the transaction to be valid for."
- `ship-counter`: the `ship_counter` in the Asteria UTxO's datum, from a
  chain explorer. When you cannot obtain it, say: "The new ship's name
  depends on how many ships exist so far. Please look up the ship counter in
  the Asteria UTxO's datum on a block explorer and tell me the number."
- `ship-state`: the user's ship UTxO, found by its Ship token at the
  Spacetime validator. When you cannot obtain it, say: "I need your ship's
  current position, Fuel and last-move time. Please give me the ship's UTxO
  from a block explorer, or the Pilot token name in your wallet so I can look
  it up."
- `pellet-utxo`: a pellet UTxO at the ship's coordinates, from a chain
  explorer. When you cannot obtain it, say: "I need a pellet at your ship's
  position. Please give me its transaction hash and output index from a block
  explorer or the game's map."
- `asteria-pool`: the lovelace in the Asteria UTxO, from a chain explorer.
  When you cannot obtain it, say: "I need the prize pool's current balance to
  keep the claim within the game's limit. Please give me the Asteria UTxO's
  ADA balance from a block explorer."

## After preparation

The consumer returns an unsigned transaction and a summary decoded from those
exact bytes. Tell the user what the summary shows for the transaction:

- `create_ship`: the Ship token and the initial Fuel at the Spacetime
  validator with the chosen coordinates in its datum, the Pilot token in the
  user's wallet, the Asteria UTxO with its counter one higher and the ship
  fee added, and the mint of the Ship, Pilot and Fuel tokens.
- `move_ship`: the ship's new coordinates, its Fuel lowered by
  `required_fuel`, and that Fuel burned.
- `gather_fuel` and `gather_token`: Fuel moved from the pellet to the ship,
  and for `gather_token` the sponsor token added to the user's change.
- `mine_asteria`: `mine_amount` leaving the prize pool for the user's change,
  the Ship token and its Fuel burned, and the ship's remaining lovelace in an
  output at the Spacetime validator.
- `quit_game`: the Ship token and its Fuel burned, and the ship's remaining
  lovelace in an output at the Spacetime validator.

In every case the Pilot token returns to the user's wallet, and the fee is
paid from the user's address.

The summary shows what these bytes would do if the wallet and the chain
accept them. It does not prove that they will: preparation does not run the
validators, so a broken game rule shows only as a script failure when the
signed transaction is checked. Nor does it prove that the ship, pellet or
Asteria UTxO is still unspent when the user signs, or that the validity
window is still open. Tell the user to check
in their wallet, before signing, that it is on the deployment's network, that
the amounts and the Pilot token match what they asked for, and that the fee
is acceptable, and to sign before the window closes.

Say plainly that nothing has been signed or submitted: the user must sign and
submit it from their wallet. If they do not, nothing changes in the game.

## Do not

- Do not invent or guess a value: an address, coordinates, an amount, a
  ship or token name, a pellet reference, a slot or a time. Derive it from
  chain state or ask the user.
- Do not say a ship was created, moved, refuelled, mined or retired, or that
  any transaction is complete, signed or submitted. You prepared an unsigned
  transaction; only the user's wallet can sign and submit it.
- Do not choose a network silently. If the network is unclear, ask.
- Do not reuse a prepared `create_ship` after the ship counter has moved, or
  any transaction after its validity window has closed; prepare it again.
- Do not prepare `quit_game` or `mine_asteria` without the user's explicit
  confirmation: both burn the ship.
- Do not ask the user for a seed phrase, mnemonic or private key, and refuse
  one if offered.
