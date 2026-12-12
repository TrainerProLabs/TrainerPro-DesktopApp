// Rust coverage: runs the workspace tests with the simulator feature under
// cargo-llvm-cov and fails if line coverage drops below the committed floor.
//
// Usage: npm run coverage:rust   (requires `cargo install cargo-llvm-cov`)
//
// Raise RUST_LINE_FLOOR_PERCENT in the pull request that earns it. Lower it
// only with a stated reason, such as deleting well-tested code.
import { spawnSync } from "node:child_process";
import { appendFileSync, mkdirSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const RUST_LINE_FLOOR_PERCENT = 86;

// BLE drivers that only run against physical hardware. They remain a manual
// gate (docs/ROADMAP.md) and are excluded rather than tested through mocks of
// the platform Bluetooth stack.
const HARDWARE_ONLY_FILES = [
  "crates/tp-ble/src/ftms_trainer_connection.rs",
  "crates/tp-ble/src/ble_heart_rate_connection.rs",
  "crates/tp-ble/src/zwift_ride_connection.rs",
];

const REPOSITORY_ROOT = fileURLToPath(new URL("../../", import.meta.url));
const REPORT_DIRECTORY = path.join(REPOSITORY_ROOT, "target/coverage");
const SUMMARY_PATH = path.join(REPORT_DIRECTORY, "rust-summary.json");
const LARGEST_GAPS_SHOWN = 10;

const escapeRegex = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
mkdirSync(REPORT_DIRECTORY, { recursive: true });
const run = spawnSync(
  "cargo",
  [
    "llvm-cov",
    "--workspace",
    "--features", "tp-app/simulator",
    "--ignore-filename-regex", HARDWARE_ONLY_FILES.map(escapeRegex).join("|"),
    "--json", "--summary-only",
    "--output-path", SUMMARY_PATH,
  ],
  { cwd: REPOSITORY_ROOT, stdio: "inherit" },
);
if (run.status !== 0) process.exit(run.status ?? 1);

const report = JSON.parse(readFileSync(SUMMARY_PATH, "utf8")).data[0];
const { count, covered, percent } = report.totals.lines;
const rows = report.files.map((file) => ({
  file: path.relative(REPOSITORY_ROOT, file.filename),
  count: file.summary.lines.count,
  covered: file.summary.lines.covered,
}));
const gaps = rows.sort((a, b) => b.count - b.covered - (a.count - a.covered)).slice(0, LARGEST_GAPS_SHOWN);
const ratio = (part, whole) => (whole === 0 ? 100 : (100 * part) / whole).toFixed(1);
const passed = percent >= RUST_LINE_FLOOR_PERCENT;

const total = `Rust line coverage: ${percent.toFixed(2)}% (${covered}/${count} lines; floor ${RUST_LINE_FLOOR_PERCENT}%)`;
console.log(`\n${total}\nLargest gaps:`);
for (const row of gaps) console.log(`  ${ratio(row.covered, row.count).padStart(5)}%  ${row.count - row.covered} missed  ${row.file}`);

if (process.env.GITHUB_STEP_SUMMARY) {
  const table = gaps.map((row) => `| \`${row.file}\` | ${ratio(row.covered, row.count)}% | ${row.count - row.covered} |`).join("\n");
  appendFileSync(
    process.env.GITHUB_STEP_SUMMARY,
    `### ${passed ? "" : "❌ "}${total}\n\nExcludes hardware-only BLE drivers. Floor in \`tools/coverage/rust.mjs\`.\n\n| Largest gaps | Covered | Missed lines |\n| --- | ---: | ---: |\n${table}\n\n`,
  );
}
if (!passed) {
  console.error(`Rust line coverage ${percent.toFixed(2)}% is below the floor of ${RUST_LINE_FLOOR_PERCENT}%.`);
  process.exit(1);
}
