//! Whether a pull request touches something delicate: who may come in, stored data, money or how it is
//! put to work. Only the paths of its files tell, so finding nothing never means that it is safe.
//!
//! The rules were tried on 169 merged pull requests of 21 repositories. Words that also name something
//! else stay out on purpose: `token`, `session`, `role`, `checkout`, `subscription` and `policy`.

use serde::{Deserialize, Serialize};

/// The most delicate first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Zone {
    Auth,
    Database,
    Payments,
    Infra,
}

/// A zone, and what in it changes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Touch {
    pub zone: Zone,
    /// The first [`NAMED`] files.
    pub files: Vec<String>,
    /// How many there are.
    pub count: u32,
}

/// How much is known about the paths of a pull request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reading {
    /// Nothing: they were not asked for, or did not come.
    #[default]
    Unread,
    /// Some. There may be more zones in the rest.
    Part { read: u32, of: u32 },
    /// All, but some file has another name now and the one it had did not come.
    Renamed,
    All,
}

/// What a pull request touches, as far as its paths were read.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Touched {
    /// At most one for each zone, in their order.
    pub zones: Vec<Touch>,
    pub reading: Reading,
}

/// How many files of a zone are kept by name.
const NAMED: usize = 2;

/// Text, styles and pictures.
const PLAIN: &[&str] = &["md", "mdx", "rst", "txt", "adoc", "css", "scss", "less", "svg", "png", "jpg", "jpeg", "gif", "webp", "snap", "po", "pot"];
/// Folders with nothing that runs for people: tests, documentation, translations, and what others wrote.
#[rustfmt::skip]
const ASIDE: &[&str] = &[
    "test", "tests", "__tests__", "spec", "specs", "testing", "testdata", "fixtures", "fixture", "__snapshots__", "__mocks__", "mocks", "e2e", "cypress", "playwright",
    "docs", "doc", "documentation", "example", "examples", "samples", "locale", "locales", "i18n", "l10n", "lang", "translations",
    "generated", "__generated__", "vendor", "node_modules", "storybook", "stories", "seeder", "seeders", "seeds",
];

const INFRA_FOLDERS: &[&str] = &["terraform", "helm", "charts", "k8s", "kubernetes", "ansible", "deploy", "deployment", ".circleci"];
#[rustfmt::skip]
const INFRA_FILES: &[&str] = &[
    "jenkinsfile", "procfile", ".gitlab-ci.yml", "fly.toml", "vercel.json", "netlify.toml", "wrangler.toml", "wrangler.json", "wrangler.jsonc", "render.yaml", "render.yml",
    "kustomization.yaml", "kustomization.yml", "serverless.yaml", "serverless.yml", "pulumi.yaml", "pulumi.yml",
];
const MIGRATIONS: &[&str] = &["migrations", "migrate", "post_migrate", "modelmigration", "modelmigrations"];
const PAYMENTS: &[&str] = &["payment", "payments", "billing", "stripe", "paypal", "invoice", "invoices", "refund", "refunds", "payout", "payouts", "braintree", "adyen"];
#[rustfmt::skip]
const AUTH: &[&str] = &[
    "auth", "authn", "authz", "authentication", "authenticator", "authenticators", "authorization", "authorizer", "oauth", "oauth2", "oidc", "saml", "sso", "ldap",
    "login", "logout", "signin", "signup", "password", "passwords", "passkey", "passkeys", "webauthn", "2fa", "mfa", "totp", "otp", "jwt",
    "permission", "permissions", "rbac", "acl", "credential", "credentials",
];
/// Two words in a row, in the name of the same file or folder.
#[rustfmt::skip]
const AUTH_PAIRS: &[(&str, &str)] = &[
    ("sign", "in"), ("sign", "up"), ("log", "in"), ("two", "factor"), ("api", "key"), ("api", "keys"),
    ("access", "token"), ("access", "tokens"), ("refresh", "token"), ("sessions", "controller"),
];
const AUTH_FILES: &[&str] = &["firestore.rules", "storage.rules", "database.rules.json"];

/// The zones these files are in. A path counts for one at most.
pub fn touched<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<Touch> {
    tally(paths.into_iter().filter_map(|p| Some((zone(p)?, p))))
}

/// The same for files that may have had another name, given as the new one and the old one. Each
/// counts once, by the most delicate of the two.
pub fn touched_either<'a>(files: impl IntoIterator<Item = [Option<&'a str>; 2]>) -> Vec<Touch> {
    tally(files.into_iter().filter_map(|names| names.into_iter().flatten().filter_map(|p| Some((zone(p)?, p))).min_by_key(|(z, _)| *z)))
}

fn tally<'a>(files: impl Iterator<Item = (Zone, &'a str)>) -> Vec<Touch> {
    let mut found: Vec<Touch> = Vec::new();
    for (zone, path) in files {
        let at = found.iter().position(|t| t.zone == zone).unwrap_or_else(|| {
            found.push(Touch { zone, files: Vec::new(), count: 0 });
            found.len() - 1
        });
        let t = &mut found[at];
        t.count += 1;
        if t.files.len() < NAMED {
            t.files.push(path.to_owned());
        }
    }
    found.sort_by_key(|t| t.zone);
    found
}

fn zone(path: &str) -> Option<Zone> {
    let low = path.to_lowercase();
    let (folders, file) = path.rsplit_once('/').unwrap_or(("", path));
    let (low_folders, low_file) = low.rsplit_once('/').unwrap_or(("", &low));
    let within = |names: &[&str]| low_folders.split('/').any(|f| names.contains(&f));
    // What runs on GitHub counts whatever it is called: `test.yml` is a workflow like any other.
    if (low.starts_with(".github/workflows/") || low.starts_with(".github/actions/")) && !low.ends_with(".md") {
        return Some(Zone::Infra);
    }
    if aside(file) || within(ASIDE) || low_folders.split('/').any(|f| [".tests", ".test", ".integrationtest"].iter().any(|end| f.ends_with(end))) {
        return None;
    }
    if AUTH_FILES.contains(&file) || low.contains("app/policies/") {
        return Some(Zone::Auth);
    }
    if infra(low_file) || within(INFRA_FOLDERS) {
        return Some(Zone::Infra);
    }
    if file.ends_with(".sql") || file == "schema.prisma" || low.ends_with("db/schema.rb") || migrates(&low) {
        return Some(Zone::Database);
    }
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    let names: Vec<Vec<String>> = folders.split('/').chain([stem]).map(words).collect();
    let says = |list: &[&str]| names.iter().flatten().any(|w| list.contains(&w.as_str()));
    if says(PAYMENTS) {
        return Some(Zone::Payments);
    }
    let pair = || names.iter().flat_map(|n| n.windows(2)).any(|w| AUTH_PAIRS.contains(&(&w[0], &w[1])));
    (says(AUTH) || pair()).then_some(Zone::Auth)
}

/// Whether it is text, a picture, a test or something a program wrote, by its name alone.
fn aside(file: &str) -> bool {
    let Some((stem, end)) = file.rsplit_once('.') else { return file.starts_with("test_") };
    let ends = |all: &[&str]| all.iter().any(|e| stem.ends_with(e));
    let marked = [".", "_", "-"].iter().any(|m| ["test", "tests", "spec", "stories", "story"].iter().any(|w| stem.strip_suffix(w).is_some_and(|s| s.ends_with(m))));
    PLAIN.contains(&end.to_ascii_lowercase().as_str())
        || file.starts_with("test_")
        || file == "conftest.py"
        || file.contains(".generated.")
        || marked && !end.is_empty() && end.chars().all(|c| c.is_ascii_lowercase())
        || ["cs", "java", "kt", "php", "swift", "scala"].contains(&end) && ends(&["Test", "Tests"])
        || ["scala", "kt"].contains(&end) && ends(&["Spec"])
}

fn infra(file: &str) -> bool {
    let compose = file.starts_with("compose") || file.starts_with("docker-compose");
    INFRA_FILES.contains(&file)
        || file.starts_with("dockerfile")
        || [".dockerfile", ".tf", ".tfvars"].iter().any(|e| file.ends_with(e))
        || compose && [".yml", ".yaml"].iter().any(|e| file.ends_with(e))
}

/// A numbered step in a folder of migrations. What has no number there is the tool that runs them.
fn migrates(low: &str) -> bool {
    let mut rest = low;
    while let Some((folder, more)) = rest.split_once('/') {
        rest = more;
        if MIGRATIONS.contains(&folder) {
            return rest.contains(|c: char| c.is_ascii_digit());
        }
    }
    false
}

/// `InviteUsersPasswordManager` and `invite_users-password.manager` are the same words, but `author`
/// has no `auth` in it.
fn words(name: &str) -> Vec<String> {
    let c: Vec<char> = name.chars().collect();
    let mut all = vec![String::new()];
    for (i, &now) in c.iter().enumerate() {
        let before = i.checked_sub(1).map(|b| c[b]);
        let starts = now.is_ascii_uppercase()
            && before.is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b.is_ascii_uppercase() && c.get(i + 1).is_some_and(char::is_ascii_lowercase));
        if starts || !now.is_ascii_alphanumeric() {
            all.push(String::new());
        }
        if now.is_ascii_alphanumeric()
            && let Some(w) = all.last_mut()
        {
            w.push(now.to_ascii_lowercase());
        }
    }
    all.retain(|w| !w.is_empty());
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Paths of real pull requests, except the last ones of each group, which are made up.
    #[test]
    fn each_path_is_in_the_zone_it_belongs_to() {
        let auth = [
            "models/auth/access_token.go",
            "modules/setting/oauth2.go",
            "templates/shared/user/access_tokens.tmpl",
            "app/policies/admin/base_policy.rb",
            "apps/remix/app/components/forms/2fa/two-factor-code-dialog.tsx",
            "server/src/controllers/api-key.controller.ts",
            "bitwarden_license/src/Sso/Controllers/AccountController.cs",
            "web/src/routes/auth/login/+page.svelte",
            "routers/common/credential.go",
            "firestore.rules",
            "src/pages/SignIn.tsx",
        ];
        let database = [
            "db/migrate/20260318144837_add_invite_approval_bypass_permission.rb",
            "db/post_migrate/20261210182613_validate_status_foreign_key_on_preview_cards_statuses.rb",
            "modelmigration/v29/v390.go",
            "packages/prisma/migrations/20250217120859_add_session_fields/migration.sql",
            "packages/prisma/schema.prisma",
            "priv/repo/migrations/20261209150819_add_legacy_paddle_subscription_id.exs",
            "db/schema.rb",
            "migrations/0002_people.py",
        ];
        let payments = [
            "saleor/payment/models.py",
            "lib/plausible/teams/billing.ex",
            "src/Core/Billing/Services/Implementations/StripePaymentService.cs",
            "static/gsApp/views/invoiceDetails/index.tsx",
            // Who may pay is still about money.
            "src/payments/permissions.ts",
        ];
        let infra = [
            ".github/workflows/test.yml",
            ".github/actions/conditional/action.yml",
            "server/Dockerfile",
            "devenv/frontend-service/docker-compose.yaml",
            "Dockerfile.dev",
            "infra/main.tf",
            "deploy/run.sh",
            ".circleci/config.yml",
            "fly.toml",
        ];
        for (paths, want) in [(&auth[..], Zone::Auth), (&database, Zone::Database), (&payments, Zone::Payments), (&infra, Zone::Infra)] {
            for p in paths {
                assert_eq!(zone(p), Some(want), "{p}");
            }
        }
    }

    #[test]
    fn what_only_looks_delicate_is_not() {
        for p in [
            // Words that have one of ours inside.
            "app/models/author.rb",
            "src/transformers/models/llama/tokenizer_llama.py",
            "apps/web/routes/_authenticated.tsx",
            "crates/oauthority/src/lib.rs",
            // The ones left out on purpose.
            "src/tokens/color.json",
            "crates/git_ui/src/checkout.rs",
            "models/session.go",
            "lib/subscription.ex",
            // Tests, words, styles and what others wrote.
            "tests/sentry/api/test_login.py",
            "models/auth/access_token_test.go",
            "src/auth/login.spec.ts",
            "test/Core.Test/Auth/LoginTests.cs",
            "services/src/LoginTest.java",
            "src/Auth.Tests/Fakes.cs",
            "docs/auth.go",
            "SECURITY/permissions.md",
            "src/login.module.scss",
            "config/locales/auth.yml",
            "vendor/stripe/client.go",
            "db/seeds/001_people.sql",
            ".github/workflows/README.md",
            ".github/CODEOWNERS",
            // Runs migrations, but is not one.
            "db/migrate/runner.rb",
            "",
            "/",
            ".",
        ] {
            assert_eq!(zone(p), None, "{p}");
        }
    }

    #[test]
    fn names_are_split_into_whole_words() {
        for (name, want) in [("InviteUsersPassword", "invite users password"), ("two-factor_code.dialog", "two factor code dialog"), ("HTTPServer", "http server"), ("userID", "user id"), ("2fa", "2fa"), ("ñandú", "and"), ("", "")] {
            assert_eq!(words(name).join(" "), want, "{name}");
        }
    }

    #[test]
    fn zones_come_in_order_with_their_first_files() {
        let t = touched(["Dockerfile", "src/login.rs", "src/main.rs", "src/logout.rs", "src/password.rs", "schema.sql"]);
        let said: Vec<_> = t.iter().map(|t| (t.zone, t.files.join(" "), t.count)).collect();
        assert_eq!(said, [(Zone::Auth, "src/login.rs src/logout.rs".into(), 3), (Zone::Database, "schema.sql".into(), 1), (Zone::Infra, "Dockerfile".into(), 1)]);
        assert_eq!(touched([]), []);
    }
}
