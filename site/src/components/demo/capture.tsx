import { invoices, paint, type Revision, size } from "@/lib/sample";

/** The invoices page before the pull request, or in one of its revisions. */
export function Capture({ after }: { after?: Revision }) {
  const csv = after === 1 ? 640 : 748;
  // The app places text by the top of its line box; SVG places it by the baseline.
  const t = (x: number, y: number, s: string, px: number, weight: number, fill: string, anchor = "start") => (
    <text x={x} y={y + px * 1.014} font-size={px} font-weight={weight} fill={fill} text-anchor={anchor}>
      {s}
    </text>
  );
  return (
    <svg
      viewBox={`0 0 ${size.w} ${size.h}`}
      className="block size-full font-sans tabular-nums select-none"
      aria-hidden="true"
      focusable="false"
    >
      <rect width={size.w} height={size.h} fill={paint.page} />
      {t(28, 24, "Invoices", 21, 650, paint.ink)}
      {after && (
        <>
          <rect x={csv} y="24" width="100" height="30" rx="6" fill={paint.accent} />
          {t(csv + 50, 31, "Export CSV", 12.5, 500, paint.page, "middle")}
        </>
      )}
      {after === 1 && (
        <>
          <rect x="754.5" y="24.5" width="93" height="29" rx="5.5" fill={paint.page} stroke={paint.edge} />
          {t(801, 31, "Export PDF", 12.5, 500, paint.ink, "middle")}
        </>
      )}
      <rect x="28" y="70" width="92" height="26" rx="13" fill={paint.chip} />
      {t(74, 75, "Unpaid  ×", 12, 500, paint.accent, "middle")}
      <rect x="128" y="70" width="124" height="26" rx="13" fill={paint.chip} />
      {t(190, 75, "Last 30 days  ×", 12, 500, paint.accent, "middle")}
      {t(266, 75, "4 of 1,284 invoices", 12, 400, paint.muted)}
      {t(28, 116, "Number", 11.5, 500, paint.muted)}
      {t(170, 116, "Client", 11.5, 500, paint.muted)}
      {t(468, 116, "Issued", 11.5, 500, paint.muted)}
      {t(600, 116, "Status", 11.5, 500, paint.muted)}
      {t(848, 116, "Amount", 11.5, 500, paint.muted, "end")}
      {invoices.map(([number, client, day, amount], i) => {
        const y = 142 + i * 48;
        return (
          <g key={number}>
            <rect x="28" y={y} width="824" height="1" fill={paint.rule} />
            {t(28, y + 15, number, 13, 400, paint.muted)}
            {t(170, y + 15, client, 13, 500, paint.ink)}
            {t(468, y + 15, day, 13, 400, paint.ink)}
            {t(600, y + 15, "Unpaid", 13, 400, paint.unpaid)}
            {t(848, y + 15, amount, 13, 400, paint.ink, "end")}
          </g>
        );
      })}
      <rect x="28" y="334" width="824" height="1" fill={paint.rule} />
      {after && (
        <>
          <rect x="536.5" y="366.5" width="311" height="39" rx="7.5" fill={paint.file} stroke={paint.fileEdge} />
          {t(550, 378, "invoices.csv", 13, 500, paint.ink)}
          {t(834, 378, after === 1 ? "1,284 rows, 212 kB" : "4 rows, 1 kB", 13, 400, paint.muted, "end")}
        </>
      )}
    </svg>
  );
}
