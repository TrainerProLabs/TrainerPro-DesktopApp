// Draws the ride image: a 4:5 card with the TrainerPro lockup, the ride as a
// graph, and its totals. The type is Archivo, bundled so the image looks the
// same on every machine and offline.

import archivoUrl from "@fontsource-variable/archivo/files/archivo-latin-wdth-normal.woff2?url";
import type { ActivityRecording, ActivitySummary } from "./ipc";
import {
  GRAPH_HEIGHT_PX, GRAPH_WIDTH_PX, type Point, type RideImageModel, type RideImageStat, type WorkoutBlock,
  rideImageModel,
} from "./rideImage";

const IMAGE_WIDTH_PX = GRAPH_WIDTH_PX;
const IMAGE_HEIGHT_PX = 1350;
const MARGIN_PX = 64;
const CONTENT_WIDTH_PX = IMAGE_WIDTH_PX - 2 * MARGIN_PX;
const RIGHT_PX = IMAGE_WIDTH_PX - MARGIN_PX;

const BACKGROUND = "#0d1117";
const FOREGROUND = "#e6edf3";
const MUTED = "#8b949e";
const RULE = "#30363d";
const LOGO_BLUE = "#388bfd";
/** The Player's power line. */
const POWER = "#ffffff";
/** A lighter red than any zone, so it stands apart from the blocks. */
const HEART_RATE = "#ff7b72";
const OPEN_HATCH = "#8b949e";
const OPEN_OUTLINE = "#c9d1d9";

const HEADER_HEIGHT_PX = 200;
const MIDDLE_HEIGHT_PX = 980;
const MIDDLE_PADDING_PX = 40;
const FOOTER_TOP_PX = HEADER_HEIGHT_PX + MIDDLE_HEIGHT_PX;

/** The mark from `assets/icon/icon-master.svg`, in that file's coordinates. */
const LOGO_PX = 92;
const LOGO_GAP_PX = 22;
const LOGO_CENTER = 512;
const LOGO_RING_RADIUS = 302;
const LOGO_RING_WIDTH = 62;
const LOGO_BOLT = "M 566 288 L 414 566 L 506 566 L 458 748 L 626 452 L 528 452 Z";

const LINE_WIDTH_PX = 4;
/** A dark edge under each line keeps it readable on any zone. */
const LINE_EDGE_PX = 3;
const LINE_EDGE_OPACITY = 0.55;
const FTP_WIDTH_PX = 3;
const FTP_DASH_PX = [14, 12];
const BLOCK_OPACITY = 0.95;
const OPEN_HATCH_OPACITY = 0.45;
const OPEN_HATCH_WIDTH_PX = 8;
const OPEN_HATCH_STEP_PX = 32;
const OPEN_OUTLINE_WIDTH_PX = 3;
const OPEN_OUTLINE_DASH_PX = [12, 9];

/** The key sits above the graph. */
const KEY_HEIGHT_PX = 60;
const KEY_LINE_PX = 48;
const KEY_TEXT_GAP_PX = 16;
const KEY_ENTRY_GAP_PX = 44;

const TITLE_MIN_SCALE = 0.65;
const TITLE_SCALE_STEP = 0.05;
const ELLIPSIS = "…";

const FOOTER_RULE_PX = 2;
const FOOTER_PADDING_PX = 26;

/** Distance from the middle of a line of Archivo to its baseline, in ems. */
const BASELINE_FROM_MIDDLE_EM = 0.334;
const FALLBACK_FONTS = '-apple-system, "Segoe UI", sans-serif';

interface TextStyle {
  sizePx: number;
  lineHeightPx: number;
  weight: number;
  /** Archivo's width axis. */
  stretchPct: number;
  trackingEm?: number;
}

const WORDMARK: TextStyle = { sizePx: 60, lineHeightPx: 60, weight: 800, stretchPct: 105, trackingEm: -0.02 };
const DATE: TextStyle = { sizePx: 34, lineHeightPx: 34, weight: 500, stretchPct: 100 };
const TITLE: TextStyle = { sizePx: 84, lineHeightPx: 84, weight: 800, stretchPct: 85, trackingEm: -0.02 };
const KEY: TextStyle = { sizePx: 30, lineHeightPx: 30, weight: 500, stretchPct: 100 };

interface StatStyle {
  label: TextStyle;
  value: TextStyle;
  unit: TextStyle;
  gapPx: number;
  unitGapPx: number;
}

const HEADLINE_STAT: StatStyle = {
  label: { sizePx: 30, lineHeightPx: 36, weight: 500, stretchPct: 100 },
  value: { sizePx: 104, lineHeightPx: 104, weight: 800, stretchPct: 75 },
  unit: { sizePx: 48, lineHeightPx: 48, weight: 700, stretchPct: 75 },
  gapPx: 2,
  unitGapPx: 10,
};
const DETAIL_STAT: StatStyle = {
  label: { sizePx: 28, lineHeightPx: 34, weight: 500, stretchPct: 100 },
  value: { sizePx: 60, lineHeightPx: 62, weight: 800, stretchPct: 80 },
  unit: { sizePx: 32, lineHeightPx: 32, weight: 600, stretchPct: 80 },
  gapPx: 4,
  unitGapPx: 8,
};

const TEXT_STYLES = [
  WORDMARK, DATE, TITLE, KEY,
  ...[HEADLINE_STAT, DETAIL_STAT].flatMap(({ label, value, unit }) => [label, value, unit]),
];

/** Canvas cannot ask for a font width, so each width and weight in use is
    registered as a family of its own. */
const familyFor = ({ stretchPct, weight }: TextStyle) => `TrainerPro Ride Image ${stretchPct} ${weight}`;

let fontsReady: Promise<void> | null = null;

async function registerFonts(): Promise<void> {
  const response = await fetch(archivoUrl);
  if (!response.ok) throw new Error(`Could not load the image font (${response.status})`);
  const font = await response.arrayBuffer();
  const faces = new Map(TEXT_STYLES.map((style) => [familyFor(style), style]));
  await Promise.all([...faces].map(async ([family, { stretchPct, weight }]) => {
    const face = new FontFace(family, font, { stretch: `${stretchPct}%`, weight: String(weight) });
    document.fonts.add(await face.load());
  }));
}

function loadFonts(): Promise<void> {
  fontsReady ??= registerFonts().catch((error) => {
    fontsReady = null;
    throw error;
  });
  return fontsReady;
}

type Context = CanvasRenderingContext2D;

const scaled = (style: TextStyle, scale: number): TextStyle => ({
  ...style, sizePx: style.sizePx * scale, lineHeightPx: style.lineHeightPx * scale,
});

function setFont(ctx: Context, style: TextStyle): void {
  ctx.font = `${style.weight} ${style.sizePx}px "${familyFor(style)}", ${FALLBACK_FONTS}`;
  // Older WebKit has no canvas letter spacing; the text is then slightly looser.
  if ("letterSpacing" in ctx) ctx.letterSpacing = `${(style.trackingEm ?? 0) * style.sizePx}px`;
}

function textWidth(ctx: Context, text: string, style: TextStyle): number {
  setFont(ctx, style);
  return ctx.measureText(text).width;
}

function drawText(ctx: Context, text: string, x: number, baseline: number, style: TextStyle, color: string): void {
  setFont(ctx, style);
  ctx.fillStyle = color;
  ctx.fillText(text, x, baseline);
}

/** Baseline of a line of text whose line box starts at `top`. */
const baselineFrom = (top: number, style: TextStyle) =>
  top + style.lineHeightPx / 2 + style.sizePx * BASELINE_FROM_MIDDLE_EM;

function tracePath(ctx: Context, points: Point[]): void {
  points.forEach(([x, y], i) => (i === 0 ? ctx.moveTo(x, y) : ctx.lineTo(x, y)));
}

function drawHeader(ctx: Context, date: string): void {
  const middle = HEADER_HEIGHT_PX / 2;
  ctx.save();
  ctx.translate(MARGIN_PX + LOGO_PX / 2, middle);
  const scale = LOGO_PX / (2 * LOGO_RING_RADIUS + LOGO_RING_WIDTH);
  ctx.scale(scale, scale);
  ctx.translate(-LOGO_CENTER, -LOGO_CENTER);
  ctx.beginPath();
  ctx.arc(LOGO_CENTER, LOGO_CENTER, LOGO_RING_RADIUS, 0, 2 * Math.PI);
  ctx.strokeStyle = LOGO_BLUE;
  ctx.lineWidth = LOGO_RING_WIDTH;
  ctx.stroke();
  ctx.fillStyle = FOREGROUND;
  ctx.fill(new Path2D(LOGO_BOLT));
  ctx.restore();

  const wordmarkTop = middle - WORDMARK.lineHeightPx / 2;
  drawText(ctx, "TrainerPro", MARGIN_PX + LOGO_PX + LOGO_GAP_PX, baselineFrom(wordmarkTop, WORDMARK), WORDMARK, FOREGROUND);
  const dateTop = middle - DATE.lineHeightPx / 2;
  drawText(ctx, date, RIGHT_PX - textWidth(ctx, date, DATE), baselineFrom(dateTop, DATE), DATE, MUTED);
}

/** The title on one line, or on two of similar length. Null when it needs more. */
function titleLines(ctx: Context, title: string, style: TextStyle): string[] | null {
  const width = (text: string) => textWidth(ctx, text, style);
  if (width(title) <= CONTENT_WIDTH_PX) return [title];
  const words = title.split(/\s+/);
  const [best] = words.slice(1)
    .map((_, i) => [words.slice(0, i + 1).join(" "), words.slice(i + 1).join(" ")])
    .map((lines) => ({ lines, widest: Math.max(...lines.map(width)) }))
    .filter(({ widest }) => widest <= CONTENT_WIDTH_PX)
    .sort((a, b) => a.widest - b.widest);
  return best?.lines ?? null;
}

/** Shrinks a long title before cutting it off. */
function fitTitle(ctx: Context, title: string): { lines: string[]; style: TextStyle } {
  for (let scale = 1; scale >= TITLE_MIN_SCALE; scale -= TITLE_SCALE_STEP) {
    const style = scaled(TITLE, scale);
    const lines = titleLines(ctx, title, style);
    if (lines) return { lines, style };
  }
  const style = scaled(TITLE, TITLE_MIN_SCALE);
  const first = fittingLength(ctx, title, "", style);
  const rest = title.slice(first).trimStart();
  const second = fittingLength(ctx, rest, ELLIPSIS, style);
  const ending = second < rest.length ? ELLIPSIS : "";
  return { lines: [title.slice(0, first), rest.slice(0, second).trimEnd() + ending], style };
}

/** How much of `text` fits on one line, ending between words if it can. */
function fittingLength(ctx: Context, text: string, suffix: string, style: TextStyle): number {
  if (textWidth(ctx, text, style) <= CONTENT_WIDTH_PX) return text.length;
  let end = text.length - 1;
  while (end > 1 && textWidth(ctx, text.slice(0, end) + suffix, style) > CONTENT_WIDTH_PX) end -= 1;
  const space = text.lastIndexOf(" ", end);
  return space > 0 ? space : end;
}

function strokeLine(ctx: Context, points: Point[], color: string, widthPx: number, dash: number[] = []): void {
  ctx.save();
  ctx.strokeStyle = color;
  ctx.lineWidth = widthPx;
  ctx.lineJoin = "round";
  ctx.lineCap = dash.length > 0 ? "butt" : "round";
  ctx.setLineDash(dash);
  ctx.beginPath();
  tracePath(ctx, points);
  ctx.stroke();
  ctx.restore();
}

function drawMeasuredLines(ctx: Context, lines: Point[][], color: string): void {
  ctx.save();
  ctx.globalAlpha = LINE_EDGE_OPACITY;
  for (const line of lines) strokeLine(ctx, line, BACKGROUND, LINE_WIDTH_PX + 2 * LINE_EDGE_PX);
  ctx.restore();
  for (const line of lines) strokeLine(ctx, line, color, LINE_WIDTH_PX);
}

function drawBlock(ctx: Context, block: WorkoutBlock): void {
  ctx.save();
  ctx.globalAlpha = BLOCK_OPACITY;
  ctx.beginPath();
  tracePath(ctx, [[block.x0, GRAPH_HEIGHT_PX], ...block.top, [block.x1, GRAPH_HEIGHT_PX]]);
  ctx.closePath();
  if (block.open) {
    ctx.clip();
    drawOpenBlock(ctx, block);
  } else {
    ctx.fillStyle = block.color;
    ctx.fill();
  }
  ctx.restore();
}

/** Hatching inside a dashed outline, clipped to the block by the caller. */
function drawOpenBlock(ctx: Context, { x0, x1, top }: WorkoutBlock): void {
  ctx.save();
  ctx.globalAlpha = OPEN_HATCH_OPACITY;
  for (let x = x0; x < x1 + GRAPH_HEIGHT_PX; x += OPEN_HATCH_STEP_PX) {
    strokeLine(ctx, [[x, 0], [x - GRAPH_HEIGHT_PX, GRAPH_HEIGHT_PX]], OPEN_HATCH, OPEN_HATCH_WIDTH_PX);
  }
  ctx.restore();
  strokeLine(
    ctx, [[x0, GRAPH_HEIGHT_PX], ...top, [x1, GRAPH_HEIGHT_PX]],
    OPEN_OUTLINE, 2 * OPEN_OUTLINE_WIDTH_PX, OPEN_OUTLINE_DASH_PX,
  );
}

function drawKey(ctx: Context, model: RideImageModel, top: number): void {
  const baseline = baselineFrom(top, KEY);
  const middle = top + KEY.lineHeightPx / 2;
  let x = MARGIN_PX;
  const entry = (text: string, color: string, widthPx: number, dash?: number[]) => {
    strokeLine(ctx, [[x, middle], [x + KEY_LINE_PX, middle]], color, widthPx, dash);
    x += KEY_LINE_PX + KEY_TEXT_GAP_PX;
    drawText(ctx, text, x, baseline, KEY, FOREGROUND);
    x += textWidth(ctx, text, KEY) + KEY_ENTRY_GAP_PX;
  };
  if (model.powerLines.length > 0) entry("Power", POWER, LINE_WIDTH_PX);
  if (model.heartRateKey) entry(model.heartRateKey, HEART_RATE, LINE_WIDTH_PX);
  entry("FTP", MUTED, FTP_WIDTH_PX, FTP_DASH_PX);
}

function drawGraph(ctx: Context, model: RideImageModel, top: number): void {
  drawKey(ctx, model, top);
  ctx.save();
  ctx.translate(0, top + KEY_HEIGHT_PX);
  strokeLine(ctx, [[0, model.ftpY], [GRAPH_WIDTH_PX, model.ftpY]], MUTED, FTP_WIDTH_PX, FTP_DASH_PX);
  for (const block of model.blocks) drawBlock(ctx, block);
  drawMeasuredLines(ctx, model.heartRateLines, HEART_RATE);
  drawMeasuredLines(ctx, model.powerLines, POWER);
  ctx.restore();
}

const statHeight = ({ label, value, gapPx }: StatStyle) => label.lineHeightPx + gapPx + value.lineHeightPx;

/** A row of stats spread from margin to margin. */
function drawStats(ctx: Context, stats: RideImageStat[], top: number, style: StatStyle): void {
  const valueWidths = stats.map((stat) => textWidth(ctx, stat.value, style.value));
  const widths = stats.map((stat, i) => Math.max(
    textWidth(ctx, stat.label, style.label),
    valueWidths[i] + (stat.unit ? style.unitGapPx + textWidth(ctx, stat.unit, style.unit) : 0),
  ));
  const free = CONTENT_WIDTH_PX - widths.reduce((sum, width) => sum + width, 0);
  const gap = stats.length > 1 ? free / (stats.length - 1) : 0;
  const labelBaseline = baselineFrom(top, style.label);
  const valueBaseline = baselineFrom(top + style.label.lineHeightPx + style.gapPx, style.value);
  let x = MARGIN_PX;
  stats.forEach((stat, i) => {
    drawText(ctx, stat.label, x, labelBaseline, style.label, MUTED);
    drawText(ctx, stat.value, x, valueBaseline, style.value, FOREGROUND);
    if (stat.unit) drawText(ctx, stat.unit, x + valueWidths[i] + style.unitGapPx, valueBaseline, style.unit, MUTED);
    x += widths[i] + gap;
  });
}

function drawRideImage(ctx: Context, model: RideImageModel): void {
  ctx.fillStyle = BACKGROUND;
  ctx.fillRect(0, 0, IMAGE_WIDTH_PX, IMAGE_HEIGHT_PX);
  drawHeader(ctx, model.date);

  // Title, graph and totals share the middle with equal space between them.
  const { lines, style } = fitTitle(ctx, model.title);
  const titleHeight = lines.length * style.lineHeightPx;
  const totalsHeight = statHeight(HEADLINE_STAT);
  const top = HEADER_HEIGHT_PX + MIDDLE_PADDING_PX;
  const bottom = FOOTER_TOP_PX - MIDDLE_PADDING_PX;
  const gap = (bottom - top - titleHeight - KEY_HEIGHT_PX - GRAPH_HEIGHT_PX - totalsHeight) / 2;
  lines.forEach((line, i) =>
    drawText(ctx, line, MARGIN_PX, baselineFrom(top + i * style.lineHeightPx, style), style, FOREGROUND));
  drawGraph(ctx, model, top + titleHeight + gap);
  drawStats(ctx, model.headline, bottom - totalsHeight, HEADLINE_STAT);

  if (model.details.length > 0) {
    ctx.fillStyle = RULE;
    ctx.fillRect(MARGIN_PX, FOOTER_TOP_PX, CONTENT_WIDTH_PX, FOOTER_RULE_PX);
    drawStats(ctx, model.details, FOOTER_TOP_PX + FOOTER_RULE_PX + FOOTER_PADDING_PX, DETAIL_STAT);
  }
}

/** The finished image as base64 PNG bytes, ready for `save_ride_image`. */
export async function renderRideImage(summary: ActivitySummary, recording: ActivityRecording): Promise<string> {
  await loadFonts();
  const canvas = document.createElement("canvas");
  canvas.width = IMAGE_WIDTH_PX;
  canvas.height = IMAGE_HEIGHT_PX;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("Could not draw the ride image");
  drawRideImage(ctx, rideImageModel(summary, recording));
  return canvas.toDataURL("image/png").split(",")[1];
}
