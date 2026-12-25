// Minimal MCP (Model Context Protocol) stdio server for OrbitEscrow.
// JSON-RPC 2.0, one message per line. Tools are read/plan-only: an agent can
// validate addresses and build an escrow plan, but signing always stays with
// the human's own wallet. Run: node src/mcp.js
import { createInterface } from "node:readline";
import { planEscrow, validateAddress } from "./plan.js";

const TOOLS = [
  {
    name: "plan_escrow",
    description: "Validate a milestone escrow brief (client/freelancer Stellar addresses, milestones in XLM, refund deadline) and return the plan plus unsigned Stellar CLI commands for a human to review and sign. Never accepts secret keys.",
    inputSchema: {
      type: "object",
      required: ["client", "freelancer", "milestones", "deadline"],
      properties: {
        client: { type: "string", description: "Client public address (G...)" },
        freelancer: { type: "string", description: "Freelancer public address (G...)" },
        token: { type: "string", description: "Token contract address (C...), optional" },
        milestones: { type: "array", items: { type: "object", required: ["title", "xlm"], properties: { title: { type: "string" }, xlm: { type: "string" } } } },
        deadline: { type: "string", description: "Refund deadline, ISO date" },
        network: { type: "string", enum: ["testnet", "mainnet"], default: "testnet" },
        confirmMainnet: { type: "boolean", default: false },
      },
    },
  },
  {
    name: "validate_address",
    description: "Check a Stellar public address (format + strkey checksum). Refuses secret keys.",
    inputSchema: { type: "object", required: ["address"], properties: { address: { type: "string" } } },
  },
];

export function handleMessage(msg) {
  const { id, method, params } = msg ?? {};
  const reply = (result) => ({ jsonrpc: "2.0", id, result });
  const fail = (code, message) => ({ jsonrpc: "2.0", id, error: { code, message } });
  try {
    if (method === "initialize") return reply({ protocolVersion: "2024-11-05", capabilities: { tools: {} }, serverInfo: { name: "orbit-escrow-agent", version: "1.0.0" } });
    if (method === "notifications/initialized") return null;
    if (method === "tools/list") return reply({ tools: TOOLS });
    if (method === "tools/call") {
      const { name, arguments: args } = params ?? {};
      let data;
      if (name === "plan_escrow") data = planEscrow(args);
      else if (name === "validate_address") data = validateAddress(args?.address);
      else return fail(-32602, `unknown tool: ${name}`);
      return reply({ content: [{ type: "text", text: JSON.stringify(data, null, 2) }], isError: false });
    }
    return fail(-32601, `method not found: ${method}`);
  } catch (err) {
    return reply({ content: [{ type: "text", text: `error: ${err.message}` }], isError: true });
  }
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const rl = createInterface({ input: process.stdin });
  rl.on("line", (line) => {
    if (!line.trim()) return;
    let msg;
    try { msg = JSON.parse(line); } catch { return; }
    const out = handleMessage(msg);
    if (out) process.stdout.write(JSON.stringify(out) + "\n");
  });
}
