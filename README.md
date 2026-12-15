# OrbitEscrow — Milestone Escrow on Stellar

Built for **Stellar Hacks: Full Orbit** (DoraHacks, deadline 29 Dec 2026).

Freelancers and clients don't trust each other with upfront payment. OrbitEscrow
puts the money in a Soroban contract instead: the client locks XLM split across
milestones, releases each milestone when the work is approved, and can refund
whatever is still locked after a deadline. No platform custodies keys or funds.

## How it works

1. **Create** — client sets freelancer address, milestone titles/amounts, refund deadline.
2. **Deposit** — client funds the full total into the contract (one transaction).
3. **Release** — client approves a milestone; the contract pays the freelancer instantly.
4. **Refund** — after the deadline, unreleased remainder returns to the client.

Contract functions: `create`, `deposit`, `release`, `refund`, `get_escrow`,
`escrow_count`. Events are emitted for every state change (`created`, `funded`,
`released`, `refunded`). Works with native XLM or any Stellar token contract.

## Layout

- `contract/` — Rust Soroban contract + unit tests (`src/lib.rs`, `src/test.rs`)
- `web/` — static web UI (demo mode without a wallet; Freighter testnet to transact)

## Run the tests

```bash
cd contract
cargo test
```

## Build the contract

```bash
rustup target add wasm32v1-none
cd contract
cargo build --target wasm32v1-none --release
# or: stellar contract build
```

## Deploy to testnet

```bash
stellar keys generate --global alice --network testnet --fund   # your own key
stellar contract deploy \
  --wasm target/wasm32v1-none/release/milestone_escrow.wasm \
  --source alice --network testnet
```

Then paste the contract ID into `web/index.html` (`CONTRACT_ID`) and open the
page, or serve it: `python3 -m http.server -d web 8000`.

## Testnet deployment

- Contract ID: _pending deploy_
- Example tx hashes: _pending_

## Security notes

- Every mutating call requires the client's authorization (`require_auth`).
- Milestone amounts must be positive; titles/amounts lengths must match.
- Double deposit, double release, early refund and unknown ids are rejected
  with typed errors (covered by unit tests).
- Testnet only for this hackathon build; audit before any mainnet use.
