import { cn } from "cn";
import type { ComponentChildren } from "preact";
import { ChangedMark } from "@/components/demo/changed-part";
import { invoices, narrow, paint, parts, type Rect, type Revision, size } from "@/lib/sample";

/** The sample pages of src/capture.rs, and the file that one of them exports. */
export type Sample = "invoices" | "file" | "charts" | "picker";

interface Props {
  sample?: Sample;
  /** Without it, the page before the pull request. Otherwise, one of its revisions. */
  after?: Revision;
  /** Outlines what changed. With "uncover", each outline appears when the line uncovers it. */
  outline?: boolean | "uncover";
  /** Says what changed, for who can't see it. Without it, a page is skipped. */
  alt?: string;
  /** For the file: what a section draws instead of its numbers, such as ones that roll. */
  rows?: ComponentChildren;
  kb?: ComponentChildren;
  className?: string;
}

/**
 * A sample page, or the file, as wide as what holds it. Under 600 px it is drawn again for a narrow
 * page, so a phone doesn't get a slice of a wide one. Both are in the HTML, and CSS shows one.
 */
export function Capture({ sample = "invoices", after, outline, alt, rows, kb, className }: Props) {
  if (sample === "file") return <Exported after={after} rows={rows} kb={kb} className={className} />;
  const picker = sample === "picker";
  const drawings = [size, narrow].map(({ w, h }) => {
    const small = w === narrow.w;
    return (
      <svg
        key={w}
        viewBox={`0 0 ${picker ? phones[small ? 1 : 0].w + 20 : w} ${h}`}
        preserveAspectRatio="xMidYMin meet"
        className={cn("size-full font-sans tabular-nums select-none", small ? "hidden @max-wide-capture:block" : "block @max-wide-capture:hidden")}
        aria-hidden="true"
        focusable="false"
      >
        {picker ? pickerPage(phones[small ? 1 : 0], after, outline) : pages[sample](w, after, outline)}
      </svg>
    );
  });
  return (
    <div
      role={alt ? "img" : undefined}
      aria-label={alt}
      aria-hidden={alt ? undefined : true}
      className={cn("@container size-full", className)}
      style={{ background: picker ? paint.backdrop : paint.page }}
    >
      {/* What changed is at the right edge of the phone, where a line can't show both sides of it. So
          each side has its own phone, on its side of where Look's line rests: at 31% and at 81%. */}
      {picker ? <div className={cn("relative h-full w-19/50", after ? "left-31/50" : "left-3/25")}>{drawings}</div> : drawings}
    </div>
  );
}

type Draw = (width: number, after?: Revision, outline?: Props["outline"]) => ComponentChildren;

// The app places text by the top of its line box; SVG places it by the baseline.
const t = (x: number, y: number, s: string, px: number, weight: number, fill: string, anchor = "start") => (
  <text x={x} y={y + px * 1.014} font-size={px} font-weight={weight} fill={fill} text-anchor={anchor}>
    {s}
  </text>
);

const marks = (rects: readonly Rect[], outline: Props["outline"]) =>
  outline && rects.map((rect) => <ChangedMark key={rect.join()} rect={rect} uncover={outline === "uncover"} />);

const invoicePage: Draw = (width, after, outline) => {
  const small = width < size.w;
  const pad = small ? 16 : 28;
  // As in src/capture.rs, the wide page ends a little before its rules do.
  const end = width - (small ? pad : 32);
  // The buttons stand at the right end: CSV moves over when the PDF one goes.
  const csv = end - (after === 1 ? 208 : 100);
  // Narrow enough that the line at its rest uncovers its middle on the widest phone.
  const toast = small ? 200 : 312;
  const columns = [pad, pad + (width - 2 * pad) * 0.172, pad + (width - 2 * pad) * 0.534, pad + (width - 2 * pad) * 0.694];
  // A narrow notice says only the rows, so the line at its rest doesn't cut the number in two.
  const [rows, kB] = after === 1 ? ["1,284 rows", "212 kB"] : ["4 rows", "1 kB"];
  const file = small ? rows : `${rows}, ${kB}`;
  return (
    <>
      {t(pad, 24, "Invoices", 21, 650, paint.ink)}
      {after && (
        <>
          <rect x={csv} y="24" width="100" height="30" rx="6" fill={paint.accent} />
          {t(csv + 50, 31, "Export CSV", 12.5, 500, paint.page, "middle")}
        </>
      )}
      {after === 1 && (
        <>
          <rect x={end - 93.5} y="24.5" width="93" height="29" rx="5.5" fill={paint.page} stroke={paint.edge} />
          {t(end - 47, 31, "Export PDF", 12.5, 500, paint.ink, "middle")}
        </>
      )}
      <rect x={pad} y="70" width="92" height="26" rx="13" fill={paint.chip} />
      {t(pad + 46, 75, "Unpaid  ×", 12, 500, paint.accent, "middle")}
      <rect x={pad + 100} y="70" width={small ? 116 : 124} height="26" rx="13" fill={paint.chip} />
      {t(pad + (small ? 158 : 162), 75, "Last 30 days  ×", 12, 500, paint.accent, "middle")}
      {small ? t(pad + 230, 75, "4 of 1,284", 12, 400, paint.muted) : t(266, 75, "4 of 1,284 invoices", 12, 400, paint.muted)}
      {small ? (
        t(pad, 116, "Client", 11.5, 500, paint.muted)
      ) : (
        <>
          {t(columns[0], 116, "Number", 11.5, 500, paint.muted)}
          {t(columns[1], 116, "Client", 11.5, 500, paint.muted)}
          {t(columns[2], 116, "Issued", 11.5, 500, paint.muted)}
          {t(columns[3], 116, "Status", 11.5, 500, paint.muted)}
        </>
      )}
      {t(end, 116, "Amount", 11.5, 500, paint.muted, "end")}
      {invoices.map(([number, client, day, amount], i) => {
        const y = 142 + i * 48;
        return (
          <g key={number}>
            <rect x={pad} y={y} width={width - 2 * pad} height="1" fill={paint.rule} />
            {small ? (
              <>
                {t(pad, y + 7, client, 13, 500, paint.ink)}
                {t(pad, y + 25, `${number}, ${day}`, 11, 400, paint.muted)}
              </>
            ) : (
              <>
                {t(columns[0], y + 15, number, 13, 400, paint.muted)}
                {t(columns[1], y + 15, client, 13, 500, paint.ink)}
                {t(columns[2], y + 15, day, 13, 400, paint.ink)}
                {t(columns[3], y + 15, "Unpaid", 13, 400, paint.unpaid)}
              </>
            )}
            {t(end, y + 15, amount, 13, 400, paint.ink, "end")}
          </g>
        );
      })}
      <rect x={pad} y="334" width={width - 2 * pad} height="1" fill={paint.rule} />
      {after && (
        <>
          {/* The browser's download notice. */}
          <rect x={end - toast + 0.5} y="366.5" width={toast - 1} height="39" rx="7.5" fill={paint.file} stroke={paint.fileEdge} />
          {t(end - toast + 14, 378, "invoices.csv", 13, 500, paint.ink)}
          {t(end - 14, 378, file, 13, 400, paint.muted, "end")}
          {marks(
            small
              ? [[end - toast, 360, toast, 48], after === 1 ? [end - 208, 24, 208, 32] : [end - 104, 24, 104, 32]]
              : parts[after],
            outline,
          )}
        </>
      )}
    </>
  );
};

const chartPage: Draw = (width, after, outline) => {
  const small = width < size.w;
  const [business, starter] = after ? paint.newSeries : paint.series;
  const end = width - 28;
  // On a narrow page the legend is stacked at the right, past where the line rests.
  const [x, y] = small ? [270, 22] : [556, 30];
  const second = small ? [x, y + 22] : [x + 96, y];
  const step = (end - 82) / 8;
  const bar = small ? step * 0.34 : 30;
  const values = [[92, 58], [118, 66], [109, 81], [146, 88], [172, 96], [163, 120], [205, 131], [238, 142]];
  const months = ["May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
  return (
    <>
      {t(28, 24, "Revenue by plan", 19, 650, paint.ink)}
      <rect x={x} y={y + 3} width="11" height="11" rx="3" fill={business} />
      {t(x + 18, y, "Business", 12.5, 400, paint.ink)}
      <rect x={second[0]} y={second[1] + 3} width="11" height="11" rx="3" fill={starter} />
      {t(second[0] + 18, second[1], "Starter", 12.5, 400, paint.ink)}
      {!small && t(744, 30, "Last 8 months", 12.5, 400, paint.muted)}
      {["$80k", "$60k", "$40k", "$20k", "$0"].map((label, i) => (
        <g key={label}>
          <rect x="66" y={88 + i * 68} width={end - 66} height="1" fill={paint.rule} />
          {t(56, 80 + i * 68, label, 11, 400, paint.muted, "end")}
        </g>
      ))}
      {values.map(([a, b], i) => {
        const left = small ? 74 + i * step : 90 + i * 96;
        return (
          <g key={months[i]}>
            <rect x={left} y={360 - a} width={bar} height={a} rx="3" fill={business} />
            <rect x={left + bar + 4} y={360 - b} width={bar} height={b} rx="3" fill={starter} />
            {t(left + (small ? bar + 2 : 32), 372, months[i], small ? 11 : 11.5, 400, paint.muted, "middle")}
          </g>
        );
      })}
      {after && marks([small ? [264, 21, 96, 40] : [540, 24, 312, 30]], outline)}
    </>
  );
};

const pages = { invoices: invoicePage, charts: chartPage };

/** The wide phone is the app's; the narrow one has a smaller calendar. Each pair is before and after. */
const phones = [
  { w: 300, cell: [40, 36], left: [96, 14] },
  { w: 180, cell: [26, 22], left: [60, 3] },
] as const;

const pickerPage = ({ w, cell: cells, left: lefts }: (typeof phones)[number], after?: Revision, outline?: Props["outline"]) => {
  const [x, y, side] = [10, 24, after ? 1 : 0];
  const cell = cells[side];
  const left = lefts[side];
  const top = y + 128;
  // Taller than any stage, so the phone is always cut off at the bottom, like a cropped capture.
  const tall = size.h * 2;
  return (
    <>
      <rect x={x - 8} y={y - 8} width={w + 16} height={tall} rx="34" fill={paint.phone} />
      <rect x={x} y={y} width={w} height={tall} rx="27" fill={paint.page} />
      {t(x + 20, y + 26, "New invoice", 18, 650, paint.ink)}
      {t(x + 20, y + 64, "Due date", 12, 500, paint.muted)}
      <rect x={x + 20.5} y={y + 84.5} width={w - 41} height="35" rx="6.5" fill="none" stroke={paint.field} />
      {t(x + 32, y + 94, "Mar 17, 2027", 13, 400, paint.ink)}
      {/* A nested picture cuts what leaves it, as the screen of the phone does. */}
      <svg x={x} y={top} width={w} height={size.h - top}>
        <rect x={left + 0.5} y="2.5" width={cell * 7 + 19} height="261" rx="9.5" fill={paint.page} stroke={paint.field} />
        {t(left + 16, 16, "March 2027", 13.5, 600, paint.ink)}
        {[..."MTWTFSS"].map((day, i) => (
          <g key={i}>{t(left + 10 + (i + 0.5) * cell, 46, day, 11, 500, paint.muted, "middle")}</g>
        ))}
        {Array.from({ length: 31 }, (_, i) => {
          const center = left + 10 + ((i % 7) + 0.5) * cell;
          const row = 68 + Math.floor(i / 7) * 36;
          const dot = Math.min(30, cell);
          return (
            <g key={i}>
              {i === 16 && <rect x={center - dot / 2} y={row + (30 - dot) / 2} width={dot} height={dot} rx={dot / 2} fill={paint.accent} />}
              {t(center, row + 6.5, String(i + 1), 13, 400, i === 16 ? paint.page : paint.ink, "middle")}
            </g>
          );
        })}
      </svg>
      {after && marks([[x + 5, 150, w - 10, 270]], outline)}
    </>
  );
};

/** The file the button gives. Its numbers are text, so a section can roll them. */
function Exported({ after = 1, rows, kb, className }: Pick<Props, "after" | "rows" | "kb" | "className">) {
  return (
    <div className={cn("@container flex size-full items-center px-page", className)} style={{ background: paint.page, color: paint.ink }}>
      <div
        className="flex w-full items-center justify-between gap-x-6 gap-y-1 rounded-block border px-6 py-5 type-title tabular-nums @max-wide-capture:flex-col @max-wide-capture:items-stretch @max-wide-capture:px-4"
        style={{ background: paint.file, borderColor: paint.fileEdge }}
      >
        <span className="font-medium">invoices.csv</span>
        {/* At the right at any width, where the line shows the file of the pull request. */}
        <span className="font-normal @max-wide-capture:text-right">
          <span className="whitespace-nowrap">{rows ?? (after === 1 ? "1,284" : "4")} rows,</span>{" "}
          <span className="whitespace-nowrap">{kb ?? (after === 1 ? "212" : "1")} kB</span>
        </span>
      </div>
    </div>
  );
}
