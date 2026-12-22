// The first sample pull request that comes with the app. Same words as src/data.rs, and the same
// coordinates as src/capture.rs.

export const pr = {
  repo: "harbor-web",
  id: 482,
  agent: "Claude Code",
  title: "Add CSV export to invoices",
  lines: "+16 −1",
  checks: ["CI passed", "E2E 14 of 14"],
  ask: [
    { text: "Let customers export their invoices as CSV. ", met: true },
    { text: "It should respect the filters they have on.", met: false },
    { text: " Only people with the billing role can use it.", met: true },
  ],
  findings: [
    {
      title: "The export ignores the active filters",
      place: "api/invoices/export.ts:12",
      request: "Apply the active invoice filters to the CSV export. Right now it exports every invoice.",
      label: "All 1,284 rows, not the 4 on screen",
      rect: [532, 362, 320, 48],
    },
    {
      title: "It adds a PDF export nobody asked for",
      place: "invoices/Toolbar.tsx:8",
      request: "Remove the PDF export. I only asked for CSV.",
      label: "Nobody asked for this",
      rect: [750, 22, 102, 34],
    },
  ],
} as const;

export const size = { w: 880, h: 420 };

export const invoices = [
  ["INV-2041", "Northwind Trading", "Dec 18", "$1,240.00"],
  ["INV-2038", "Fabrikam", "Dec 12", "$860.00"],
  ["INV-2031", "Contoso", "Dec 4", "$2,115.50"],
  ["INV-2027", "Tailspin Toys", "Nov 28", "$430.00"],
] as const;

/** What `twoup reply` prints: see `reply` in src/cli.rs. */
export function replyText(requests: string[] | null) {
  if (!requests) return "approved";
  return ["changes", ...requests.map((r) => r.replaceAll("\n", "\n  "))].join("\n");
}
