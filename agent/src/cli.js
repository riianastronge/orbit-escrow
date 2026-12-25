#!/usr/bin/env node
// CLI: node src/cli.js plan '<json>'   |   node src/cli.js validate <G...>
import { planEscrow, validateAddress } from "./plan.js";

const [cmd, arg] = process.argv.slice(2);
try {
  if (cmd === "plan") console.log(JSON.stringify(planEscrow(JSON.parse(arg)), null, 2));
  else if (cmd === "validate") console.log(JSON.stringify(validateAddress(arg)));
  else { console.error("usage: cli.js plan '<json>' | cli.js validate <address>"); process.exit(2); }
} catch (err) { console.error(`error: ${err.message}`); process.exit(1); }
