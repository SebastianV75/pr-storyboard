import { invoices, type Revision, size } from "@/lib/sample";

const INK = "#1d2329";
const MUTED = "#68737d";
const RULE = "#e4e8eb";
const BLUE = "#2b5f8f";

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
      <rect width={size.w} height={size.h} fill="#fff" />
      {t(28, 24, "Invoices", 21, 650, INK)}
      {after && (
        <>
          <rect x={csv} y="24" width="100" height="30" rx="6" fill={BLUE} />
          {t(csv + 50, 31, "Export CSV", 12.5, 500, "#fff", "middle")}
        </>
      )}
      {after === 1 && (
        <>
          <rect x="754.5" y="24.5" width="93" height="29" rx="5.5" fill="#fff" stroke="#ccd3d8" />
          {t(801, 31, "Export PDF", 12.5, 500, INK, "middle")}
        </>
      )}
      <rect x="28" y="70" width="92" height="26" rx="13" fill="#e6eef5" />
      {t(74, 75, "Unpaid  ×", 12, 500, BLUE, "middle")}
      <rect x="128" y="70" width="124" height="26" rx="13" fill="#e6eef5" />
      {t(190, 75, "Last 30 days  ×", 12, 500, BLUE, "middle")}
      {t(266, 75, "4 of 1,284 invoices", 12, 400, MUTED)}
      {t(28, 116, "Number", 11.5, 500, MUTED)}
      {t(170, 116, "Client", 11.5, 500, MUTED)}
      {t(468, 116, "Issued", 11.5, 500, MUTED)}
      {t(600, 116, "Status", 11.5, 500, MUTED)}
      {t(848, 116, "Amount", 11.5, 500, MUTED, "end")}
      {invoices.map(([number, client, day, amount], i) => {
        const y = 142 + i * 48;
        return (
          <g key={number}>
            <rect x="28" y={y} width="824" height="1" fill={RULE} />
            {t(28, y + 15, number, 13, 400, MUTED)}
            {t(170, y + 15, client, 13, 500, INK)}
            {t(468, y + 15, day, 13, 400, INK)}
            {t(600, y + 15, "Unpaid", 13, 400, "#9a5b13")}
            {t(848, y + 15, amount, 13, 400, INK, "end")}
          </g>
        );
      })}
      <rect x="28" y="334" width="824" height="1" fill={RULE} />
      {after && (
        <>
          <rect x="536.5" y="366.5" width="311" height="39" rx="7.5" fill="#f3f5f7" stroke="#dde2e6" />
          {t(550, 378, "invoices.csv", 13, 500, INK)}
          {t(834, 378, after === 1 ? "1,284 rows, 212 kB" : "4 rows, 1 kB", 13, 400, MUTED, "end")}
        </>
      )}
    </svg>
  );
}
