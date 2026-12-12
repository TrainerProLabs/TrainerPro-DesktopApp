// Frontend coverage: runs `npm run test:frontend`'s command with Node's
// coverage reporter, then reports line coverage across every frontend source
// module, counting modules no test loads as uncovered.
//
// Usage: npm run coverage:frontend
import { spawnSync } from "node:child_process";
import { appendFileSync, mkdirSync, readFileSync, readdirSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const REPOSITORY_ROOT = fileURLToPath(new URL("../../", import.meta.url));
const FRONTEND_ROOT = path.join(REPOSITORY_ROOT, "frontend");
const REPORT_DIRECTORY = path.join(REPOSITORY_ROOT, "target/coverage");
const LCOV_PATH = path.join(REPORT_DIRECTORY, "frontend.lcov");
const LOADER_PATH = fileURLToPath(new URL("./loader.mjs", import.meta.url));
const TEST_COMMAND_PREFIX = "node --test ";
const LARGEST_GAPS_SHOWN = 10;

const testCommand = JSON.parse(readFileSync(path.join(REPOSITORY_ROOT, "package.json"), "utf8")).scripts["test:frontend"];
if (!testCommand.startsWith(TEST_COMMAND_PREFIX)) {
  throw new Error(`test:frontend must start with "${TEST_COMMAND_PREFIX}" to run under coverage`);
}
mkdirSync(REPORT_DIRECTORY, { recursive: true });
const coverageCommand = [
  "node",
  `--import "${LOADER_PATH}"`,
  "--enable-source-maps",
  "--test",
  "--experimental-test-coverage",
  "--test-reporter=spec --test-reporter-destination=stdout",
  `--test-reporter=lcov --test-reporter-destination="${LCOV_PATH}"`,
  testCommand.slice(TEST_COMMAND_PREFIX.length),
].join(" ");
const run = spawnSync(coverageCommand, { cwd: REPOSITORY_ROOT, shell: true, stdio: "inherit" });
if (run.status !== 0) process.exit(run.status ?? 1);

const measured = new Map();
let current;
for (const line of readFileSync(LCOV_PATH, "utf8").split("\n")) {
  if (line.startsWith("SF:")) current = { file: path.resolve(REPOSITORY_ROOT, line.slice(3)), found: 0, hit: 0 };
  else if (line.startsWith("LF:")) current.found = Number(line.slice(3));
  else if (line.startsWith("LH:")) current.hit = Number(line.slice(3));
  else if (line === "end_of_record") measured.set(current.file, current);
}

const isSource = (name) => /\.tsx?$/.test(name) && !name.endsWith(".d.ts");
const sources = readdirSync(FRONTEND_ROOT, { recursive: true })
  .filter(isSource)
  .map((relative) => path.join(FRONTEND_ROOT, relative));
const rows = sources.map((file) => {
  const entry = measured.get(file);
  const found = entry?.found ?? readFileSync(file, "utf8").split("\n").length;
  return { file: path.relative(REPOSITORY_ROOT, file), found, hit: entry?.hit ?? 0, loaded: Boolean(entry) };
});
const found = rows.reduce((sum, row) => sum + row.found, 0);
const hit = rows.reduce((sum, row) => sum + row.hit, 0);
const percent = (part, whole) => (whole === 0 ? 100 : (100 * part) / whole).toFixed(1);
const loaded = rows.filter((row) => row.loaded).length;
const gaps = [...rows].sort((a, b) => b.found - b.hit - (a.found - a.hit)).slice(0, LARGEST_GAPS_SHOWN);

const total = `Frontend line coverage: ${percent(hit, found)}% (${hit}/${found} lines; tests load ${loaded} of ${rows.length} modules)`;
console.log(`\n${total}\nLargest gaps:`);
for (const row of gaps) console.log(`  ${percent(row.hit, row.found).padStart(5)}%  ${row.found - row.hit} missed  ${row.file}`);

if (process.env.GITHUB_STEP_SUMMARY) {
  const table = gaps.map((row) => `| \`${row.file}\` | ${percent(row.hit, row.found)}% | ${row.found - row.hit} |`).join("\n");
  appendFileSync(
    process.env.GITHUB_STEP_SUMMARY,
    `### ${total}\n\nReported only; no floor. Modules no test loads count every line as missed.\n\n| Largest gaps | Covered | Missed lines |\n| --- | ---: | ---: |\n${table}\n\n`,
  );
}
