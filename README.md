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

| Program | sha256 of the .so | Executable hash (what is on chain) |
|---|---|---|
| `floor_amm.so` | `ab4451eebc050a0cb37be89485d663ee5faff1e34410236bd1bf960ed7b32182` | `c1578f56221f8a229f4685f10ab6ae89049723b55b8498b9fddb7ee2cf01b829` |
| `floor_hook.so` | `3dcb353fdda4cf438b9ec7adf07abbd13c6f31c3141e004b456a1991614196c7` | `17991085f6177868d95957cccc4069b3ce9be3c50ee2b91635e09f119b40f5df` |
| `upgrade_timelock.so` | `92efb36d04701542180b5a6e7ae6dccdd819fab79954b12dab05bb250def816c` | `d71410c8f7c0129de5cd33b5aebee4667bc9cbd375d029b0bcecc3d862369a36` |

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
