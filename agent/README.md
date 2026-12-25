# OrbitEscrow agent surface (MCP + CLI)

Plan-only agent tools for OrbitEscrow, following the Stellar winner pattern
(agent + programmatic surface judges can try in 2 minutes) without ever
custodying keys: signing stays with the human's own wallet.

```bash
npm test                                   # 7 tests, zero dependencies
node src/mcp.js                            # MCP stdio server
node src/cli.js validate <G...>            # strkey checksum check
node src/cli.js plan '{"client":"G...","freelancer":"G...","milestones":[{"title":"Draft","xlm":"10.5"}],"deadline":"2027-01-15"}'
```

MCP tools: `plan_escrow` (validated milestone plan + unsigned Stellar CLI
commands) and `validate_address`. Secret keys and seed phrases are refused;
mainnet plans require `confirmMainnet: true`.
