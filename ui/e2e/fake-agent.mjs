// A stand-in for Claude Code in tests (CHARTED_AGENT_CMD="node fake-agent.mjs"): it reads
// the MCP config charted passes, starts `charted mcp`, calls charted's tools as a script
// chosen by a word in the request, and prints Claude Code's stream-json.
//   build — a page with a line chart, a donut (after one misspelt try) and a slicer; then
//           checks the numbers
//   slow   — adds two cards a second apart (to edit or stop mid-request)
//   peek   — lists a column's values (needs data access)
//   delete — removes the page "Agent e2e" (asks the user)
//   draft  — drafts sorting the Store query (a step that changes nothing else)
//   make a table of regions — a calculated table with a column and a relationship
//   only regions with — filters that table
//   combine stores — drafts two new queries, one grouped and merged with the other
//   undraft — drafts taking that step out again
//   layout — floats the Fields pane, puts the model beside the report, hides Align left
//   rules  — says which project instructions it was given, and remembers one more
//   look   — takes a picture of the page the user is on (needs data access)
//   Start from this idea — asks a question and suggests tables, and remembers it was asked;
//           "yes, build it" in the same chat then makes them, with a measure and a page
//   CREATE TABLE — starts from the pasted schema, with one measure and a page of three visuals
//           on its first table with a number (the agent trial's rehearsal, demo/trial)
//   fail   — exits with an error
//   what is open — says what charted told it the user has open
//   where  — says which folder it was started in
// AI setup's Test (its request says "connection test") reads the visual catalog and says OK.
import { spawn } from "node:child_process";
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { createInterface } from "node:readline";

const args = process.argv.slice(2);
const flag = (name) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : undefined;
};
const config = JSON.parse(flag("--mcp-config"));
const server = config.mcpServers.charted;
const session = flag("--resume") ?? flag("--session-id") ?? "fake-session";
const out = (o) => process.stdout.write(JSON.stringify(o) + "\n");
// The page the user is on, from the context charted adds to the request.
const here = () => /on the page ".*?" \(id ([^)]+)\)/.exec(prompt)?.[1];
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

let prompt = "";
for await (const chunk of process.stdin) prompt += chunk;

out({ type: "system", subtype: "init", session_id: session, tools: [], mcp_servers: [{ name: "charted", status: "connected" }] });
if (/\bfail\b/i.test(prompt)) {
  process.stderr.write("fake agent: asked to fail\n");
  process.exit(3);
}

const mcp = spawn(server.command, server.args, { env: { ...process.env, ...server.env }, stdio: ["pipe", "pipe", "inherit"] });
const replies = new Map();
createInterface({ input: mcp.stdout }).on("line", (l) => {
  const m = JSON.parse(l);
  replies.get(m.id)?.(m);
});
let next = 1;
const rpc = (method, params) =>
  new Promise((resolve) => {
    const id = next++;
    replies.set(id, resolve);
    mcp.stdin.write(JSON.stringify({ jsonrpc: "2.0", id, method, params }) + "\n");
  });
let lastImage = null;
const tool = async (name, args) => {
  out({ type: "assistant", message: { content: [{ type: "tool_use", id: `t${next}`, name: `mcp__charted__${name}`, input: args }] } });
  const r = await rpc("tools/call", { name, arguments: args });
  const text = r.result?.content?.[0]?.text ?? JSON.stringify(r.error);
  lastImage = r.result?.content?.find((c) => c.type === "image") ?? null;
  out({ type: "user", message: { content: [{ type: "tool_result", tool_use_id: `t${next}`, content: text, is_error: !!r.result?.isError }] } });
  return { text, error: !!r.result?.isError };
};

await rpc("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "fake", version: "1" } });
let said = "Nothing to do.";
if (/connection test/i.test(prompt)) {
  const r = await tool("list_visual_types", { type: "card" });
  said = r.error ? "I couldn't reach the tool." : "OK";
} else if (/CREATE TABLE/.test(prompt)) {
  const text = prompt.slice(prompt.indexOf("CREATE TABLE")).replace(/\n\n\([^\n]*\)$/, "");
  await tool("start_from_schema", { action: "check", text });
  await tool("start_from_schema", { action: "create", text });
  await tool("measure", { action: "add", table: "Appointment", name: "Appointments", expression: "COUNTROWS('Appointment')", format: "#,0" });
  await tool("page", { action: "add", name: "Rehearsal" });
  await tool("add_visual", { page: "Rehearsal", type: "card", title: "Appointments", fields: { values: ["[Appointments]"] } });
  await tool("add_visual", { page: "Rehearsal", type: "barChart", title: "Appointments by site", fields: { category: ["'Site'[SiteName]"], values: ["[Appointments]"] } });
  await tool("add_visual", { page: "Rehearsal", type: "lineChart", title: "Appointments by month", fields: { category: ["'Appointment'[AppointmentDate]"], values: ["[Appointments]"] } });
  await tool("arrange_page", { page: "Rehearsal" });
  const look = await tool("screenshot_page", { page: "Rehearsal" });
  said = `Built the page **Rehearsal** on made-up rows, and ${look.error ? "couldn't look at it" : "looked at it"}.`;
} else if (/Start from this idea/.test(prompt)) {
  said = "How many shops are there? I'd assume **two**.\n\n- **Sales**: one row for each sale\n- **Shop**: one row for each shop";
} else if (/^yes, build it/i.test(prompt)) {
  if (!flag("--resume")) said = "I don't know what to build: this is a new chat.";
  else {
    const text = `CREATE TABLE Shop (Shop VARCHAR(20) PRIMARY KEY CHECK (Shop IN ('Harbor', 'Station')));
CREATE TABLE Sales (SaleID INT PRIMARY KEY, SaleDate DATE, Shop VARCHAR(20) REFERENCES Shop (Shop), Amount DECIMAL(9,2) CHECK (Amount BETWEEN 3 AND 40));`;
    await tool("start_from_schema", { action: "check", text });
    await tool("start_from_schema", { action: "create", text });
    await tool("measure", { action: "add", table: "Sales", name: "Takings", expression: "SUM('Sales'[Amount])", format: "#,0" });
    await tool("page", { action: "add", name: "Café" });
    const r = await tool("add_visual", { page: "Café", type: "barChart", title: "Takings by shop", fields: { category: ["'Shop'[Shop]"], values: ["[Takings]"] } });
    said = r.error ? r.text : "Built the page **Café** on made-up rows.";
  }
} else if (/^what is open/i.test(prompt)) {
  said = /\n\n\((The user is[^\n]*)\)/.exec(prompt)?.[1] ?? "I was told nothing.";
} else if (/\bwhere\b/i.test(prompt)) {
  // The folder charted started it in, and the settings it was told to read.
  said = `cwd=${process.cwd()} sources=${flag("--setting-sources")}`;
} else if (/\bbuild\b/i.test(prompt)) {
  await tool("describe_model", {});
  await tool("page", { action: "add", name: "Agent e2e" });
  await tool("add_visual", { page: "Agent e2e", type: "lineChart", title: "Sales by month", fields: { category: ["'Date'[YearMonth]"], values: ["[Total Sales]"] } });
  // A misspelt field first, put right on the next try (the pane shows it as retried).
  await tool("add_visual", { page: "Agent e2e", type: "donutChart", title: "Share by category", fields: { legend: ["'Product'[Categry]"], values: ["[Total Sales]"] } });
  await tool("add_visual", { page: "Agent e2e", type: "donutChart", title: "Share by category", fields: { legend: ["'Product'[Category]"], values: ["[Total Sales]"] } });
  await tool("add_visual", { page: "Agent e2e", type: "slicer", title: "Region", fields: { field: ["'Store'[Region]"] } });
  await tool("arrange_page", { page: "Agent e2e" });
  await tool("query_visual", { visual: "Share by category" });
  said = "Built the page **Agent e2e** with sales by month, by category and a region slicer.";
} else if (/^make a table of regions/i.test(prompt)) {
  await tool("table", { action: "add_calculated", name: "Region Summary", expression: "SUMMARIZECOLUMNS('Store'[Region], \"Sales\", [Total Sales], \"Stores\", COUNTROWS('Store'))" });
  await tool("column", { action: "add_calculated", table: "Region Summary", name: "Sales per store", expression: "DIVIDE('Region Summary'[Sales], 'Region Summary'[Stores])", format: "#,0" });
  const r = await tool("relationship", { action: "add", from: "'Store'[Region]", to: "'Region Summary'[Region]" });
  said = r.error ? r.text : "Made **Region Summary** and related Store to it.";
} else if (/^only regions with/i.test(prompt)) {
  const r = await tool("table", { action: "update", name: "Region Summary", expression: "FILTER(SUMMARIZECOLUMNS('Store'[Region], \"Sales\", [Total Sales], \"Stores\", COUNTROWS('Store')), [Stores] > 5)" });
  said = r.error ? r.text : "Kept the regions with more than five stores.";
} else if (/^combine stores/i.test(prompt)) {
  await tool("draft_query", { action: "add_query", query: "Stores by region", from: "Store" });
  await tool("draft_query", { action: "add_step", query: "Stores by region", step: { op: "groupBy", keys: ["Region"], aggregates: [{ name: "Stores", op: "countRows", column: null }] } });
  await tool("draft_query", { action: "add_query", query: "Managers", table: { columns: [["Area", "String"], ["Manager", "String"]], rows: [["Europe", "Ada"]] } });
  const r = await tool("draft_query", { action: "add_step", query: "Stores by region", step: { op: "mergeQueries", query: "Managers", left: ["Region"], right: ["Area"], kind: "leftOuter", columns: ["Manager"] } });
  said = r.error ? r.text : "Drafted two new tables; press Apply.";
} else if (/\bslow\b/i.test(prompt)) {
  await tool("add_visual", { page: here(), type: "card", title: "Slow one", fields: { values: ["[Total Sales]"] } });
  await sleep(1500);
  await tool("add_visual", { page: here(), type: "card", title: "Slow two", fields: { values: ["[Total Sales]"] } });
  await sleep(4000);
  said = "Added two cards.";
} else if (/\bpeek\b/i.test(prompt)) {
  const r = await tool("distinct_values", { field: "'Store'[Region]" });
  said = r.error ? "I can't see the values." : `The regions are ${r.text}`;
} else if (/\blayout\b/i.test(prompt)) {
  await tool("describe_workspace", {});
  await tool("set_pane", { pane: "fields", place: "float", x: 60, y: 80 });
  await tool("split_view", { view: "model" });
  await tool("list_commands", {});
  await tool("hide_commands", { ids: ["align-left"] });
  said = "Floated the fields pane, put the model beside the report and hid Align left.";
} else if (/\bundraft\b/i.test(prompt)) {
  const steps = (await tool("describe_queries", { query: "Store" })).text.split("\n").filter((l) => /^ {2}\d+\. .*"sortRows"/.test(l));
  const index = Number(/^ {2}(\d+)\./.exec(steps.at(-1) ?? "")?.[1]);
  await tool("draft_query", { action: "remove_step", query: "Store", index });
  said = "Drafted taking the sort out; press Apply.";
} else if (/\bdraft\b/i.test(prompt)) {
  await tool("draft_query", { action: "add_step", query: "Store", step: { op: "sortRows", columns: [["Region", false]] } });
  said = "Drafted sorting Store by region; press Apply in the Agent pane.";
} else if (/\blook\b/i.test(prompt)) {
  const r = await tool("screenshot_page", { page: here() });
  // For the spec to look at too.
  if (lastImage && process.env.CHARTED_FAKE_AGENT_STATE) writeFileSync(join(dirname(process.env.CHARTED_FAKE_AGENT_STATE), "agent-saw.png"), Buffer.from(lastImage.data, "base64"));
  const png = lastImage && lastImage.mimeType === "image/png" ? Buffer.from(lastImage.data, "base64") : null;
  said = r.error ? "I can't see the page." : png && png.subarray(1, 4).toString() === "PNG" ? `I saw the page: a PNG of ${png.readUInt32BE(16)}×${png.readUInt32BE(20)} pixels.` : "I got no picture.";
} else if (/\brules\b/i.test(prompt)) {
  const given = /The project's instructions[^\n]*\n([\s\S]*)$/.exec(prompt)?.[1]?.trim();
  await tool("remember", { instruction: "Money in thousands" });
  said = given ? `I was given: ${given.split("\n")[0]}` : "I was given no instructions.";
} else if (/\bdelete\b/i.test(prompt)) {
  const r = await tool("page", { action: "remove", page: "Agent e2e" });
  said = r.error ? "I left the page." : "Removed the page.";
}
out({ type: "assistant", message: { content: [{ type: "text", text: said }] } });
out({ type: "result", subtype: "success", is_error: false, result: said, session_id: session, total_cost_usd: 0.0123, num_turns: 3 });
mcp.stdin.end();
process.exit(0);
