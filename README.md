# FLOOR Program: verifiable source

The source of the FLOOR Program as deployed: the Solana programs and the EVM contracts, with the exact build settings,
so anyone can rebuild the bytes and compare them with what is on chain.

| Path | What |
|---|---|
| `programs/floor_amm` | The FLOOR Program on Solana (`GUhcaRccPyjdXtXmRWWopvsERfTEweqSS1Sa1FsFLooR`) |
| `programs/floor_hook` | Its Token-2022 transfer hook (`HVo1eRwj5SHtjkmHa4cVSV5KeL2BenN2d5qM2bqFLooR`) |
| `programs/upgrade_timelock` | The upgrade timelock that holds the programs' upgrade authority (`87UhRsuVHieTz8ZTWHW7YMGQCYgh5TJQjogQ9UbxTiME`) |
| `crates/floor-math` | The math both chains share (no dependencies) |
| `contracts/` | The EVM contracts (`src/`) and the deploy scripts that create them (`script/`) |

Source files keep the layout and line numbers of the build: a Solana program embeds its source paths and line numbers,
so a file that moved or changed length would not rebuild the same bytes. Comments are blank: their lines are kept empty.

## Toolchains (pinned)

- Solana: Agave 3.1.14, platform-tools v1.57, Anchor 1.2 (`anchor-lang = 1.2.0`), `Cargo.lock` with `--locked`.
- EVM: Foundry 1.5.1, solc 0.8.28 (`contracts/foundry.toml`: via-IR, optimizer 1 run, cancun, no metadata hash).

## Build: Solana

From the repository root:

```
cargo build-sbf --tools-version v1.57 --manifest-path programs/floor_amm/Cargo.toml -- --locked
cargo build-sbf --tools-version v1.57 --manifest-path programs/floor_hook/Cargo.toml -- --locked
cargo build-sbf --tools-version v1.57 --manifest-path programs/upgrade_timelock/Cargo.toml -- --locked
sha256sum target/deploy/*.so
```

| Program | sha256 of the .so |
|---|---|
| `floor_amm.so` | `7c58c8146a4abc47f7505b98bdf91c7738bb9f80fc4e206508427660dc9807c0` |
| `floor_hook.so` | `3dcb353fdda4cf438b9ec7adf07abbd13c6f31c3141e004b456a1991614196c7` |
| `upgrade_timelock.so` | executable hash (sha256 without trailing zeros) `df0fa62f3c4022457318b60f0d4e5ef72620e0f29eaa631e032c4c846d8b258f` |

On chain a program account is zero-padded: compare the executable hash (the sha256 of the bytes with trailing zero bytes
removed), as `solana-verify get-executable-hash` prints it, not the sha256 of a dump.

## Build: EVM

```
git submodule update --init contracts/lib/forge-std contracts/lib/openzeppelin-contracts contracts/lib/openzeppelin-contracts-upgradeable
cd contracts
forge build
```

The bytecode embeds no metadata hash, so it depends only on the source and the settings above.

## Licence

Apache License 2.0: see `LICENSE`. Each Solidity file names its own licence in its SPDX line (Apache-2.0 or MIT).
