// OrbitEscrow agent planner — zero dependencies, never signs, never holds keys.
// An AI agent (or CLI user) turns a plain milestone brief into a validated
// escrow plan plus the exact unsigned Stellar CLI commands a human reviews
// and runs with their own Freighter / stellar identity. Secret keys and seed
// phrases are refused outright, so an agent can never be tricked into
// custodying funds.

const BASE32 = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

// CRC16-XModem, as used by Stellar strkey encoding.
function crc16(buf) {
  let crc = 0x0000;
  for (const byte of buf) {
    let code = (crc >>> 8) & 0xff;
    code ^= byte & 0xff;
    code ^= code >>> 4;
    crc = ((crc << 8) & 0xffff) ^ code ^ (code << 5) ^ (code << 12);
    crc &= 0xffff;
  }
  return crc;
}

function base32Decode(str) {
  let bits = 0, value = 0;
  const out = [];
  for (const ch of str) {
    const idx = BASE32.indexOf(ch);
    if (idx === -1) return null;
    value = (value << 5) | idx;
    bits += 5;
    if (bits >= 8) { out.push((value >>> (bits - 8)) & 0xff); bits -= 8; }
  }
  return Buffer.from(out);
}

// Validate a Stellar public account address (G..., 56 chars, strkey checksum).
export function validateAddress(addr) {
  if (typeof addr !== "string") return { ok: false, reason: "address must be a string" };
  if (/^S[A-Z2-7]{55}$/.test(addr)) return { ok: false, reason: "secret key refused: never share or paste a Stellar secret key" };
  if (!/^G[A-Z2-7]{55}$/.test(addr)) return { ok: false, reason: "not a Stellar public address (expected G + 55 base32 chars)" };
  const raw = base32Decode(addr);
  if (!raw || raw.length !== 35) return { ok: false, reason: "strkey decode failed" };
  const payload = raw.subarray(0, 33);
  const expected = crc16(payload);
  const actual = raw[33] | (raw[34] << 8); // little-endian
  if (expected !== actual) return { ok: false, reason: "strkey checksum mismatch (typo in address?)" };
  if (payload[0] !== 0x30) return { ok: false, reason: "not an account address version byte" };
  return { ok: true, address: addr };
}

export function looksLikeSecret(text) {
  if (typeof text !== "string") return false;
  if (/\bS[A-Z2-7]{55}\b/.test(text)) return true;
  const words = text.trim().toLowerCase().split(/\s+/);
  // 12/24 lowercase words with no digits/punctuation smells like a seed phrase.
  return (words.length === 12 || words.length === 24) && words.every((w) => /^[a-z]{3,8}$/.test(w));
}

// XLM decimal string -> stroops BigInt (1 XLM = 10^7 stroops). Exact, no floats.
export function xlmToStroops(xlm) {
  const s = String(xlm).trim();
  const m = /^(\d+)(?:\.(\d{1,7}))?$/.exec(s);
  if (!m) throw new Error(`invalid XLM amount: ${xlm} (max 7 decimals)`);
  const stroops = BigInt(m[1]) * 10_000_000n + BigInt((m[2] ?? "").padEnd(7, "0") || "0");
  if (stroops <= 0n) throw new Error("milestone amount must be positive");
  return stroops;
}

export function stroopsToXlm(stroops) {
  const v = BigInt(stroops);
  const whole = v / 10_000_000n;
  const frac = (v % 10_000_000n).toString().padStart(7, "0").replace(/0+$/, "");
  return frac ? `${whole}.${frac}` : `${whole}`;
}

const shellQuote = (s) => `'${String(s).replace(/'/g, `'\\''`)}'`;

// Build a validated plan. Input milestones: [{title, xlm}]. deadline: ISO date
// or unix seconds. network defaults to testnet; mainnet needs explicit opt-in.
export function planEscrow(input, nowSeconds = Math.floor(Date.now() / 1000)) {
  const { client, freelancer, token, milestones, deadline, reviewDays = 7, contractId = "<CONTRACT_ID>", sourceIdentity = "<your-stellar-identity>", network = "testnet", confirmMainnet = false } = input ?? {};
  // Anti-ghosting review window: 1 hour floor, 90 day cap (contract rule).
  const reviewWindowSeconds = Math.round(Number(reviewDays) * 86400);
  if (!Number.isFinite(reviewWindowSeconds) || reviewWindowSeconds < 3600 || reviewWindowSeconds > 90 * 86400) {
    throw new Error("reviewDays must be between 1/24 (1 hour) and 90");
  }
  for (const [name, v] of [["client", client], ["freelancer", freelancer]]) {
    if (looksLikeSecret(v)) throw new Error(`${name}: secret material refused`);
    const check = validateAddress(v);
    if (!check.ok) throw new Error(`${name}: ${check.reason}`);
  }
  if (client === freelancer) throw new Error("client and freelancer must differ");
  if (token !== undefined && !/^C[A-Z2-7]{55}$/.test(token)) throw new Error("token must be a Stellar contract address (C...)");
  if (network !== "testnet" && network !== "mainnet") throw new Error("network must be testnet or mainnet");
  if (network === "mainnet" && confirmMainnet !== true) throw new Error("mainnet plan requires confirmMainnet: true (human decision)");
  if (!Array.isArray(milestones) || milestones.length === 0) throw new Error("at least one milestone required");
  if (milestones.length > 20) throw new Error("max 20 milestones per escrow");

  const planned = milestones.map((m, i) => {
    const title = String(m?.title ?? "").trim();
    if (!title || title.length > 80) throw new Error(`milestone ${i}: title required, max 80 chars`);
    if (looksLikeSecret(title)) throw new Error(`milestone ${i}: secret material refused`);
    const stroops = xlmToStroops(m.xlm);
    return { index: i, title, xlm: stroopsToXlm(stroops), stroops: stroops.toString() };
  });
  const totalStroops = planned.reduce((a, m) => a + BigInt(m.stroops), 0n);

  const deadlineSeconds = typeof deadline === "number" ? deadline : Math.floor(Date.parse(deadline) / 1000);
  if (!Number.isFinite(deadlineSeconds) || deadlineSeconds <= nowSeconds) throw new Error("deadline must be in the future (ISO date or unix seconds)");

  const titlesJson = JSON.stringify(planned.map((m) => m.title));
  const amountsJson = JSON.stringify(planned.map((m) => m.stroops));
  const base = `stellar contract invoke --id ${contractId} --source ${sourceIdentity} --network ${network} --`;
  const commands = {
    create: `${base} create --client ${client} --freelancer ${freelancer} --token ${token ?? "<TOKEN_CONTRACT_ID>"} --titles ${shellQuote(titlesJson)} --amounts ${shellQuote(amountsJson)} --deadline ${deadlineSeconds} --review_window ${reviewWindowSeconds}`,
    deposit: `${base} deposit --id <ESCROW_ID_FROM_CREATE>`,
    submitDelivery: planned.map((m) => `${base} submit_delivery --id <ESCROW_ID> --milestone_index ${m.index} --delivery_hash '<SHA256_OR_URI_OF_WORK>'  # freelancer anchors proof for ${m.title}; required before release`),
    release: planned.map((m) => `${base} release --id <ESCROW_ID> --milestone_index ${m.index}  # ${m.title}: ${m.xlm} XLM, after delivery proof`),
    cancel: `${base} cancel --id <ESCROW_ID>  # mutual: both parties authorize, remainder returns immediately`,
    extendDeadline: `${base} extend_deadline --id <ESCROW_ID> --new_deadline <UNIX_SECONDS_LATER_THAN_CURRENT>  # mutual: both parties authorize, later only`,
    claim: planned.map((m) => `${base} claim --id <ESCROW_ID> --milestone_index ${m.index}  # freelancer auto-release if client silent ${reviewDays}d after delivery proof (${m.title})`),
    refund: `${base} refund --id <ESCROW_ID>  # only after ${new Date(deadlineSeconds * 1000).toISOString()}; delivered+review-elapsed milestones stay reserved for claim`,
  };

  return {
    ok: true,
    network,
    client, freelancer,
    milestones: planned,
    totalXlm: stroopsToXlm(totalStroops),
    totalStroops: totalStroops.toString(),
    deadline: new Date(deadlineSeconds * 1000).toISOString(),
    deadlineSeconds,
    reviewDays: Number(reviewDays),
    reviewWindowSeconds,
    commands,
    safety: [
      "Commands are unsigned: a human reviews and runs them with their own identity/Freighter.",
      "The agent never receives, stores, or signs with a secret key or seed phrase.",
      "Deposit locks the full total in one transaction; the freelancer anchors a delivery proof (hash/URI) per milestone and release requires it; if the client stays silent past the review window the freelancer claims directly (anti-ghosting), and refund cannot claw back delivered, review-elapsed milestones.",
    ],
  };
}
