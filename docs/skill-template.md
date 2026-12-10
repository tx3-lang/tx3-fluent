# Writing a protocol skill

A consumption skill tells an assistant how to use one protocol version: how to
gather the right inputs in the right units, what it must obtain outside the
tools, and what the unsigned result means. `fluent_get_skill` returns it
before the assistant calls any of the protocol's transaction tools.

This guide is for two authors:

- **Protocol publishers.** The skill ships inside the protocol's registry
  artifact as its `application/tx3-skill+markdown` layer. The protocol
  repository authors it, and `trix publish` attaches the file named by the
  `skill` key of `trix.toml`'s `[protocol]` table. Every consumer can read
  it, not just Fluent.
- **Local operators.** A [local bundle](self-hosting.md#authoring-a-bundle)
  carries the same file as its `SKILL.md`, for a protocol that is not
  published or while its skill is being written.

The two follow the same rules. A test checks the skill of every artifact the
hosted bundles in [`deploy/hosted/registrations/`](../deploy/hosted/registrations)
pin against this guide.

## One skill for every deployment

A skill is written for one protocol version and holds for every deployment
of it: every network and every consumer. It therefore names no network, no
address prefix (`addr1`, `addr_test1`, …) and no tool of any consumer, and it
refers to transactions by their TII names.

Fluent adds what depends on the deployment. `fluent_get_skill` inserts a
`## Deployments` section after the skill's title that states the protocol
version and that every tool prepares an unsigned transaction, then, in one
`### {network}` subsection per deployment the client sees, the profile, the
tool for each transaction, the values the profile binds (which the assistant
must never ask for) and what addresses look like on that network. The skill relies on that section: where it needs the network, it
says "the deployment's network, which the consumer states".

## Frontmatter

YAML between two `---` lines. Unknown keys are rejected. The example is the
skill of `open-tx3/transfer:0.1.1`:

```yaml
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
```

| Key | Required | Rule |
| --- | --- | --- |
| `name` | yes | Matches `^[a-z][a-z0-9-]{1,63}$`; by convention the protocol name. |
| `description` | yes | Not empty; one sentence saying what the skill prepares, ending with "; use when …". |
| `license` | no | An SPDX identifier, for example `Apache-2.0`. |
| `revision` | yes | An integer from 1: the skill's own revision within the protocol version, incremented on every change. |
| `dependencies` | no | One entry per thing the assistant must obtain outside the tools: a kebab-case `id`, a `description` saying what it is and where it comes from, and `required_for`, the transactions of the TII in the same artifact that need it. |

`protocol`, `tii_digest` and `network`, which Fluent v0.1 skills carried, are
rejected by name: the artifact binds the skill to its protocol and TII, and
the deployment section states the network. A dependency whose `required_for`
names a transaction the TII does not define is rejected too.

## Body

The body starts with a `# ` title, then has exactly these seven `## `
sections, in this order. Write to the assistant, in the imperative.

1. **Purpose** — what the protocol does, and its transactions by TII name,
   one line each.
2. **Before you start** — which transaction fits which request. Check every
   address the user gives against the deployment's network, which the
   consumer states, and stop when they differ; say what to do then.
3. **Units** — the unit of every amount: lovelace against ADA (1 ADA =
   1,000,000 lovelace), a token's base units against its display units with
   its decimals, and how to convert. When the decimals are not confirmed, say
   so and say who confirms them.
4. **Argument preparation** — one `### ` subsection per TII transaction,
   titled with the transaction name in backticks, for example
   ``### `transfer` ``. For each parameter and party: what it is, where it
   comes from, how to derive it, and what to ask the user. Name the values the
   deployment supplies, so the assistant does not ask for them.
5. **External dependencies** — each frontmatter dependency, how the user or
   an explorer can supply it, and the exact sentence to tell the user when
   the assistant cannot obtain it.
6. **After preparation** — what the returned summary shows and proves, what
   the user must still check in the wallet before signing, and that nothing
   was signed or submitted.
7. **Do not** — at least: never invent a value, never claim the transaction
   is complete, signed or submitted, and never choose a network silently.

A transaction subsection may add `#### ` headings of its own; no other `## `
heading is allowed. The skill must not add its own `## Deployments` section:
Fluent generates it.

## Size and format

The skill is UTF-8 Markdown of at most 256 KiB. An artifact carries at most
one skill layer, with no layer annotations.

## Review

The skill is instructions given to the user's assistant, so it is reviewed
before anyone serves it.

- **Registry artifacts.** A skill fix needs a new protocol version, published
  with its skill. Fluent pins each artifact by its manifest digest, which
  covers the TII and the skill together: the operator's review is pinning that
  digest. The hosted operator reviews the skill when the pull request that
  changes a hosted bundle's `manifest_digest` is merged.
- **Local bundles.** The operator reviews the `SKILL.md` they ship, and bumps
  `revision` when they change it.
