// The report in the website's lead story, made the way an agent makes one: a schema and
// nothing else goes in, and charted's own agent tools (`charted mcp`) build the page on the
// made-up rows. No AI runs here: the calls are written down, so that every retake gives the
// same page. site.shots.ts takes the pictures.
import { spawn, spawnSync } from "node:child_process";
import { createInterface } from "node:readline";

export const SCHEMA = `CREATE TABLE dbo.dim_date (
  date_key int PRIMARY KEY, full_date date,
  year int, month_name varchar(12), month_number int
);
CREATE TABLE dbo.service (
  service_id int PRIMARY KEY, code varchar(8),
  service varchar(20) CHECK (service IN (
    'Check-up', 'Physio', 'Dental', 'Eye test', 'Vaccine'))
);
CREATE TABLE dbo.clinic (
  clinic_id int PRIMARY KEY,
  region varchar(20) CHECK (region IN (
    'North', 'South', 'East', 'West'))
);
CREATE TABLE dbo.visit (
  visit_id int PRIMARY KEY,
  date_key int REFERENCES dbo.dim_date (date_key),
  service_id int REFERENCES dbo.service (service_id),
  clinic_id int REFERENCES dbo.clinic (clinic_id),
  status varchar(20) CHECK (status IN (
    'Attended', 'Moved', 'Cancelled', 'Missed')),
  amount_billed decimal(12,2),
  days_waited int
);
`;

const PAGE = "Clinic visits";
const YEAR = "'dim_date'[year]";
const before = (m: string) => `CALCULATE ( ${m}, FILTER ( ALL ( dim_date ), dim_date[year] = MAX ( dim_date[year] ) - 1 ) )`;
const measures: [name: string, dax: string, format: string][] = [
  ["Visits", "COUNTROWS ( visit )", "#,0"],
  ["Fees", "SUM ( visit[amount_billed] )", "$#,0"],
  ["Average fee", "DIVIDE ( [Fees], [Visits] )", "$#,0"],
  ["Days waited", "AVERAGE ( visit[days_waited] )", "0.0"],
  ["Fees the year before", "CALCULATE ( [Fees], FILTER ( ALL ( dim_date[year] ), dim_date[year] = MAX ( dim_date[year] ) - 1 ) )", "$#,0"],
  ["Visits growth", `VAR y = ${before("[Visits]")} RETURN DIVIDE ( [Visits] - y, y )`, "+0.0%;-0.0%"],
  ["Fees growth", `VAR y = ${before("[Fees]")} RETURN DIVIDE ( [Fees] - y, y )`, "+0.0%;-0.0%"],
  ["Average growth", `VAR y = ${before("[Average fee]")} RETURN DIVIDE ( [Average fee] - y, y )`, "+0.0%;-0.0%"],
  ["Days growth", `VAR y = ${before("[Days waited]")} RETURN DIVIDE ( [Days waited] - y, y )`, "+0.0%;-0.0%"],
];

/** The page, on a 12 px grid inside 24 px margins (1280 by 720). */
function visuals(year: number) {
  const outlined = { show: false, border: true };
  const flat = { show: false, border: false };
  const at = (x: number, y: number, width: number, height: number) => ({ x, y, width, height });
  const card = (i: number, title: string, value: string, change: string, units: string, direction = "high") => ({
    type: "card",
    title,
    fields: { values: [`[${value}]`], delta: [`[${change}]`] },
    position: at(24 + i * 311, 96, 299, 108),
    format: { title: { show: false }, callout: { fontSize: 30, align: "left", displayUnits: units }, label: { show: true, position: "above" }, delta: { label: "vs the year before", direction } },
  });
  return [
    { type: "textbox", position: at(24, 20, 700, 64), format: { text: { content: `# Clinic visits\n${year} against the year before. Every number here is made up.`, fontSize: 13 }, background: flat } },
    { type: "slicer", title: "Region", fields: { field: ["'clinic'[region]"] }, position: at(900, 20, 172, 64), format: { slicer: { style: "dropdown" }, selection: { search: false }, background: flat } },
    { type: "slicer", title: "Status", fields: { field: ["'visit'[status]"] }, position: at(1084, 20, 172, 64), format: { slicer: { style: "dropdown" }, selection: { search: false }, background: flat } },
    card(0, "Visits", "Visits", "Visits growth", "auto"),
    card(1, "Fees", "Fees", "Fees growth", "auto"),
    card(2, "Average fee", "Average fee", "Average growth", "none"),
    card(3, "Days waited", "Days waited", "Days growth", "none", "low"),
    { type: "lineChart", title: "Fees by month", fields: { category: ["'dim_date'[month_name]"], values: ["[Fees]", "[Fees the year before]"] }, position: at(24, 216, 742, 240), format: { lines: { width: 2 }, background: outlined } },
    { type: "barChart", title: "Fees by service", fields: { category: ["'service'[service]"], values: ["[Fees]"] }, position: at(778, 216, 478, 240), format: { legend: { show: false }, dataLabels: { show: true }, valueAxis: { show: false, gridlines: false }, background: outlined } },
    { type: "donutChart", title: "Visits by status", fields: { legend: ["'visit'[status]"], values: ["[Visits]"] }, position: at(24, 468, 478, 228), format: { dataLabels: { content: "percent" }, background: outlined } },
    { type: "matrix", title: "Fees by region and service", fields: { rows: ["'clinic'[region]"], columns: ["'service'[service]"], values: ["[Fees]"] }, position: at(514, 468, 742, 228), format: { background: outlined } },
  ];
}

/** Starts a project from the schema in `into` and builds the page. Gives the project's folder. */
export async function buildClinic(bin: string, into: string, log: (line: string) => void = () => {}): Promise<string> {
  const made = spawnSync(bin, ["start-from-schema", "-", "--name", "Clinic visits", "--into", into, "--json"], { input: SCHEMA, encoding: "utf8" });
  if (made.status !== 0) throw new Error(made.stderr || made.stdout);
  const project = (JSON.parse(made.stdout) as { project: string }).project;
  const server = spawn(bin, ["mcp", "--project", project], { stdio: ["pipe", "pipe", "inherit"] });
  const lines = createInterface({ input: server.stdout })[Symbol.asyncIterator]();
  let id = 0;
  const call = async (method: string, params: unknown) => {
    server.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: ++id, method, params })}\n`);
    return JSON.parse((await lines.next()).value as string).result;
  };
  const tool = async (name: string, args: unknown): Promise<string> => {
    const r = await call("tools/call", { name, arguments: args });
    const text = r.content[0].text as string;
    if (r.isError) throw new Error(`${name}: ${text}`);
    log(`${name}: ${text}`);
    return text;
  };
  await call("initialize", { protocolVersion: "2025-06-18" });
  await tool("describe_model", {});
  for (const [name, expression, format] of measures) await tool("measure", { action: "add", table: "visit", name, expression, format });
  await tool("column", { action: "update", table: "dim_date", name: "month_name", sort_by: "month_number" });
  await tool("page", { action: "add", name: PAGE, index: 0 });
  // The last whole year, so that the line has twelve months.
  const year = new Date().getFullYear() - 1;
  await tool("set_filter", { scope: "page", target: PAGE, field: YEAR, filter: { kind: "basic", values: [String(year)] } });
  for (const v of visuals(year)) await tool("add_visual", { page: PAGE, ...v });
  await tool("update_visual", { visual: "Fees by service", sort: { field: "[Fees]", descending: true } });
  await tool("describe_report", {});
  server.stdin.end();
  await new Promise((done) => server.once("exit", done));
  return project;
}
