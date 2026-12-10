# Hosted registrations

The protocols the hosted Fluent serves, one registry bundle each. A bundle is
only its `registration.toml`, which pins the published artifact on
`oci.tx3.land` by its manifest digest and repeats its TII digest. The skill
is the artifact's skill layer, covered by the same digest, so reviewing a pin
reviews the TII and the skill together; no bundle carries a `SKILL.md`.

A self-hosted operator can copy any of these bundles; see
[Reviewed registrations](../../../docs/self-hosting.md#reviewed-registrations).

| Slug | Protocol | Version | Manifest digest | Eligible deployments | Documented operation | Tool |
|---|---|---|---|---|---|---|
| `asteria` | [open-tx3/asteria](https://tx3.land/protocol/open-tx3/asteria) | 0.1.1 | `sha256:3d2f723077ffdb64051971f98c97c5a58d09cc2351e3a248ea5a0e5aeec50cd7` | mainnet, preprod, preview | `create_ship` on mainnet | `asteria_mainnet_create_ship` |
| `bodega_market` | [open-tx3/bodega-market](https://tx3.land/protocol/open-tx3/bodega-market) | 0.1.1 | `sha256:8d31580ea0891c771cea898a21ee759a1eb9b407f6e9b5d88ef5d7e02dfe82ef` | mainnet, preprod, preview | `buy_position_yes` on mainnet | `bodega_market_mainnet_buy_position_yes` |
| `dano_clmm` | [open-tx3/dano-clmm](https://tx3.land/protocol/open-tx3/dano-clmm) | 0.1.1 | `sha256:b282fff3a30997ff89e9e50dc05d30408c06d66418d97e2857a64ff499fa3823` | mainnet, preprod, preview | `swap_single_pool` on preprod | `dano_clmm_preprod_swap_single_pool` |
| `fluid_aquarium` | [open-tx3/fluid-aquarium](https://tx3.land/protocol/open-tx3/fluid-aquarium) | 0.1.1 | `sha256:3c10010f7c8ef76367ed0691f01c413272bdc163a1f92bc24800aeb9677bc8ad` | mainnet, preprod, preview | `create_babel_tank` on mainnet | `fluid_aquarium_mainnet_create_babel_tank` |
| `githoney_badges` | [open-tx3/githoney-badges](https://tx3.land/protocol/open-tx3/githoney-badges) | 0.1.1 | `sha256:ba0513cb529bd5c34d50287f0cef85f233ba3073f7e834705e2252c455027fdd` | mainnet, preprod, preview | `mint_badge` on preprod | `githoney_badges_preprod_mint_badge` |
| `githoney_bounties` | [open-tx3/githoney-bounties](https://tx3.land/protocol/open-tx3/githoney-bounties) | 0.1.1 | `sha256:7961c0f6da2cbd119d8a9b80c2e44d710ffaa1cdc39efcf8c0b267f9ff3362a9` | mainnet, preprod, preview | `assign_bounty` on preprod | `githoney_bounties_preprod_assign_bounty` |
| `hydra_heads` | [open-tx3/hydra-heads](https://tx3.land/protocol/open-tx3/hydra-heads) | 0.0.1 | `sha256:87f07720dec491bf08dc1a6838f699f98e04f0c6e31ec18299f056c64cdb230b` | mainnet, preprod, preview | `deposit` on preprod | `hydra_heads_preprod_deposit` |
| `indigo` | [open-tx3/indigo](https://tx3.land/protocol/open-tx3/indigo) | 3.0.1 | `sha256:a2a5902d9b2904eb032ea3301b8a589663b76f130c3c93f423ca6adc28287fe8` | mainnet, preprod, preview | `create_staking` on mainnet | `indigo_mainnet_create_staking` |
| `liqwid_v2` | [open-tx3/liqwid-v2](https://tx3.land/protocol/open-tx3/liqwid-v2) | 0.1.1 | `sha256:4755370d67d34aa571756ae1605f7db7fe4173ef1a0bd6a29ffdbb385f19fd0e` | mainnet, preprod, preview | `supply_ada` on preview, not served hosted | `liqwid_v2_preview_supply_ada` |
| `minswap_v2` | [open-tx3/minswap-v2](https://tx3.land/protocol/open-tx3/minswap-v2) | 0.1.1 | `sha256:15ad601c4b434643453067af8df5bd0183ee091a65d51cd7d71b326b1e82cc0c` | mainnet, preprod, preview | `place_exact_in_order` on preprod | `minswap_v2_preprod_place_exact_in_order` |
| `partner_chain_gov` | [open-tx3/partner-chain-gov](https://tx3.land/protocol/open-tx3/partner-chain-gov) | 0.1.1 | `sha256:c5e5c8972ed39e7716ccf1e60237946cde1fefc5714c794779d1fa3630f96a10` | mainnet, preprod, preview | `register_candidate` on preprod | `partner_chain_gov_preprod_register_candidate` |
| `snek_fun` | [open-tx3/snek-fun](https://tx3.land/protocol/open-tx3/snek-fun) | 0.1.1 | `sha256:0ef0a5355a52718da2f09ab7ad90947b5bc4c06fcc20b799f34f44927ff7743e` | mainnet, preprod, preview | `place_buy_order` on mainnet | `snek_fun_mainnet_place_buy_order` |
| `strike_staking` | [open-tx3/strike-staking](https://tx3.land/protocol/open-tx3/strike-staking) | 0.2.0 | `sha256:2e7f199fbe61a9112ebcbc5a2434ed3d50923dea19e7144eb4a3f0a0aff9d3d7` | mainnet, preprod, preview | `stake` on mainnet | `strike_staking_mainnet_stake` |
| `transfer` | [open-tx3/transfer](https://tx3.land/protocol/open-tx3/transfer) | 0.1.1 | `sha256:8d0f5230c24c8d2c88b7dc7d37ccd643dc60e6c589d7a2d495ed84b3b04cf46a` | mainnet, preprod, preview | `transfer` on preprod | `transfer_preprod_transfer` |
| `vyfi` | [open-tx3/vyfi](https://tx3.land/protocol/open-tx3/vyfi) | 0.1.1 | `sha256:7e25e87d74de100d6f668c99c4a208548cb2dd6c1a35e092d0df0a7aa752c053` | mainnet, preprod, preview | `swap_a_to_b` on mainnet | `vyfi_mainnet_swap_a_to_b` |
| `wingriders_v2` | [open-tx3/wingriders-v2](https://tx3.land/protocol/open-tx3/wingriders-v2) | 0.1.1 | `sha256:81e7cfbdad9e61df477b71d2825e27d9089c1bf11a78a3fa0551a87dbccfeb5e` | mainnet, preprod, preview | `place_swap_request` on mainnet | `wingriders_v2_mainnet_place_swap_request` |

Eligible deployments are the TII profiles named `mainnet`, `preprod` and
`preview`, each on the network of the same name, as
`fluent registrations check` reports them on a server with a table for each
of the three networks. A profile is eligible by its name, on a network the
server serves: one that leaves deployment values unset still loads, and its
tools ask the caller for those values. The hosted Fluent serves `mainnet` and
`preprod` ([`hosted.toml`](../../../examples/config/hosted.toml)), so it offers
no `preview` deployment, and Liqwid's documented operation runs only on a
Fluent that serves `preview`. The documented operation is the one the protocol's
README names; it was resolved on the public TRP of its network, and the
parity tests replay that recording
(`crates/fluent-core/tests/fixtures/trp/hosted/`). No published protocol is
outstanding.
