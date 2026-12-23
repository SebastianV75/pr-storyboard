// The pull request in the demo. What Twoup does with it is what the app does today: the outlines are
// the ones `twoup add` finds in these captures, and the commands print what src/cli.rs prints.

export const pr = {
  repo: "harbor-web",
  id: 482,
  agent: "Claude Code",
  title: "Add CSV export to invoices",
  ask: "Let customers export their invoices as CSV. It should respect the filters they have on.",
  /** Written in the request box, so nobody has to type to see the answer arrive. */
  note: "Remove the PDF export, I only asked for CSV. And export the rows the filters leave, not all 1,284.",
} as const;

export type Revision = 1 | 2;

export const size = { w: 880, h: 420 };
/** The same pages on a narrow screen, where the capture draws them again. */
export const narrow = { w: 390, h: 420 };

export type Rect = readonly [x: number, y: number, w: number, h: number];

/** The parts that changed in each revision, as `[x, y, w, h]` and in the order of `changed` in src/shoot.rs. */
export const parts: Record<Revision, readonly Rect[]> = {
  1: [
    [536, 360, 312, 48],
    [640, 24, 208, 32],
  ],
  2: [
    [536, 360, 312, 48],
    [744, 24, 104, 32],
  ],
};

/** The colors of the page in the captures. It is the customer's page, so they are not Twoup's tokens. */
export const paint = {
  page: "#fff",
  ink: "#1d2329",
  muted: "#68737d",
  rule: "#e4e8eb",
  accent: "#2b5f8f",
  chip: "#e6eef5",
  edge: "#ccd3d8",
  unpaid: "#9a5b13",
  file: "#f3f5f7",
  fileEdge: "#dde2e6",
  series: ["#275d8c", "#79b8d1"],
  newSeries: ["#d9722e", "#7a4fc0"],
  backdrop: "#dfe4e8",
  phone: "#23282d",
  field: "#c3cbd1",
} as const;

export const invoices = [
  ["INV-2041", "Northwind Trading", "Dec 18", "$1,240.00"],
  ["INV-2038", "Fabrikam", "Dec 12", "$860.00"],
  ["INV-2031", "Contoso", "Dec 4", "$2,115.50"],
  ["INV-2027", "Tailspin Toys", "Nov 28", "$430.00"],
] as const;

/** The samples that show one before and after each, in the order of their buttons. */
export const looks = [
  {
    sample: "charts",
    label: "Charts upgrade",
    says: "The colors changed. You asked for the same look.",
    alt: "The revenue chart after the pull request. Business and Starter went from two blues to orange and purple.",
  },
  {
    sample: "picker",
    label: "Date picker",
    says: "Now it fits the screen.",
    alt: "A new invoice screen on a phone after the pull request. The calendar fits the screen, where before it was cut off at the right.",
  },
  {
    sample: "invoices",
    label: "CSV export",
    says: "A PDF export nobody asked for, and 1,284 rows.",
    alt: "The invoices page after the pull request. It has an Export CSV button and an Export PDF button that nobody asked for, and the file it exports has 1,284 rows.",
  },
] as const;

/** What `twoup reply` prints: see `reply` in src/cli.rs. */
export function replyText(request: string | null) {
  return request === null ? "approved" : `changes\n${request.replaceAll("\n", "\n  ")}`;
}

/** What `twoup add` prints: see `add` in src/cli.rs. */
export const added = (revision: Revision) =>
  `Added ${pr.repo} #${pr.id}, revision ${revision}. ${parts[revision].length} parts changed.`;

/** The diff of revision 1, from the sample in src/data.rs, with little context. */
export const diff: readonly (readonly ["file" | "gap" | "same" | "added" | "removed", string])[] = [
  ["file", "api/invoices/export.ts"],
  ["added", "import { toCsv } from '../csv'"],
  ["same", ""],
  ["same", "export async function listInvoices(req: Request) {"],
  ["same", "  const filters = parseFilters(req.url)"],
  ["same", "  return db.invoices.findMany({ where: filters })"],
  ["same", "}"],
  ["added", "export async function exportInvoices(req: Request) {"],
  ["added", "  await requireRole(req, 'billing')"],
  ["added", "  const rows = await db.invoices.findMany()"],
  ["added", "  return new Response(toCsv(rows), {"],
  ["added", "    headers: { 'content-type': 'text/csv' },"],
  ["added", "  })"],
  ["added", "}"],
  ["file", "invoices/Toolbar.tsx"],
  ["removed", "export function Toolbar({ filters }: Props) {"],
  ["added", "export function Toolbar({ filters, can }: Props) {"],
  ["gap", "  …"],
  ["added", "      {can('billing') && ("],
  ["added", "        <>"],
  ["added", "          <ExportCsv />"],
  ["added", "          <ExportPdf />"],
  ["added", "        </>"],
  ["added", "      )}"],
];
