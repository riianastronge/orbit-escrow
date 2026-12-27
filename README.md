# OrbitEscrow — Milestone Escrow on Stellar

Built for **Stellar Hacks: Full Orbit** (DoraHacks, deadline 29 Dec 2026 20:00 UTC = 30 Dec 03:00 WIB).

Freelancers and clients don't trust each other with upfront payment. OrbitEscrow
puts the money in a Soroban contract instead: the client locks XLM split across
milestones, releases each milestone after the freelancer anchors a delivery
proof (hash/URI of the work) on-chain and the client approves, and can refund
whatever is still locked after a deadline. No platform custodies keys or funds.

## How it works

1. **Create** — client sets freelancer address, milestone titles/amounts, refund deadline.
2. **Deposit** — client funds the full total into the contract (one transaction).
3. **Deliver** — freelancer anchors a delivery proof (`submit_delivery`:
   sha256/IPFS CID/commit of the work, ledger-timestamped, immutable). The
   client cannot claim "never delivered"; payment cannot be claimed for
   work never submitted.
4. **Release** — client approves a delivered milestone; the contract pays
   the freelancer instantly. Release without proof is rejected
   (`DeliveryNotSubmitted`).
5. **Refund** — after the deadline, unreleased remainder returns to the client.
6. **Mutual cancel** — if the job falls through, both parties authorize and
   the unreleased remainder returns immediately (the dispute window; nobody
   is stuck waiting for the deadline).
7. **Extend deadline** — real projects slip: both parties can move the
   refund deadline later (never earlier) instead of a refund-and-recreate
   race. Instance storage TTL is bumped on every write (~60 days) so a long
   escrow is never archived before its deadline.

Contract functions: `create`, `deposit`, `submit_delivery`, `release`, `refund`, `cancel`,
`extend_deadline`, `locked`, `get_escrow`, `escrow_count`. Typed events
(`#[contractevent]`) are emitted for every state change (`created`,
`funded`, `delivered`, `released`, `refunded`, `cancelled`, `extended`). Works
with native XLM or any Stellar token contract.

## Try it in 60 seconds (no wallet)

Open `web/index.html` (or serve `web/`): the built-in demo mirrors the
contract rules exactly — same guards, same error names — with demo XLM.
Deposit, anchor a delivery proof, release a milestone, then refund past the deadline or mutual-cancel
and watch client/contract/freelancer balances move. Nothing is signed.

## Layout

- `contract/` — Rust Soroban contract + unit tests (`src/lib.rs`, `src/test.rs`)
- `web/` — static web UI: 60-second no-wallet demo (`demo.js` state machine
  mirroring the contract, `node --test web/demo.test.js` = 5 tests) plus
  Freighter testnet to transact for real
- `agent/` — MCP server + CLI agent surface (zero-dependency Node): an AI
  agent validates addresses (strkey checksum), converts XLM→stroops exactly,
  and returns a milestone plan plus unsigned Stellar CLI commands. Plan-only
  by design: it refuses secret keys/seed phrases, never signs, and mainnet
  plans require explicit human opt-in. `cd agent && npm test` (7 tests),
  `node src/mcp.js` for MCP stdio, `node src/cli.js plan '<json>'` for CLI.

## Run the tests

```bash
cd contract && cargo test        # 9 tests: full flow, delivery proof, refund, mutual cancel, extend,
                                  # extended guards, multi-escrow isolation
node --test web/demo.test.js     # 5 tests: demo lifecycle mirrors contract
cd agent && npm test             # 7 tests: MCP/CLI agent surface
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

- Every mutating call requires authorization (`require_auth`): client for
  create/deposit/release/refund, freelancer for delivery proof, both
  parties for cancel/extend. Delivery proof is immutable once anchored.
- Milestone amounts must be positive; titles/amounts lengths must match;
  client and freelancer must differ; totals use checked arithmetic
  (overflow is a typed error, never a panic).
- Double deposit, double release, early refund, deposit after cancel/refund
  and unknown ids are rejected with typed errors (covered by unit tests).
- Testnet only for this hackathon build; audit before any mainnet use.
