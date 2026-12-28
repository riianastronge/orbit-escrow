import { test } from "node:test";
import assert from "node:assert/strict";
import { planEscrow, validateAddress, xlmToStroops, stroopsToXlm, looksLikeSecret } from "../src/plan.js";
import { handleMessage } from "../src/mcp.js";

const CLIENT = "GAAZI4TCR3TY5OJHCTJC2A4QSY6CJWJH5IAJTGKIN2ER7LBNVKOCCWN7";
const FREELANCER = "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
const NOW = 1_800_000_000;
const brief = () => ({ client: CLIENT, freelancer: FREELANCER, milestones: [{ title: "Draft", xlm: "10.5" }, { title: "Final files", xlm: "25" }], deadline: NOW + 7 * 86400 });

test("valid Stellar addresses pass checksum, typo fails", () => {
  assert.equal(validateAddress(CLIENT).ok, true);
  assert.equal(validateAddress(FREELANCER).ok, true);
  assert.equal(validateAddress(CLIENT.replace("GAAZ", "GABZ")).ok, false);
  assert.equal(validateAddress("not-an-address").ok, false);
});

test("secret keys and seed phrases are refused", () => {
  assert.equal(validateAddress("S" + "A".repeat(55)).ok, false);
  assert.equal(looksLikeSecret("legal winner thank year wave sausage worth useful legal winner thank yellow"), true);
  assert.throws(() => planEscrow({ ...brief(), client: "S" + "A".repeat(55) }, NOW), /refused|secret/);
});

test("XLM to stroops is exact, no float drift", () => {
  assert.equal(xlmToStroops("0.0000001"), 1n);
  assert.equal(xlmToStroops("10.5"), 105_000_000n);
  assert.equal(stroopsToXlm(105_000_000n), "10.5");
  assert.throws(() => xlmToStroops("1.00000001"), /invalid/);
  assert.throws(() => xlmToStroops("0"), /positive/);
  assert.throws(() => xlmToStroops("-5"), /invalid/);
});

test("plan totals, commands and safety boundary", () => {
  const plan = planEscrow(brief(), NOW);
  assert.equal(plan.totalXlm, "35.5");
  assert.equal(plan.totalStroops, "355000000");
  assert.match(plan.commands.create, /create --client GAAZ/);
  assert.match(plan.commands.create, /--amounts '\["105000000","250000000"\]'/);
  assert.equal(plan.commands.release.length, 2);
  assert.equal(plan.commands.submitDelivery.length, 2);
  assert.match(plan.commands.submitDelivery[0], /submit_delivery .*--delivery_hash/);
  assert.match(plan.commands.cancel, /cancel --id/);
  assert.match(plan.commands.extendDeadline, /extend_deadline .*--new_deadline/);
  assert.match(plan.commands.refund, /refund --id/);
  assert.ok(plan.safety.some((s) => s.includes("never receives")));
  assert.equal(plan.network, "testnet");
});

test("guards: same party, past deadline, empty milestones, mainnet opt-in", () => {
  assert.throws(() => planEscrow({ ...brief(), freelancer: CLIENT }, NOW), /must differ/);
  assert.throws(() => planEscrow({ ...brief(), deadline: NOW - 1 }, NOW), /future/);
  assert.throws(() => planEscrow({ ...brief(), milestones: [] }, NOW), /at least one/);
  assert.throws(() => planEscrow({ ...brief(), network: "mainnet" }, NOW), /confirmMainnet/);
  assert.equal(planEscrow({ ...brief(), network: "mainnet", confirmMainnet: true }, NOW).network, "mainnet");
});

test("shell injection in milestone title is quoted, not executed", () => {
  const plan = planEscrow({ ...brief(), milestones: [{ title: "x'; rm -rf ~; echo '", xlm: "1" }] }, NOW);
  assert.ok(!plan.commands.create.includes("'; rm -rf ~; echo ' --"));
  assert.match(plan.commands.create, /'\\''/);
});

test("MCP initialize, tools/list and tools/call round-trip", () => {
  const init = handleMessage({ jsonrpc: "2.0", id: 1, method: "initialize", params: {} });
  assert.equal(init.result.serverInfo.name, "orbit-escrow-agent");
  const list = handleMessage({ jsonrpc: "2.0", id: 2, method: "tools/list" });
  assert.deepEqual(list.result.tools.map((t) => t.name), ["plan_escrow", "validate_address"]);
  const call = handleMessage({ jsonrpc: "2.0", id: 3, method: "tools/call", params: { name: "validate_address", arguments: { address: CLIENT } } });
  assert.equal(JSON.parse(call.result.content[0].text).ok, true);
  const bad = handleMessage({ jsonrpc: "2.0", id: 4, method: "tools/call", params: { name: "plan_escrow", arguments: { client: "x" } } });
  assert.equal(bad.result.isError, true);
});

test("anti-ghosting review window in plan, claim commands, bounds", () => {
  const plan = planEscrow(brief(), NOW);
  assert.equal(plan.reviewDays, 7);
  assert.equal(plan.reviewWindowSeconds, 7 * 86400);
  assert.match(plan.commands.create, /--review_window 604800/);
  assert.equal(plan.commands.claim.length, 2);
  assert.match(plan.commands.claim[0], /claim --id <ESCROW_ID> --milestone_index 0/);
  assert.throws(() => planEscrow({ ...brief(), reviewDays: 0 }, NOW), /reviewDays/);
  assert.throws(() => planEscrow({ ...brief(), reviewDays: 91 }, NOW), /reviewDays/);
  assert.equal(planEscrow({ ...brief(), reviewDays: 3 }, NOW).reviewWindowSeconds, 3 * 86400);
});
