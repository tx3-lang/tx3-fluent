//! The hosted store: users and the deployments each one selected, in the
//! SQLite file at `[store].sqlite_path`.
//!
//! A selection names a deployment: a registration slug and a TII profile. A
//! user's [`UserScope`] is the selections whose deployment is eligible in the
//! live catalog at the revision it was selected at. A selection whose
//! deployment has since changed revision is
//! [stale](SelectionStatus::UpdateRequired) and hides its tools until it is
//! selected again; one whose deployment is gone is
//! [removed](SelectionStatus::Removed). A revoked user sees no tools and
//! every call fails as `unauthorized`.
//!
//! The migrations under `crates/fluent-server/migrations` are embedded and
//! applied by [`Store::open`]. A change, whichever process makes it (the
//! site, or `fluent admin revoke`), takes effect on the user's next request.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Context;
use fluent_core::{Catalog, FluentError};
use futures_util::FutureExt;
use futures_util::future::BoxFuture;
use serde::Serialize;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions};

use crate::http::auth::Principal;
use crate::mcp::{Scoping, ToolScope};

/// How long a write waits for another connection's lock before failing.
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// The persistent store of users and their selections. Cloning shares the
/// connection pool.
#[derive(Clone)]
pub struct Store {
    pool: SqlitePool,
}

/// A user known to the store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, sqlx::FromRow)]
pub struct User {
    /// The OIDC subject.
    pub sub: String,
    /// The email the user last authenticated with, when the token had one.
    pub email: Option<String>,
    /// When the user was first seen, in Unix seconds.
    pub created_at: i64,
    /// When an operator revoked the user, in Unix seconds.
    pub revoked_at: Option<i64>,
}

impl User {
    /// Whether an operator revoked the user.
    pub fn is_revoked(&self) -> bool {
        self.revoked_at.is_some()
    }
}

/// A deployment a user selected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, sqlx::FromRow)]
pub struct Selection {
    /// The registration slug.
    pub slug: String,
    /// The TII profile.
    pub profile: String,
    /// The deployment's revision when it was selected.
    pub revision: String,
    /// When it was selected, in Unix seconds.
    pub selected_at: i64,
}

/// A selection against the live catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectionStatus {
    /// The deployment is live at the selected revision: its tools are in
    /// scope.
    Active,
    /// The deployment changed revision since it was selected; the user must
    /// select it again to see its tools.
    UpdateRequired,
    /// The deployment is no longer an eligible deployment of the catalog.
    Removed,
}

impl Selection {
    /// The deployment id, `{slug}/{profile}`.
    pub fn deployment_id(&self) -> String {
        fluent_core::registration::deployment_id(&self.slug, &self.profile)
    }

    /// Where this selection stands against `catalog`.
    pub fn status(&self, catalog: &Catalog) -> SelectionStatus {
        match catalog.deployment(&self.slug, &self.profile) {
            None => SelectionStatus::Removed,
            Some(deployment) if deployment.revision() == self.revision => SelectionStatus::Active,
            Some(_) => SelectionStatus::UpdateRequired,
        }
    }
}

/// Turns a deployment on or off for a user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Select<'a> {
    /// Select the deployment at `revision`, its current one.
    On {
        /// The deployment's revision in the live catalog.
        revision: &'a str,
    },
    /// Deselect the deployment.
    Off,
}

impl Store {
    /// Opens the database at `path`, creating the file when it is missing, and
    /// applies pending migrations. The directory must exist.
    pub async fn open(path: &Path) -> anyhow::Result<Store> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .busy_timeout(BUSY_TIMEOUT)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await
            .with_context(|| format!("opening the store {}", path.display()))?;
        sqlx::migrate!("./migrations")
            .run(&pool)
            .await
            .with_context(|| format!("migrating the store {}", path.display()))?;
        Ok(Store { pool })
    }

    /// Records that `sub` authenticated, with `email` when the token had one.
    /// Keeps the first-seen time and any revocation.
    pub async fn upsert_user(&self, sub: &str, email: Option<&str>) -> Result<User, FluentError> {
        sqlx::query_as(
            "INSERT INTO users (sub, email, created_at) VALUES (?1, ?2, ?3) \
             ON CONFLICT (sub) DO UPDATE SET email = COALESCE(excluded.email, users.email) \
             RETURNING sub, email, created_at, revoked_at",
        )
        .bind(sub)
        .bind(email)
        .bind(now())
        .fetch_one(&self.pool)
        .await
        .map_err(FluentError::internal)
    }

    /// The user `sub`, when the store knows them.
    pub async fn user(&self, sub: &str) -> Result<Option<User>, FluentError> {
        sqlx::query_as("SELECT sub, email, created_at, revoked_at FROM users WHERE sub = ?1")
            .bind(sub)
            .fetch_optional(&self.pool)
            .await
            .map_err(FluentError::internal)
    }

    /// The deployments `sub` selected, by slug then profile.
    pub async fn list_selections(&self, sub: &str) -> Result<Vec<Selection>, FluentError> {
        sqlx::query_as(
            "SELECT slug, profile, revision, selected_at FROM selections WHERE sub = ?1 \
             ORDER BY slug, profile",
        )
        .bind(sub)
        .fetch_all(&self.pool)
        .await
        .map_err(FluentError::internal)
    }

    /// Selects the deployment of registration `slug` on `profile` for `sub`,
    /// recording the user when they are new, or deselects it. Selecting again
    /// records the new revision.
    pub async fn set_selection(
        &self,
        sub: &str,
        slug: &str,
        profile: &str,
        select: Select<'_>,
    ) -> Result<(), FluentError> {
        let mut tx = self.pool.begin().await.map_err(FluentError::internal)?;
        match select {
            Select::On { revision } => {
                let at = now();
                sqlx::query(
                    "INSERT INTO users (sub, created_at) VALUES (?1, ?2) \
                     ON CONFLICT (sub) DO NOTHING",
                )
                .bind(sub)
                .bind(at)
                .execute(&mut *tx)
                .await
                .map_err(FluentError::internal)?;
                sqlx::query(
                    "INSERT INTO selections (sub, slug, profile, revision, selected_at) \
                     VALUES (?1, ?2, ?3, ?4, ?5) \
                     ON CONFLICT (sub, slug, profile) DO UPDATE \
                     SET revision = excluded.revision, selected_at = excluded.selected_at",
                )
                .bind(sub)
                .bind(slug)
                .bind(profile)
                .bind(revision)
                .bind(at)
                .execute(&mut *tx)
                .await
                .map_err(FluentError::internal)?;
            }
            Select::Off => {
                sqlx::query("DELETE FROM selections WHERE sub = ?1 AND slug = ?2 AND profile = ?3")
                    .bind(sub)
                    .bind(slug)
                    .bind(profile)
                    .execute(&mut *tx)
                    .await
                    .map_err(FluentError::internal)?;
            }
        }
        tx.commit().await.map_err(FluentError::internal)?;
        Ok(())
    }

    /// Revokes `sub`: they keep their selections but see no tools, and every
    /// call fails as `unauthorized`. Revoking an unknown subject records them
    /// as revoked; revoking twice keeps the first time.
    pub async fn revoke(&self, sub: &str) -> Result<User, FluentError> {
        let at = now();
        let user = sqlx::query_as(
            "INSERT INTO users (sub, created_at, revoked_at) VALUES (?1, ?2, ?2) \
             ON CONFLICT (sub) DO UPDATE SET revoked_at = COALESCE(users.revoked_at, ?2) \
             RETURNING sub, email, created_at, revoked_at",
        )
        .bind(sub)
        .bind(at)
        .fetch_one(&self.pool)
        .await
        .map_err(FluentError::internal)?;
        Ok(user)
    }

    /// Counts one request by `sub` on UTC day `day` (days since the Unix
    /// epoch) unless they already made `limit` that day. Returns the day's
    /// count including this request, or `None` when the quota is exhausted
    /// and nothing was counted. Forgets `sub`'s earlier days.
    pub async fn consume_quota(
        &self,
        sub: &str,
        day: i64,
        limit: u32,
    ) -> Result<Option<u32>, FluentError> {
        let mut tx = self.pool.begin().await.map_err(FluentError::internal)?;
        sqlx::query("DELETE FROM quota_usage WHERE sub = ?1 AND day < ?2")
            .bind(sub)
            .bind(day)
            .execute(&mut *tx)
            .await
            .map_err(FluentError::internal)?;
        // The conditional update leaves an exhausted row alone and returns
        // nothing, so the check and the increment are one statement.
        let count: Option<(u32,)> = sqlx::query_as(
            "INSERT INTO quota_usage (sub, day, count) VALUES (?1, ?2, 1) \
             ON CONFLICT (sub, day) DO UPDATE SET count = quota_usage.count + 1 \
             WHERE quota_usage.count < ?3 \
             RETURNING count",
        )
        .bind(sub)
        .bind(day)
        .bind(limit)
        .fetch_optional(&mut *tx)
        .await
        .map_err(FluentError::internal)?;
        tx.commit().await.map_err(FluentError::internal)?;
        Ok(count.map(|(count,)| count))
    }

    /// The scope of `sub` against `catalog`.
    pub fn scope_for(&self, sub: &str, catalog: &Arc<Catalog>) -> UserScope {
        UserScope {
            store: self.clone(),
            sub: sub.to_string(),
            catalog: Arc::clone(catalog),
        }
    }
}

/// The deployments one user selected that are live at the selected
/// revision; read from the store on every request.
pub struct UserScope {
    store: Store,
    sub: String,
    catalog: Arc<Catalog>,
}

impl UserScope {
    async fn active_deployments(&self) -> Result<Vec<String>, FluentError> {
        if self
            .store
            .user(&self.sub)
            .await?
            .is_some_and(|u| u.is_revoked())
        {
            return Err(FluentError::Unauthorized);
        }
        let selections = self.store.list_selections(&self.sub).await?;
        Ok(selections
            .into_iter()
            .filter(|s| s.status(&self.catalog) == SelectionStatus::Active)
            .map(|s| s.deployment_id())
            .collect())
    }
}

impl ToolScope for UserScope {
    fn visible_deployments(&self) -> BoxFuture<'_, Result<Vec<String>, FluentError>> {
        self.active_deployments().boxed()
    }
}

/// Per-user scopes: each request sees what its principal selected. A request
/// without a principal sees nothing.
pub struct UserScopes {
    store: Store,
    catalog: Arc<Catalog>,
}

impl UserScopes {
    /// Scopes requests to the selections in `store` against `catalog`.
    pub fn new(store: Store, catalog: Arc<Catalog>) -> UserScopes {
        UserScopes { store, catalog }
    }
}

impl Scoping for UserScopes {
    fn scope_for<'a>(
        &'a self,
        principal: Option<&'a Principal>,
    ) -> BoxFuture<'a, Result<Arc<dyn ToolScope>, FluentError>> {
        async move {
            let principal = principal.ok_or(FluentError::Unauthorized)?;
            self.store
                .upsert_user(&principal.sub, principal.email.as_deref())
                .await?;
            let scope: Arc<dyn ToolScope> =
                Arc::new(self.store.scope_for(&principal.sub, &self.catalog));
            Ok(scope)
        }
        .boxed()
    }
}

/// The current time in Unix seconds.
pub(crate) fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().expect("temp dir");
        let store = Store::open(&dir.path().join("fluent.sqlite"))
            .await
            .expect("open store");
        (dir, store)
    }

    #[tokio::test]
    async fn selections_are_set_replaced_and_cleared() {
        let (_dir, store) = store().await;
        for (slug, profile, revision) in [
            ("b", "preprod", "r1"),
            ("a", "preprod", "r1"),
            ("a", "mainnet", "r3"),
            ("a", "preprod", "r2"),
        ] {
            store
                .set_selection("alice", slug, profile, Select::On { revision })
                .await
                .unwrap();
        }
        let listed: Vec<(String, String)> = store
            .list_selections("alice")
            .await
            .unwrap()
            .into_iter()
            .map(|s| (s.deployment_id(), s.revision))
            .collect();
        assert_eq!(
            listed,
            [
                ("a/mainnet".into(), "r3".into()),
                ("a/preprod".into(), "r2".into()),
                ("b/preprod".into(), "r1".into())
            ]
        );

        store
            .set_selection("alice", "a", "preprod", Select::Off)
            .await
            .unwrap();
        assert_eq!(store.list_selections("alice").await.unwrap().len(), 2);
        assert!(store.list_selections("bob").await.unwrap().is_empty());
    }

    /// A v0.1.0 store, before the deployment migration: users, quota rows and
    /// selections keyed by registration slug.
    #[tokio::test]
    async fn the_deployment_migration_keeps_users_and_quotas_and_empties_selections() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("fluent.sqlite");
        {
            // The migrations v0.1.0 shipped, read from a copy of their files.
            let old = dir.path().join("v0.1.0-migrations");
            std::fs::create_dir(&old).unwrap();
            for name in [
                "20260928000000_users_and_selections.sql",
                "20260929000000_quota_usage.sql",
            ] {
                let source = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("migrations")
                    .join(name);
                std::fs::copy(source, old.join(name)).unwrap();
            }
            let options = SqliteConnectOptions::new()
                .filename(&path)
                .create_if_missing(true);
            let pool = SqlitePool::connect_with(options).await.unwrap();
            sqlx::migrate::Migrator::new(old.as_path())
                .await
                .unwrap()
                .run(&pool)
                .await
                .unwrap();
            sqlx::raw_sql(
                "INSERT INTO users (sub, created_at) VALUES ('alice', 1); \
                 INSERT INTO selections (sub, slug, revision, selected_at) \
                 VALUES ('alice', 'transfer_preprod', 'r1', 2); \
                 INSERT INTO quota_usage (sub, day, count) VALUES ('alice', 10, 3);",
            )
            .execute(&pool)
            .await
            .unwrap();
            pool.close().await;
        }

        let store = Store::open(&path).await.expect("migrate the old store");
        assert!(store.user("alice").await.unwrap().is_some());
        assert!(store.list_selections("alice").await.unwrap().is_empty());
        let quota: Vec<(i64, i64)> = sqlx::query_as("SELECT day, count FROM quota_usage")
            .fetch_all(&store.pool)
            .await
            .unwrap();
        assert_eq!(quota, [(10, 3)]);
    }

    #[tokio::test]
    async fn upsert_keeps_creation_revocation_and_a_known_email() {
        let (_dir, store) = store().await;
        let first = store.upsert_user("alice", Some("a@x")).await.unwrap();
        assert!(!first.is_revoked());
        let revoked = store.revoke("alice").await.unwrap();
        assert!(revoked.is_revoked());

        let again = store.upsert_user("alice", None).await.unwrap();
        assert_eq!(again.email.as_deref(), Some("a@x"));
        assert_eq!(again.created_at, first.created_at);
        assert_eq!(again.revoked_at, revoked.revoked_at);
    }

    #[tokio::test]
    async fn revoking_an_unknown_subject_records_it_revoked() {
        let (_dir, store) = store().await;
        assert!(store.user("mallory").await.unwrap().is_none());
        store.revoke("mallory").await.unwrap();
        assert!(store.user("mallory").await.unwrap().unwrap().is_revoked());
    }

    #[tokio::test]
    async fn quotas_count_per_subject_and_day_up_to_the_limit() {
        let (_dir, store) = store().await;
        assert_eq!(store.consume_quota("alice", 10, 2).await.unwrap(), Some(1));
        assert_eq!(store.consume_quota("alice", 10, 2).await.unwrap(), Some(2));
        assert_eq!(store.consume_quota("alice", 10, 2).await.unwrap(), None);
        assert_eq!(store.consume_quota("alice", 10, 2).await.unwrap(), None);
        assert_eq!(store.consume_quota("bob", 10, 2).await.unwrap(), Some(1));
        assert_eq!(store.consume_quota("alice", 11, 2).await.unwrap(), Some(1));

        let days: Vec<(i64,)> = sqlx::query_as("SELECT day FROM quota_usage WHERE sub = 'alice'")
            .fetch_all(&store.pool)
            .await
            .unwrap();
        assert_eq!(days, [(11,)]);
    }
}
