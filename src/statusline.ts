/**
 * Claude Code status bar (Nerd Font icons). Claude Code runs this after each message and sends the session as JSON
 * on stdin; it prints two lines:
 *   project · git branch · model · effort · thinking
 *   context bar · 5h limit · 7d limit · cost · time
 * Kept apart from cli.ts so it starts fast: it runs often. Works the same on Windows, Mac and Linux (no bash, no jq).
 */
import { basename, relative } from "node:path";

type Json = Record<string, any>;

const esc = (rgb: string) => `\x1b[38;2;${rgb}m`;
const RST = "\x1b[0m";
const BOLD = "\x1b[1m";
const BLUE = esc("122;162;247");
const CYAN = esc("125;207;255");
const PURPLE = esc("187;154;247");
const GREEN = esc("158;206;106");
const YELLOW = esc("224;175;104");
const RED = esc("247;118;142");
const ORANGE = esc("255;158;100");
const GREY = esc("86;95;137");
const FG = esc("192;202;245");
const SEP = ` ${GREY}│${RST} `;

const I = {
  folder: "\u{F07B}",
  branch: "\u{E0A0}",
  model: "\u{F06A9}",
  bolt: "\u{F0E7}",
  brain: "\u{F09D1}",
  ctx: "\u{F1C0}",
  clock: "\u{F017}",
  cal: "\u{F073}",
  cost: "\u{F155}",
  timer: "\u{F252}",
};

const num = (v: unknown): number => {
  const n = Number(v);
  return Number.isFinite(n) ? n : 0;
};

const pctColor = (p: number) => (p >= 80 ? RED : p >= 50 ? YELLOW : GREEN);

function bar(p: number, width: number): string {
  const full = Math.round((Math.min(p, 100) * width) / 100);
  return `${pctColor(p)}${"█".repeat(full)}${GREY}${"░".repeat(width - full)}${RST}`;
}

const human = (n: number) => (n >= 1e6 ? `${(n / 1e6).toFixed(1)}M` : n >= 1e3 ? `${Math.round(n / 1e3)}k` : `${n}`);

/** Seconds since 1970 -> "2h10m" or "3d4h" from now. */
function untilReset(at: unknown): string {
  if (at === undefined || at === null || at === "") return "";
  const s = Math.max(0, Math.floor(num(at) - Date.now() / 1000));
  if (s >= 86400) return `${Math.floor(s / 86400)}d${Math.floor((s % 86400) / 3600)}h`;
  if (s >= 3600) return `${Math.floor(s / 3600)}h${String(Math.floor((s % 3600) / 60)).padStart(2, "0")}m`;
  return `${Math.floor(s / 60)}m`;
}

function git(cwd: string, args: string[]): string {
  try {
    const r = Bun.spawnSync(["git", "-C", cwd, "--no-optional-locks", ...args], { stdout: "pipe", stderr: "ignore" });
    return r.exitCode === 0 ? r.stdout.toString().trim() : "";
  } catch {
    return "";
  }
}

function limit(label: string, icon: string, window: Json | undefined): string {
  if (window?.used_percentage === undefined || window.used_percentage === null) return "";
  const p = Math.floor(num(window.used_percentage));
  const reset = untilReset(window.resets_at);
  return `${SEP}${FG}${icon} ${label}${RST} ${bar(p, 6)} ${pctColor(p)}${p}%${RST}${reset ? ` ${GREY}↻${reset}${RST}` : ""}`;
}

export function render(d: Json): string {
  const proj: string = d.workspace?.project_dir ?? d.cwd ?? "";
  const cwd: string = d.workspace?.current_dir ?? d.cwd ?? "";

  // Line 1: where you are and which brain is working.
  let line1 = `${BLUE}${BOLD}${I.folder} ${basename(proj) || "~"}${RST}`;
  const sub = proj && cwd ? relative(proj, cwd) : "";
  if (sub && !sub.startsWith("..")) line1 += `${GREY}/${sub.replace(/\\/g, "/")}${RST}`;

  const branch = cwd ? git(cwd, ["branch", "--show-current"]) : "";
  if (branch) {
    const dirty = git(cwd, ["status", "--porcelain"]) ? `${YELLOW}*` : "";
    line1 += `${SEP}${PURPLE}${I.branch} ${branch}${dirty}${RST}`;
  }
  line1 += `${SEP}${CYAN}${I.model} ${d.model?.display_name ?? d.model?.id ?? "?"}${RST}`;

  const effort: string = d.effort?.level ?? "";
  if (effort) {
    const [n, color] = ({ low: [1, GREEN], medium: [2, GREEN], high: [3, YELLOW], xhigh: [4, ORANGE], max: [5, RED] } as Record<string, [number, string]>)[effort] ?? [0, FG];
    line1 += `${SEP}${color}${I.bolt} ${effort} ${"●".repeat(n)}${"○".repeat(5 - n)}${RST}`;
  }
  if (d.thinking?.enabled === true) line1 += ` ${PURPLE}${I.brain}${RST}`;

  // Line 2: how much room is left, and what it costs.
  const ctx = Math.floor(num(d.context_window?.used_percentage));
  let line2 = `${FG}${I.ctx} ctx${RST} ${bar(ctx, 12)} ${pctColor(ctx)}${BOLD}${ctx}%${RST}`;
  const size = num(d.context_window?.context_window_size);
  if (size > 0) line2 += ` ${GREY}${human(num(d.context_window?.total_input_tokens))}/${human(size)}${RST}`;
  line2 += limit("5h", I.clock, d.rate_limits?.five_hour);
  line2 += limit("7d", I.cal, d.rate_limits?.seven_day);
  line2 += `${SEP}${YELLOW}${I.cost}${num(d.cost?.total_cost_usd).toFixed(2)}${RST}`;

  const mins = Math.floor(num(d.cost?.total_duration_ms) / 60000);
  line2 += `${SEP}${GREY}${I.timer} ${mins >= 60 ? `${Math.floor(mins / 60)}h${mins % 60}m` : `${mins}m`}${RST}`;
  const added = num(d.cost?.total_lines_added);
  const removed = num(d.cost?.total_lines_removed);
  if (added + removed > 0) line2 += ` ${GREEN}+${added}${RST}${GREY}/${RST}${RED}-${removed}${RST}`;

  return `${line1}\n${line2}\n`;
}

if (import.meta.main) {
  let data: Json = {};
  try {
    data = JSON.parse(await Bun.stdin.text());
  } catch {
    // No or bad input: still print a bar rather than nothing.
  }
  process.stdout.write(render(data));
}
