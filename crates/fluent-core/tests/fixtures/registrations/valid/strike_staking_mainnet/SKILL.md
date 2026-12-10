---
name: strike-staking-mainnet
description: Fixture for the Strike staking TII on mainnet. Use only in Tx3 Fluent loader tests.
license: Apache-2.0
revision: 1
dependencies:
  - id: strike_balance
    description: The STRIKE balance of the staker, read from a wallet or explorer.
    required_for: [stake, add_stake]
---
# strike-staking-mainnet

A loader fixture, not a reviewed companion skill.
