//! `Tenancy`: the PHP package's tenancy service, `DatabaseConfig`, the database managers and the
//! database jobs.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use laravel::config::database::{ConnectionConfig, Database, Source};
use laravel::db::Migrations;
use laravel::model::create;
use serde_json::{Map, Value};

use crate::config::{self, TenancyConfig};
use crate::error::{TenantCouldNotBeIdentified, TenantDatabaseError};
use crate::events::{DatabaseCreated, DatabaseDeleted, DatabaseMigrated, TenancyEnded, TenancyInitialized};
use crate::models::{INTERNAL_PREFIX, Tenant};

const TENANT_KEY: &str = "laravel_tenancy.tenant";

static TENANT_MIGRATIONS: OnceLock<Arc<Migrations>> = OnceLock::new();

pub(crate) fn set_tenant_migrations(migrations: Arc<Migrations>) {
    let _ = TENANT_MIGRATIONS.set(migrations);
}

/// The tenancy service: PHP's `Tenancy` class and `tenancy()` helper.
pub struct Tenancy;

impl Tenancy {
    /// Runs `work` on the central connection, as PHP's `CentralConnection` models do.
    pub async fn central<F: Future>(work: F) -> F::Output {
        laravel::db::using_connection(config::current().central_connection_name(), work).await
    }

    /// Creates a tenant with a UUID key, or `id`, and custom attributes; then, with the default
    /// settings, creates and migrates its database: `Tenant::create()` and the `TenantCreated`
    /// pipeline.
    ///
    /// # Errors
    ///
    /// Fails when a query, the database creation or a migration fails.
    pub async fn create_tenant(id: Option<String>, data: Map<String, Value>) -> laravel::Result<Tenant> {
        let id = id.unwrap_or_else(|| laravel::str::uuid().to_string());
        let tenant = Self::central(async {
            create!(Tenant {
                id,
                data: Some(Value::Object(data))
            })
            .await
        })
        .await?;
        let config = config::current();
        if config.create_database {
            Self::create_database(&tenant).await?;
        }
        if config.migrate_database {
            Self::migrate_database(&tenant).await?;
        }
        Ok(tenant)
    }

    /// Deletes a tenant and, with the default settings, its database: `$tenant->delete()` and the
    /// `TenantDeleted` pipeline.
    ///
    /// # Errors
    ///
    /// Fails when a query or the database deletion fails.
    pub async fn delete_tenant(tenant: Tenant) -> laravel::Result<()> {
        let config = config::current();
        let copy = tenant.clone();
        Self::central(async move { tenant.delete().await }).await?;
        if config.delete_database {
            Self::delete_database(&copy).await?;
        }
        Ok(())
    }

    /// Adds a domain to a tenant, lowercased: `$tenant->domains()->create()`.
    ///
    /// # Errors
    ///
    /// Fails when the domain is taken or the query fails.
    pub async fn create_domain(tenant: &Tenant, domain: &str) -> laravel::Result<crate::Domain> {
        let domain = domain.to_lowercase();
        let tenant_id = tenant.id.clone();
        Self::central(async move { create!(crate::Domain { domain, tenant_id }).await }).await
    }

    /// The tenant with key `id`: `find()`.
    ///
    /// # Errors
    ///
    /// Fails when the query fails.
    pub async fn find(id: &str) -> laravel::Result<Option<Tenant>> {
        let id = id.to_owned();
        Self::central(async move { Tenant::query().filter(Tenant::id.eq(id)).first().await }).await
    }

    /// Every tenant.
    ///
    /// # Errors
    ///
    /// Fails when the query fails.
    pub async fn all() -> laravel::Result<Vec<Tenant>> {
        Self::central(async { Tenant::query().order_by(Tenant::id.asc()).get().await }).await
    }

    /// Whether tenancy is initialized in this request, job or command: `$initialized`.
    #[must_use]
    pub fn initialized() -> bool {
        Self::tenant_id().is_some()
    }

    /// The current tenant's key: `tenant('id')`.
    #[must_use]
    pub fn tenant_id() -> Option<String> {
        laravel::context::Context::current()?;
        laravel::context::get_hidden::<Option<String>>(TENANT_KEY).flatten()
    }

    /// The current tenant: `tenant()`.
    ///
    /// # Errors
    ///
    /// Fails when the query fails.
    pub async fn tenant() -> laravel::Result<Option<Tenant>> {
        match Self::tenant_id() {
            Some(id) => Self::find(&id).await,
            None => Ok(None),
        }
    }

    /// Runs `work` as `tenant`: initializes tenancy (switching the default connection to the
    /// tenant's database), runs `work`, then returns to the previous context. PHP's
    /// `$tenant->run()`, and what the identification middleware do around a request.
    ///
    /// # Errors
    ///
    /// Fails when the tenant's connection can't be made or an event fails.
    pub async fn run<F: Future>(tenant: &Tenant, work: F) -> laravel::Result<F::Output> {
        let previous = Self::tenant_id();
        let config = config::current();
        laravel::context::add_hidden(TENANT_KEY, Some(tenant.id.clone()));
        laravel::event::dispatch(TenancyInitialized {
            tenant_id: tenant.id.clone(),
        })
        .await?;

        let output = if config.database_bootstrapper {
            let name = Self::register_connection(tenant)?;
            laravel::db::using_connection(name, work).await
        } else {
            work.await
        };

        laravel::event::dispatch(TenancyEnded {
            tenant_id: tenant.id.clone(),
        })
        .await?;
        laravel::context::add_hidden(TENANT_KEY, previous);
        Ok(output)
    }

    /// Runs `work` for each tenant, or every tenant for `None`: `runForMultiple()`.
    ///
    /// # Errors
    ///
    /// Fails when a query fails or `work` fails.
    pub async fn run_for_multiple<F, Fut>(tenants: Option<Vec<Tenant>>, mut work: F) -> laravel::Result<()>
    where
        F: FnMut(Tenant) -> Fut,
        Fut: Future<Output = laravel::Result<()>>,
    {
        let tenants = match tenants {
            Some(tenants) => tenants,
            None => Self::all().await?,
        };
        for tenant in tenants {
            let copy = tenant.clone();
            Self::run(&copy, work(tenant)).await??;
        }
        Ok(())
    }

    /// The name of the tenant's connection: `tenant_connection_name`, an underscore and the
    /// tenant's key. Each tenant has its own connection, since one server handles many tenants'
    /// requests at the same time.
    #[must_use]
    pub fn connection_name(tenant: &Tenant) -> String {
        format!("{}_{}", config::current().tenant_connection_name, tenant.id)
    }

    /// Registers the tenant's connection unless it's registered, and returns its name.
    ///
    /// # Errors
    ///
    /// As [`connection_config`](Self::connection_config).
    pub fn register_connection(tenant: &Tenant) -> laravel::Result<String> {
        let name = Self::connection_name(tenant);
        let manager = laravel::db::manager();
        if !manager.connection_names().contains(&name) {
            manager.add_connection(&name, Self::connection_config(tenant)?);
        }
        Ok(name)
    }

    /// The tenant's database name: its `tenancy_db_name`, or the prefix, the key and the suffix.
    /// `DatabaseConfig::getName()`.
    #[must_use]
    pub fn database_name(tenant: &Tenant) -> String {
        if let Some(name) = tenant.internal("db_name").and_then(Value::as_str) {
            return name.to_owned();
        }
        let config = config::current();
        format!("{}{}{}", config.prefix, tenant.id, config.suffix)
    }

    fn template_connection_name(tenant: &Tenant, config: &TenancyConfig) -> String {
        tenant
            .internal("db_connection")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| config.template_tenant_connection.clone())
            .unwrap_or_else(|| config.central_connection_name())
    }

    fn template(tenant: &Tenant) -> laravel::Result<(String, ConnectionConfig)> {
        let config = config::current();
        let name = Self::template_connection_name(tenant, &config);
        let template = laravel::config()
            .get::<Database>()
            .and_then(|database| database.connections.get(&name).cloned())
            .ok_or_else(|| TenantDatabaseError(format!("the template connection `{name}` isn't defined")))?;
        Ok((name, template))
    }

    /// The tenant's connection: the template connection pointed at the tenant's database.
    /// `DatabaseConfig::connection()`.
    ///
    /// # Errors
    ///
    /// Fails when the template connection isn't defined or isn't given as a URL.
    pub fn connection_config(tenant: &Tenant) -> laravel::Result<ConnectionConfig> {
        let (_, mut template) = Self::template(tenant)?;
        let Source::Url(url) = &template.source else {
            return Err(TenantDatabaseError("the template connection must be given as a URL".to_owned()).into());
        };
        let name = Self::database_name(tenant);
        template.source = Source::Url(match driver(url) {
            Driver::Sqlite => format!("sqlite://{}?mode=rwc", database_path(&name).display()),
            _ => with_database(url, &name),
        });
        Ok(template)
    }

    /// Creates the tenant's database: the `CreateDatabase` job and `createDatabase()` of the
    /// driver's manager.
    ///
    /// # Errors
    ///
    /// Fails when the database exists or can't be created.
    pub async fn create_database(tenant: &Tenant) -> laravel::Result<()> {
        let name = Self::database_name(tenant);
        if Self::database_exists(tenant).await? {
            return Err(TenantDatabaseError(format!("Database {name} already exists.")).into());
        }
        let (template_name, template) = Self::template(tenant)?;
        match template_driver(&template) {
            Driver::Sqlite => {
                let path = database_path(&name);
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).map_err(|error| TenantDatabaseError(error.to_string()))?;
                }
                std::fs::write(&path, b"").map_err(|error| TenantDatabaseError(error.to_string()))?;
            }
            Driver::MySql => {
                statement(&template_name, format!("CREATE DATABASE `{}`", name.replace('`', "``"))).await?;
            }
            Driver::Postgres => {
                statement(
                    &template_name,
                    format!(
                        "CREATE DATABASE \"{}\" WITH TEMPLATE=template0",
                        name.replace('"', "\"\"")
                    ),
                )
                .await?;
            }
        }
        laravel::event::dispatch(DatabaseCreated {
            tenant_id: tenant.id.clone(),
        })
        .await
    }

    /// Deletes the tenant's database: the `DeleteDatabase` job.
    ///
    /// # Errors
    ///
    /// Fails when the database can't be deleted.
    pub async fn delete_database(tenant: &Tenant) -> laravel::Result<()> {
        let name = Self::database_name(tenant);
        let (template_name, template) = Self::template(tenant)?;
        match template_driver(&template) {
            Driver::Sqlite => {
                let _ = std::fs::remove_file(database_path(&name));
            }
            Driver::MySql => statement(&template_name, format!("DROP DATABASE `{}`", name.replace('`', "``"))).await?,
            Driver::Postgres => {
                statement(
                    &template_name,
                    format!("DROP DATABASE \"{}\"", name.replace('"', "\"\"")),
                )
                .await?
            }
        }
        laravel::event::dispatch(DatabaseDeleted {
            tenant_id: tenant.id.clone(),
        })
        .await
    }

    /// Whether the tenant's database exists: `databaseExists()`.
    ///
    /// # Errors
    ///
    /// Fails when the check's query fails.
    pub async fn database_exists(tenant: &Tenant) -> laravel::Result<bool> {
        let name = Self::database_name(tenant);
        let (template_name, template) = Self::template(tenant)?;
        Ok(match template_driver(&template) {
            Driver::Sqlite => database_path(&name).exists(),
            Driver::MySql => {
                let found: Vec<String> = laravel::db::connection(&template_name)?
                    .table("INFORMATION_SCHEMA.SCHEMATA")
                    .filter(laravel::db::col("SCHEMA_NAME").eq(name))
                    .pluck("SCHEMA_NAME")
                    .await?;
                !found.is_empty()
            }
            Driver::Postgres => {
                let found: Vec<String> = laravel::db::connection(&template_name)?
                    .table("pg_database")
                    .filter(laravel::db::col("datname").eq(name))
                    .pluck("datname")
                    .await?;
                !found.is_empty()
            }
        })
    }

    /// Runs the tenant migrations on the tenant's database: the `MigrateDatabase` job and
    /// `tenants:migrate`. Returns how many ran.
    ///
    /// # Errors
    ///
    /// Fails when a migration fails.
    pub async fn migrate_database(tenant: &Tenant) -> laravel::Result<usize> {
        let Some(migrations) = TENANT_MIGRATIONS.get().cloned() else {
            return Ok(0);
        };
        let name = Self::register_connection(tenant)?;
        let migrator = laravel_database::db::migrations::Migrator {
            connection: laravel::db::connection(&name)?,
            migrations: &migrations,
        };
        let ran = laravel::db::using_connection(name, migrator.migrate(|_| {})).await?;
        laravel::event::dispatch(DatabaseMigrated {
            tenant_id: tenant.id.clone(),
        })
        .await?;
        Ok(ran)
    }

    /// The internal attribute key for `key`, such as `tenancy_db_name` for `db_name`.
    #[must_use]
    pub fn internal_key(key: &str) -> String {
        format!("{INTERNAL_PREFIX}{key}")
    }

    /// Finds the tenant of a domain on the central connection: `DomainTenantResolver`.
    ///
    /// # Errors
    ///
    /// Fails with [`TenantCouldNotBeIdentified`] when no tenant has the domain.
    pub async fn find_by_domain(domain: &str) -> laravel::Result<Tenant> {
        let domain = domain.to_lowercase();
        let lookup = domain.clone();
        let found = Self::central(async move {
            let Some(domain) = crate::Domain::query()
                .filter(crate::Domain::domain.eq(lookup))
                .first()
                .await?
            else {
                return Ok::<_, laravel::Error>(None);
            };
            Tenant::query().filter(Tenant::id.eq(domain.tenant_id)).first().await
        })
        .await?;
        found.ok_or_else(|| TenantCouldNotBeIdentified::on_domain(&domain).into())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Driver {
    Sqlite,
    MySql,
    Postgres,
}

fn driver(url: &str) -> Driver {
    if url.starts_with("sqlite") {
        Driver::Sqlite
    } else if url.starts_with("mysql") || url.starts_with("mariadb") {
        Driver::MySql
    } else {
        Driver::Postgres
    }
}

fn template_driver(template: &ConnectionConfig) -> Driver {
    match &template.source {
        Source::Url(url) => driver(url),
        #[allow(unreachable_patterns)]
        _ => Driver::Postgres,
    }
}

/// PHP's `database_path($name)`.
fn database_path(name: &str) -> PathBuf {
    laravel::config().app.base_path.join("database").join(name)
}

/// The URL with its database replaced by `name`.
fn with_database(url: &str, name: &str) -> String {
    let (base, query) = url
        .split_once('?')
        .map_or((url, None), |(base, query)| (base, Some(query)));
    let scheme_end = base.find("://").map_or(0, |index| index + 3);
    let path_start = base[scheme_end..]
        .find('/')
        .map_or(base.len(), |index| scheme_end + index);
    let mut rewritten = format!("{}/{name}", &base[..path_start]);
    if let Some(query) = query {
        rewritten.push('?');
        rewritten.push_str(query);
    }
    rewritten
}

async fn statement(connection: &str, sql: String) -> laravel::Result<()> {
    laravel::db::connection(connection)?
        .query(laravel::db::AssertSqlSafe(sql))
        .statement()
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_the_database_of_urls() {
        assert_eq!(
            with_database("mysql://root:secret@localhost:3306/app", "tenant1"),
            "mysql://root:secret@localhost:3306/tenant1"
        );
        assert_eq!(
            with_database("postgres://localhost/app?sslmode=disable", "tenant1"),
            "postgres://localhost/tenant1?sslmode=disable"
        );
        assert_eq!(
            with_database("postgres://localhost", "tenant1"),
            "postgres://localhost/tenant1"
        );
    }
}
