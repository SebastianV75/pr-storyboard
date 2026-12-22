//! What the window shows, and sample pull requests. The samples are invented; real ones arrive
//! through the inbox folder.

use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    /// Sent in with its evidence, and not looked at yet.
    New,
    Decision,
    Ready,
    Agent,
    Merged,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Met {
    Yes,
    No,
    /// Something nobody asked for.
    Extra,
}

/// What an outlined part of a capture shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spot {
    /// The finding it belongs to.
    Finding(usize),
    /// The change did what was asked.
    Fine,
    /// It changed, and nobody has judged it yet.
    Changed,
}

/// The part of a capture worth looking at: `[x, y, w, h]` in capture units, and its label.
pub struct Mark {
    pub spot: Spot,
    pub rect: [f32; 4],
    pub label: &'static str,
}

/// Captures sent by an agent: where each image is, and its size.
pub struct Shots {
    /// Missing when the page is new.
    pub before: Option<(PathBuf, [u32; 2])>,
    pub after: (PathBuf, [u32; 2]),
    pub marks: Vec<Mark>,
}

#[derive(Clone, Copy)]
pub enum Capture {
    Invoices,
    DatePicker,
    Charts,
    Shots(&'static Shots),
}

#[derive(Clone, Copy)]
pub enum Evidence {
    Interface(Capture),
    /// A visible change that came without captures: the file it changes.
    NoCapture(&'static str),
    Performance(&'static Perf),
    Behavior,
    Code,
}

impl Evidence {
    pub fn name(&self) -> &'static str {
        match self {
            Evidence::Interface(_) | Evidence::NoCapture(_) => "Interface",
            Evidence::Performance(_) => "Performance",
            Evidence::Behavior => "Behavior",
            Evidence::Code => "Code",
        }
    }
}

pub struct Metric {
    pub name: &'static str,
    pub before: f32,
    pub after: f32,
    pub unit: &'static str,
    /// The finding this number belongs to.
    pub finding: Option<usize>,
    /// Higher is better, as with frames per second.
    pub up: bool,
}

pub struct Perf {
    pub title: &'static str,
    pub unit: &'static str,
    pub x_label: &'static str,
    pub xs: &'static [&'static str],
    pub before: &'static [f32],
    pub after: &'static [f32],
    pub top: f32,
    pub budget: Option<f32>,
    pub source: &'static str,
    pub metrics: &'static [Metric],
}

pub struct Finding {
    pub title: &'static str,
    pub place: &'static str,
    /// What gets sent to the agent.
    pub request: &'static str,
    /// Index into the PR's evidence.
    pub evidence: usize,
}

pub struct Pr {
    pub id: u32,
    pub repo: &'static str,
    pub agent: &'static str,
    pub age: &'static str,
    /// When it arrived, in seconds since 1970. Samples have a fixed `age` instead.
    pub added: Option<u64>,
    pub title: &'static str,
    /// The request in the person's own words; `false` marks the part that was not met.
    pub prompt: &'static [(&'static str, bool)],
    pub findings: &'static [Finding],
    pub results: &'static [(Met, &'static str, &'static str, &'static str)],
    /// (name, result, passed)
    pub checks: &'static [(&'static str, &'static str, bool)],
    pub undo: &'static str,
    pub evidence: &'static [Evidence],
    /// (path, before, after)
    pub code: &'static [(&'static str, &'static str, &'static str)],
    /// (file, line on the new side, finding)
    pub notes: &'static [(usize, u32, usize)],
    pub nitpicks: u32,
    pub working_on: Option<&'static str>,
    /// What the list says about it, when no one has reviewed it.
    pub note: Option<&'static str>,
}

impl Pr {
    /// Unique across repositories.
    pub fn key(&self) -> String {
        if self.added.is_some() {
            format!("{}-{}", self.repo, self.id)
        } else {
            self.id.to_string()
        }
    }

    /// Different for every PR and every revision of it, so nothing drawn for one is reused for
    /// another. PRs live as long as the program, so an address is never given out twice.
    pub fn uid(&'static self) -> usize {
        std::ptr::from_ref(self) as usize
    }

    pub fn age(&self) -> String {
        let Some(added) = self.added else {
            return self.age.into();
        };
        match crate::inbox::now().saturating_sub(added) / 60 {
            0 => "now".into(),
            m @ 1..60 => format!("{m}m"),
            m @ 60..1440 => format!("{}h", m / 60),
            m => format!("{}d", m / 1440),
        }
    }
}

/// Seconds until [`Pr::age`] reads differently for something this old.
pub fn next_age(secs: u64) -> u64 {
    let step = match secs {
        0..3600 => 60,
        3600..86400 => 3600,
        _ => 86400,
    };
    step - secs % step
}

pub const PRS: &[Pr] = &[
    Pr {
        id: 482,
        repo: "harbor-web",
        agent: "Claude Code",
        age: "12m",
        added: None,
        title: "Add CSV export to invoices",
        prompt: &[
            ("Let customers export their invoices as CSV. ", true),
            ("It should respect the filters they have on.", false),
            (" Only people with the billing role can use it.", true),
        ],
        findings: &[
            Finding {
                title: "The export ignores the active filters",
                place: "api/invoices/export.ts:12",
                request: "Apply the active invoice filters to the CSV export. Right now it exports every invoice.",
                evidence: 0,
            },
            Finding {
                title: "It adds a PDF export nobody asked for",
                place: "invoices/Toolbar.tsx:8",
                request: "Remove the PDF export. I only asked for CSV.",
                evidence: 0,
            },
        ],
        results: &[
            (
                Met::Yes,
                "Export invoices as CSV",
                "Button added to the invoices toolbar",
                "invoices/Toolbar.tsx",
            ),
            (
                Met::No,
                "Respect the active filters",
                "Exports all 1,284 invoices instead of the 4 shown",
                "api/invoices/export.ts",
            ),
            (
                Met::Yes,
                "Billing role only",
                "Hidden in the page and rejected by the server",
                "api/invoices/export.ts",
            ),
            (
                Met::Extra,
                "Not requested",
                "PDF export button",
                "invoices/Toolbar.tsx",
            ),
        ],
        checks: &[("CI", "passed", true), ("E2E", "14 of 14", true)],
        undo: "Safe to revert. No data changes.",
        evidence: &[Evidence::Interface(Capture::Invoices), Evidence::Code],
        code: &[
            (
                "api/invoices/export.ts",
                "import { db } from '../db'
import { requireRole } from '../auth'

export async function listInvoices(req: Request) {
  const filters = parseFilters(req.url)
  return db.invoices.findMany({ where: filters })
}
",
                "import { db } from '../db'
import { requireRole } from '../auth'
import { toCsv } from '../csv'

export async function listInvoices(req: Request) {
  const filters = parseFilters(req.url)
  return db.invoices.findMany({ where: filters })
}

export async function exportInvoices(req: Request) {
  await requireRole(req, 'billing')
  const rows = await db.invoices.findMany()
  return new Response(toCsv(rows), {
    headers: { 'content-type': 'text/csv' },
  })
}
",
            ),
            (
                "invoices/Toolbar.tsx",
                "export function Toolbar({ filters }: Props) {
  return (
    <div className=\"toolbar\">
      <Filters value={filters} />
    </div>
  )
}
",
                "export function Toolbar({ filters, can }: Props) {
  return (
    <div className=\"toolbar\">
      <Filters value={filters} />
      {can('billing') && (
        <>
          <ExportCsv />
          <ExportPdf />
        </>
      )}
    </div>
  )
}
",
            ),
        ],
        notes: &[(0, 12, 0), (1, 8, 1)],
        nitpicks: 19,
        working_on: None,
        note: None,
    },
    Pr {
        id: 317,
        repo: "harbor-api",
        agent: "Codex",
        age: "34m",
        added: None,
        title: "Move sessions to Redis",
        prompt: &[(
            "Store sessions in Redis so the API stops querying Postgres on every request.",
            true,
        )],
        findings: &[
            Finding {
                title: "Deploying this signs out every user",
                place: "src/session/store.ts:5",
                request: "Keep people signed in: fall back to the Postgres session when Redis has none, and copy it over.",
                evidence: 0,
            },
            Finding {
                title: "It permanently drops the sessions table",
                place: "migrations/0047_sessions.sql:1",
                request: "Do not drop the sessions table in this PR. Leave that for a later release.",
                evidence: 1,
            },
        ],
        results: &[
            (
                Met::Yes,
                "Store sessions in Redis",
                "New sessions are written with a 30-day expiry",
                "src/session/store.ts",
            ),
            (
                Met::Yes,
                "No Postgres query per request",
                "The session check reads only from Redis",
                "src/session/store.ts",
            ),
            (
                Met::Extra,
                "Not requested",
                "A migration that deletes the old table",
                "migrations/0047_sessions.sql",
            ),
        ],
        checks: &[("CI", "passed", true), ("E2E", "31 of 31", true)],
        undo: "Reverting does not bring the dropped table back.",
        evidence: &[Evidence::Performance(&SESSIONS), Evidence::Code],
        code: &[
            (
                "src/session/store.ts",
                "import { db } from '../db'

export async function getSession(id: string) {
  return db.sessions.findUnique({ where: { id } })
}
",
                "import { redis } from '../redis'

export async function getSession(id: string) {
  const raw = await redis.get(`session:${id}`)
  if (!raw) return null
  return JSON.parse(raw) as Session
}
",
            ),
            ("migrations/0047_sessions.sql", "", "DROP TABLE sessions;\n"),
        ],
        notes: &[(0, 5, 0), (1, 1, 1)],
        nitpicks: 22,
        working_on: None,
        note: None,
    },
    Pr {
        id: 320,
        repo: "harbor-api",
        agent: "Claude Code",
        age: "1h",
        added: None,
        title: "Retry failed webhooks",
        prompt: &[
            (
                "Retry failed webhooks up to 5 times with increasing delays. ",
                true,
            ),
            ("Never deliver the same event twice.", false),
        ],
        findings: &[Finding {
            title: "A slow receiver gets the same event twice",
            place: "src/webhooks/send.ts:9",
            request: "Prevent double delivery when a receiver times out: send a stable event ID and skip events already accepted.",
            evidence: 0,
        }],
        results: &[
            (
                Met::Yes,
                "Retry up to 5 times",
                "Stops after 5 attempts and marks the event failed",
                "src/webhooks/send.ts",
            ),
            (
                Met::Yes,
                "Increasing delays",
                "30 s, 2 min, 10 min, 1 h, 6 h",
                "src/webhooks/send.ts",
            ),
            (
                Met::No,
                "Never deliver twice",
                "A timeout counts as a failure, even if the receiver accepted",
                "src/webhooks/send.ts",
            ),
        ],
        checks: &[("CI", "passed", true), ("E2E", "8 of 9", false)],
        undo: "Safe to revert. The new column can stay.",
        evidence: &[Evidence::Behavior, Evidence::Code],
        code: &[(
            "src/webhooks/send.ts",
            "export async function send(event: Event, url: string) {
  await fetch(url, {
    method: 'POST',
    body: JSON.stringify(event),
  })
}
",
            "const DELAYS = [30, 120, 600, 3600, 21600]

export async function send(event: Event, url: string, attempt = 0) {
  const res = await fetch(url, {
    method: 'POST',
    body: JSON.stringify(event),
    signal: AbortSignal.timeout(10_000),
  }).catch(() => null)
  if (res?.ok) return
  if (attempt === DELAYS.length) return markFailed(event)
  await enqueue(event, url, attempt + 1, DELAYS[attempt])
}
",
        )],
        notes: &[(0, 9, 0)],
        nitpicks: 10,
        working_on: None,
        note: None,
    },
    Pr {
        id: 491,
        repo: "harbor-web",
        agent: "Codex",
        age: "2h",
        added: None,
        title: "Rewrite the empty projects page",
        prompt: &[(
            "The empty projects page is a dead end. Explain what a project is and add a button to create one.",
            true,
        )],
        findings: &[Finding {
            title: "It changes a page but shows no captures",
            place: "projects/Empty.tsx",
            request: "Attach before and after captures of the empty projects page.",
            evidence: 0,
        }],
        results: &[
            (
                Met::Yes,
                "Explain what a project is",
                "One sentence under the heading",
                "projects/Empty.tsx",
            ),
            (
                Met::Yes,
                "Button to create one",
                "Opens the existing form",
                "projects/Empty.tsx",
            ),
        ],
        checks: &[("CI", "passed", true), ("E2E", "14 of 14", true)],
        undo: "Safe to revert.",
        evidence: &[Evidence::NoCapture("projects/Empty.tsx"), Evidence::Code],
        code: &[(
            "projects/Empty.tsx",
            "export function Empty() {
  return <p>No projects</p>
}
",
            "export function Empty({ onCreate }: Props) {
  return (
    <section className=\"empty\">
      <h2>Group your work into projects</h2>
      <p>A project holds the invoices for one client.</p>
      <Button onClick={onCreate}>Create project</Button>
    </section>
  )
}
",
        )],
        notes: &[],
        nitpicks: 6,
        working_on: None,
        note: None,
    },
    Pr {
        id: 322,
        repo: "harbor-api",
        agent: "Cursor",
        age: "3h",
        added: None,
        title: "Speed up the invoice list",
        prompt: &[(
            "The invoice list is slow for big accounts. Make it faster without changing the response.",
            true,
        )],
        findings: &[],
        results: &[
            (
                Met::Yes,
                "Faster for big accounts",
                "A new index covers the account and date lookup",
                "migrations/0048_invoice_index.sql",
            ),
            (
                Met::Yes,
                "Same response",
                "Matches the recorded response exactly",
                "test/invoices.snapshot.ts",
            ),
        ],
        checks: &[("CI", "passed", true), ("E2E", "31 of 31", true)],
        undo: "Safe to revert. The index can be dropped at any time.",
        evidence: &[Evidence::Performance(&INVOICES), Evidence::Code],
        code: &[(
            "migrations/0048_invoice_index.sql",
            "",
            "CREATE INDEX CONCURRENTLY invoices_account_date
  ON invoices (account_id, issued_at DESC);
",
        )],
        notes: &[],
        nitpicks: 5,
        working_on: None,
        note: None,
    },
    Pr {
        id: 488,
        repo: "harbor-web",
        agent: "Cursor",
        age: "26m",
        added: None,
        title: "Fix date picker cut off on phones",
        prompt: &[(
            "On phones the date picker goes off the right edge. Make it fit.",
            true,
        )],
        findings: &[],
        results: &[(
            Met::Yes,
            "Date picker fits on phones",
            "Fits every width from 320 px up",
            "ui/DatePicker.tsx",
        )],
        checks: &[("CI", "passed", true), ("E2E", "14 of 14", true)],
        undo: "Safe to revert.",
        evidence: &[Evidence::Interface(Capture::DatePicker), Evidence::Code],
        code: &[(
            "ui/DatePicker.tsx",
            "const style = {
  position: 'absolute',
  left: anchor.left,
  width: 320,
}
",
            "const style = {
  position: 'absolute',
  left: Math.min(anchor.left, viewport.width - WIDTH - 12),
  width: Math.min(WIDTH, viewport.width - 24),
}
",
        )],
        notes: &[],
        nitpicks: 6,
        working_on: None,
        note: None,
    },
    Pr {
        id: 493,
        repo: "harbor-web",
        agent: "Claude Code",
        age: "4h",
        added: None,
        title: "Upgrade the charts library",
        prompt: &[
            ("Upgrade the charts library to v5. ", true),
            ("Charts should look the same as before.", false),
        ],
        findings: &[
            Finding {
                title: "Chart colors changed after the upgrade",
                place: "charts/theme.ts:2",
                request: "Keep the old series colors.",
                evidence: 0,
            },
            Finding {
                title: "The reports bundle grows by 52 kB",
                place: "package.json",
                request: "Import only the chart types we use so the reports bundle stays near 212 kB.",
                evidence: 1,
            },
        ],
        results: &[
            (
                Met::Yes,
                "Upgrade to v5",
                "All 6 charts run on v5",
                "package.json",
            ),
            (
                Met::No,
                "Charts look the same",
                "Series use the new library defaults",
                "charts/theme.ts",
            ),
        ],
        checks: &[("CI", "passed", true), ("E2E", "14 of 14", true)],
        undo: "Safe to revert.",
        evidence: &[
            Evidence::Interface(Capture::Charts),
            Evidence::Performance(&CHARTS),
            Evidence::Code,
        ],
        code: &[(
            "charts/theme.ts",
            "export const theme = {
  series: ['#275d8c', '#79b8d1'],
  radius: 2,
}
",
            "export const theme = createTheme({
  // v5 picks series colors
  radius: 2,
})
",
        )],
        notes: &[(0, 2, 0)],
        nitpicks: 8,
        working_on: Some("Keep the old series colors."),
        note: None,
    },
];

pub const INVOICES: Perf = Perf {
    title: "Response time by account size",
    unit: "ms",
    x_label: "invoices",
    xs: &["1k", "5k", "10k", "20k", "30k", "40k", "50k"],
    before: &[38.0, 96.0, 182.0, 340.0, 505.0, 672.0, 840.0],
    after: &[31.0, 38.0, 46.0, 58.0, 71.0, 84.0, 95.0],
    top: 900.0,
    budget: Some(200.0),
    source: "p95 in CI, 200 requests per size",
    metrics: &[
        Metric {
            name: "Typical request",
            before: 410.0,
            after: 52.0,
            unit: "ms",
            finding: None,
            up: false,
        },
        Metric {
            name: "Slowest 5%",
            before: 840.0,
            after: 95.0,
            unit: "ms",
            finding: None,
            up: false,
        },
        Metric {
            name: "Rows read per request",
            before: 50_000.0,
            after: 50.0,
            unit: "",
            finding: None,
            up: false,
        },
        Metric {
            name: "Saving an invoice",
            before: 4.1,
            after: 4.6,
            unit: "ms",
            finding: None,
            up: false,
        },
    ],
};

pub const SESSIONS: Perf = Perf {
    title: "Session check by load",
    unit: "ms",
    x_label: "requests/s",
    xs: &["100", "200", "400", "600", "800", "1,000", "1,200"],
    before: &[9.0, 11.0, 16.0, 24.0, 37.0, 52.0, 71.0],
    after: &[2.0, 2.0, 2.2, 2.4, 2.8, 3.3, 4.0],
    top: 80.0,
    budget: None,
    source: "p95 in staging, 60 s per step",
    metrics: &[
        Metric {
            name: "Session check, slowest 5%",
            before: 71.0,
            after: 4.0,
            unit: "ms",
            finding: None,
            up: false,
        },
        Metric {
            name: "Postgres queries per request",
            before: 1.0,
            after: 0.0,
            unit: "",
            finding: None,
            up: false,
        },
        Metric {
            name: "People still signed in after deploy",
            before: 12_480.0,
            after: 0.0,
            unit: "",
            finding: Some(0),
            up: false,
        },
    ],
};

pub const CHARTS: Perf = Perf {
    title: "Reports page draw time",
    unit: "ms",
    x_label: "points per chart",
    xs: &["100", "500", "1k", "2k", "5k", "10k"],
    before: &[8.0, 14.0, 22.0, 39.0, 88.0, 171.0],
    after: &[7.0, 10.0, 13.0, 19.0, 34.0, 58.0],
    top: 180.0,
    budget: None,
    source: "median of 30 runs in CI",
    metrics: &[
        Metric {
            name: "Draw 10k points",
            before: 171.0,
            after: 58.0,
            unit: "ms",
            finding: None,
            up: false,
        },
        Metric {
            name: "Reports bundle",
            before: 212.0,
            after: 264.0,
            unit: "kB",
            finding: Some(1),
            up: false,
        },
        Metric {
            name: "Memory on the page",
            before: 48.0,
            after: 41.0,
            unit: "MB",
            finding: None,
            up: false,
        },
    ],
};
