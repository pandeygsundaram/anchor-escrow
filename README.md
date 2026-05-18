# Anchor Escrow

A trustless token escrow program built with [Anchor](https://www.anchor-lang.com/) on Solana.

A maker locks token A into a vault and specifies how much token B they want in return. A taker can complete the swap, or the maker can cancel and reclaim their tokens at any time.

---

## How it works

### Program Derived Address (PDA)

The escrow state is a PDA with seeds `[b"escrow", maker_pubkey, seed_u64]`. The vault holding token A is an associated token account owned by the escrow PDA.

### Instructions

| Instruction | Description |
|-------------|-------------|
| `make(seed, amount, receive)` | Maker deposits `amount` of token A into the vault and sets the `receive` amount of token B expected |
| `take()` | Taker sends token B to the maker and receives token A from the vault; escrow + vault are closed |
| `refund()` | Maker cancels the escrow, reclaims token A from the vault; escrow + vault are closed |

### Error codes

| Error | Condition |
|-------|-----------|
| `InvalidAmount` | Deposit or receive amount is zero |

### Security

- The escrow PDA is unique per `(maker, seed)` pair, so a maker can run multiple escrows simultaneously.
- Only the original maker can call `refund` — enforced by the `maker` constraint on the escrow account.
- The vault is an ATA owned by the escrow PDA; only the program can move funds out via CPI with signer seeds.

---

## Project structure

```
programs/anchor-escrow/
├── src/
│   ├── lib.rs
│   ├── state.rs
│   ├── error.rs
│   └── instructions/
│       ├── make.rs
│       ├── take.rs
│       └── refund.rs
└── tests/
    └── test_initialize.rs   # LiteSVM integration tests
```

---

## Setup

**Prerequisites:** Rust, Solana CLI, Anchor

```bash
# Install Solana CLI
sh -c "$(curl -sSfL https://release.anza.xyz/stable/install)"

# Install Anchor
cargo install --git https://github.com/coral-xyz/anchor avm --force
avm install latest
```

---

## Build

```bash
anchor build
```

The compiled program lands at `target/deploy/anchor_escrow.so`.

---

## Run tests

Tests are written in Rust using [LiteSVM](https://github.com/LiteSVM/litesvm) — a fast in-memory Solana VM that runs the compiled `.so` without needing a local validator.

```bash
cargo test --manifest-path programs/anchor-escrow/Cargo.toml
```

### Tests covered

| Test | What it checks |
|------|---------------|
| `test_make_deposits_tokens_into_vault` | Maker's token A balance decreases; vault holds the exact deposit |
| `test_take_completes_swap` | Taker receives token A, maker receives token B, vault is closed |
| `test_refund_returns_tokens_to_maker` | Maker reclaims full token A balance, vault is closed |
| `test_make_rejects_zero_deposit` | `make` with amount = 0 is rejected |
| `test_make_rejects_zero_receive` | `make` with receive = 0 is rejected |

### Test results

![Tests passing](tests-screenshot.png)
