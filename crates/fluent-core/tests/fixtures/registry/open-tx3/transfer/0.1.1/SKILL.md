---
name: transfer
description: Prepares an unsigned ADA payment from one address to another with open-tx3/transfer; use when the user wants to send ADA from one address to another.
license: Apache-2.0
revision: 1
dependencies:
  - id: wallet-address
    description: The user's own bech32 address on the deployment's network, copied from their wallet.
    required_for: [transfer]
---
# Transfer

## Purpose

`open-tx3/transfer` is the simplest Cardano payment: it moves ADA from a
sender address to a receiver address. The receiver gets exactly the amount
asked for. The transaction spends **one** UTxO of the sender; the sender pays
the network fee from it and gets the rest of it back as change. The
transaction runs no scripts, attaches no datum and cannot send tokens.

The protocol has one transaction:

- `transfer`: send `quantity` lovelace from `sender` to `receiver`.

Preparing `transfer` produces an unsigned transaction. It never signs or
submits anything.

## Before you start

1. Read this skill to the end before preparing `transfer`.
2. Use `transfer` only when the user wants to send ADA from one address to
   another on the network of the deployment you were given. If they mean a
   different network, say this deployment cannot prepare it and stop; do not
   reuse it for another network.
3. Inspect every address the user gives you and check it against the
   deployment's network, which the consumer states.
   - If the address belongs to a different network, stop, tell the user
     which network this deployment uses, and ask for an address on it.
   - Testnet addresses do not tell one testnet from another: when the
     deployment is a testnet, ask the user to confirm the address is on that
     testnet unless they already have.
   - If the address is a stake (reward) address, it cannot be a payment's
     sender or receiver: ask for the payment address instead.
   - If the address is a legacy Byron address, its network may not be
     known from the address alone. As `sender`, decline it and ask for a
     Shelley payment address. As `receiver`, it can be paid: ask the user to
     confirm it is on the deployment's network unless the inspection already
     shows that.
   - Use the address as the user gave it, or its bech32 form from the
     inspection when the user gave hex and the inspection reports one. A
     Byron address has no bech32 form, and its usual base58 form is not
     accepted as an argument: pass the hex form from the inspection instead.
4. Check whose credential controls each address, as the inspection reports
   it:
   - `sender` must have a key (verification-key hash) payment credential.
     If it is a script address, stop: this protocol cannot spend from a
     script, and the user's wallet could not sign for it.
   - If `receiver` has a script payment credential, warn the user that this
     payment attaches no datum, so ADA sent to a smart contract this way may
     be locked there for good. Prepare it only if the user explicitly
     confirms the receiver is meant to take payments without a datum.

## Units

- `quantity` is in **lovelace**, a whole number: 1 ADA = 1,000,000 lovelace.
  Convert what the user says: "5 ADA" is `5000000`, "2.5 ADA" is `2500000`.
  Lovelace has no fractions, so ADA amounts have at most six decimal places;
  if the user gives more, ask which amount they mean.
- Repeat the amount back in both units before preparing, for example "5 ADA
  (5,000,000 lovelace)", so a unit mistake is caught before the wallet.
- The fee is also in lovelace. You do not choose it; it appears in the
  summary.
- Every output must meet the ledger's minimum UTxO value, roughly 1 ADA for
  a plain ADA output and more when it carries tokens. That applies to the
  receiver's output and to the sender's change output alike.

## Argument preparation

### `transfer`

- `quantity` (integer, required): the amount the receiver gets, in lovelace.
  Ask the user how much to send; convert from ADA as described in Units.
  Never pick an amount yourself.
- `sender` (party, required): the address that pays. It must be the user's
  own key-controlled address, because only its owner's wallet can sign. Ask
  the user for it (dependency `wallet-address`).
- `receiver` (party, required): the address that receives `quantity`. Ask the
  user for it, and check it as described in Before you start. Sending to the
  same address as `sender` is allowed and only costs the fee.

The deployment supplies no values: the protocol has no environment block.
The resolver picks **a single UTxO** at the sender address that holds at
least `quantity` plus the fee; it does not combine several UTxOs. Among the
UTxOs that cover that, it prefers the one closest to `quantity` plus the fee,
and it does not check that the change left over meets the minimum UTxO value
(about 1 ADA, more if it holds tokens). It can therefore pick a UTxO whose
change is too small even when a larger UTxO at the same address would work.
Consequences to tell the user when they matter:

- The sender's total balance is not what counts. An address holding 50 ADA
  in ten UTxOs of 5 ADA cannot send 8 ADA with this protocol.
- Sending the whole balance is not possible with this protocol, and neither
  is an amount that leaves less than about 1 ADA of change in the UTxO the
  resolver picks.
- Native tokens held in the spent UTxO stay in the change output; this
  protocol cannot send tokens.

## External dependencies

- `wallet-address`: the user's own address on the deployment's network,
  which becomes `sender`. You cannot see the user's wallet, and you must not
  guess an address. The user copies it from their wallet's receive screen.
  When the user cannot give it, say: "I can't see your wallet, so I need
  your address to prepare the payment. You can copy it from your wallet's
  receive screen."

You also cannot see how the sender's funds are split into UTxOs. If
preparation fails because no input can be found or resolved, or it reports
insufficient funds, say: "I
couldn't find a single UTxO at the sender address that covers the amount
and the fee. This protocol spends only one UTxO, so the total balance may be
enough while no single UTxO is. You can try a smaller amount, consolidate
your funds by sending them to yourself from your wallet, or add funds; if
you just received ADA, it may not be visible yet."

## After preparation

Preparation returns an unsigned transaction, its hash, and a summary decoded
from those exact bytes after they were resolved against the deployment's
network. Tell the user what the summary shows:

- The outputs: one to the receiver holding exactly `quantity` lovelace, and
  a change output back to the sender (which also carries any tokens from the
  spent UTxO).
- The input: the one sender UTxO being spent.
- The fee, paid by the sender.
- Nothing is minted or burned.

The summary shows what these bytes would do if signed and submitted now: who
receives what, from which input, at what fee. It is not a ledger validation.
Rules such as the minimum UTxO value of each output are checked only when
the transaction is submitted, and it does not prove the input is still
unspent when the user signs, or that the receiver address is the one the
user intended. Tell the user to check in their wallet, before signing,
that the wallet is on the deployment's network, the receiver address and
amount match what they asked for, and the fee is acceptable.

If the change output in the summary holds less than the minimum UTxO value
(about 1 ADA for plain ADA change, more when the change carries tokens), say
submission will likely be rejected, and explain why: the resolver chose the
UTxO closest to the amount, and preparing the same amount again picks it
again. A smaller amount may make the resolver pick a different, smaller
UTxO, so check the change in the new summary again. The reliable fix is for
the user to change how their funds are split first, from their wallet, for
example by consolidating that small UTxO with others.

Say plainly that nothing has been signed or submitted: the user must import
the unsigned transaction into a wallet that can sign it, review it there,
then sign and submit. If they do not, no ADA moves.

## Do not

- Do not invent or guess an address, an amount or any other value; ask the
  user.
- Do not say the payment was sent, completed, signed or submitted. You
  prepared an unsigned transaction; only the user's wallet can sign and
  submit it.
- Do not choose a network silently or prepare a payment for a network other
  than the deployment's. If the network is unclear, ask.
- Do not tell the user their balance is too low when preparation fails; the
  cause may be how their funds are split into UTxOs.
- Do not ask the user for a seed phrase, mnemonic or private key, and refuse
  one if offered: preparing a transaction never needs them.
