# OrbitEscrow — Milestone Escrow on Stellar

Built for **Stellar Hacks: Full Orbit** (DoraHacks, deadline 29 Dec 2026 20:00 UTC = 30 Dec 03:00 WIB).

Freelancers and clients don't trust each other with upfront payment. OrbitEscrow
puts the money in a Soroban contract instead: the client locks XLM split across
milestones, releases each milestone after the freelancer anchors a delivery
proof (hash/URI of the work) on-chain and the client approves — or, if the
client goes silent past the review window, the freelancer claims payment
directly (anti-ghosting auto-release). Whatever is still locked and
undelivered can be refunded after a deadline. No platform custodies keys
or funds.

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
5. **Anti-ghosting claim** — the client gets a review window (set at create,
   1 hour–90 days, default 7 days in the demo/agent) after each delivery
   proof to approve or mutually cancel. Silence past the window lets the
   freelancer `claim` that milestone directly: delivered work can never
   become free work because a client disappeared.
6. **Refund** — after the deadline, the unreleased remainder returns to the
   client — except delivered milestones whose review window already
   elapsed, which are reserved (`claim_reserve`) and stay claimable, so a
   late refund cannot claw back pay for delivered, unreviewed work.
7. **Mutual cancel** — if the job falls through, both parties authorize and
   the unreleased remainder returns immediately (the dispute window; nobody
   is stuck waiting for the deadline).
8. **Extend deadline** — real projects slip: both parties can move the
   refund deadline later (never earlier) instead of a refund-and-recreate
   race. Instance storage TTL is bumped on every write (~60 days) so a long
   escrow is never archived before its deadline.

Contract functions: `create` (incl. `review_window`), `deposit`,
`submit_delivery`, `release`, `claim`, `refund`, `cancel`,
`extend_deadline`, `locked`, `get_escrow`, `escrow_count`. Typed events
(`#[contractevent]`) are emitted for every state change (`created`,
`funded`, `delivered`, `released`, `claimed`, `refunded`, `cancelled`,
`extended`). Works
with native XLM or any Stellar token contract.

## Try it in 60 seconds (no wallet)

Open `web/index.html` (or serve `web/`) and press **"Run judge demo"**:
the full story plays automatically in ~30 seconds — deposit, release
blocked without proof, delivery proof anchored, early claim blocked,
client ghosts past the review window and the freelancer auto-claims,
then milestone 2 delivered and approved. Or drive it manually: the
built-in demo mirrors the contract rules exactly — same guards, same
error names — with demo XLM.
Deposit, anchor a delivery proof, release a milestone — or press
"Client silent 7d" and watch the freelancer auto-claim — then refund past the deadline or mutual-cancel
and watch client/contract/freelancer balances move. Nothing is signed.

## Layout

- `contract/` — Rust Soroban contract + unit tests (`src/lib.rs`, `src/test.rs`)
- `web/` — static web UI: 60-second no-wallet demo (`demo.js` state machine
  mirroring the contract, `node --test web/demo.test.js` = 7 tests) plus
  Freighter testnet to transact for real
- `agent/` — MCP server + CLI agent surface (zero-dependency Node): an AI
  agent validates addresses (strkey checksum), converts XLM→stroops exactly,
  and returns a milestone plan plus unsigned Stellar CLI commands. Plan-only
  by design: it refuses secret keys/seed phrases, never signs, and mainnet
  plans require explicit human opt-in. `cd agent && npm test` (8 tests),
  `node src/mcp.js` for MCP stdio, `node src/cli.js plan '<json>'` for CLI.

## Run the tests

```bash
cd contract && cargo test        # 11 tests: full flow, delivery proof, anti-ghosting claim,
                                  # refund reserve, mutual cancel, extend, guards, isolation
node --test web/demo.test.js     # 7 tests: demo lifecycle + one-click judge scenario
cd agent && npm test             # 8 tests: MCP/CLI agent surface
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
  create/deposit/release/refund, freelancer for delivery proof and claim,
  both parties for cancel/extend. Delivery proof is immutable once anchored.
  Claim is time-gated by the review window (1h–90d, validated at create);
  refund reserves delivered, review-elapsed milestones for claim.
- Milestone amounts must be positive; titles/amounts lengths must match;
  client and freelancer must differ; totals use checked arithmetic
  (overflow is a typed error, never a panic).
- Double deposit, double release, early refund, deposit after cancel/refund
  and unknown ids are rejected with typed errors (covered by unit tests).
- Testnet only for this hackathon build; audit before any mainnet use.
