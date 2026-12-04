//! The service provider: `TenancyServiceProvider`.

use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::db::Migrations;
use laravel::foundation::ServiceProvider;

/// Registers the [`TenancyConfig`](crate::TenancyConfig) section, the `tenants` and `domains`
/// migrations, the tenant migrations and the `tenants:*` commands:
///
/// ```ignore
/// laravel::db::migrations!(fn tenant_migrations = "database/migrations/tenant");
///
/// Application::configure()
///     .with_providers(|providers| {
///         providers.add(
///             TenancyServiceProvider::new()
///                 .tenant_migrations(tenant_migrations()),
///         );
///     })
/// ```
#[derive(Clone, Default)]
pub struct TenancyServiceProvider {
    tenant_migrations: Option<Arc<Migrations>>,
}

impl TenancyServiceProvider {
    /// Creates the provider.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The migrations that make each tenant's database: PHP's `database/migrations/tenant`.
    #[must_use]
    pub fn tenant_migrations(mut self, migrations: Migrations) -> Self {
        self.tenant_migrations = Some(Arc::new(migrations));
        self
    }
}

laravel::db::migrations!(fn migrations = "database/migrations");

impl ServiceProvider for TenancyServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.migrations().add(migrations());
        app.discover(env!("CARGO_CRATE_NAME"));
        if let Some(migrations) = &self.tenant_migrations {
            crate::tenancy::set_tenant_migrations(migrations.clone());
        }
    }
}
