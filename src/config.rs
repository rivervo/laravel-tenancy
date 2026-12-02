//! The package's settings: `config/tenancy.php`.

use laravel::config::Section;

/// The package's settings: `config/tenancy.php`.
#[derive(Debug, Clone, Section)]
pub struct TenancyConfig {
    /// Domains of the central application, which identify no tenant: `central_domains`.
    #[section(default = vec!["127.0.0.1".to_owned(), "localhost".to_owned()])]
    pub central_domains: Vec<String>,

    /// Switch the default database connection to the tenant's database:
    /// `DatabaseTenancyBootstrapper` in `bootstrappers`.
    #[section(default = true)]
    pub database_bootstrapper: bool,

    /// The connection of the tenants and domains tables: `database.central_connection`. `None`
    /// uses the default connection.
    pub central_connection: Option<String>,

    /// The connection tenant connections are made from: `database.template_tenant_connection`.
    /// `None` uses the central connection.
    pub template_tenant_connection: Option<String>,

    /// The start of the names of the tenants' connections, such as `tenant_acme`.
    #[section(default = "tenant".to_owned())]
    pub tenant_connection_name: String,

    /// The tenant database name's prefix: `database.prefix`.
    #[section(default = "tenant".to_owned())]
    pub prefix: String,

    /// The tenant database name's suffix: `database.suffix`.
    #[section(default = String::new())]
    pub suffix: String,

    /// Create a tenant's database when the tenant is created: the `CreateDatabase` job of the
    /// `TenantCreated` pipeline.
    #[section(default = true)]
    pub create_database: bool,

    /// Run the tenant migrations when the tenant is created: the `MigrateDatabase` job.
    #[section(default = true)]
    pub migrate_database: bool,

    /// Delete a tenant's database when the tenant is deleted: the `DeleteDatabase` job of the
    /// `TenantDeleted` pipeline.
    #[section(default = true)]
    pub delete_database: bool,
}

impl TenancyConfig {
    /// The central connection's name.
    #[must_use]
    pub fn central_connection_name(&self) -> String {
        // The configured default, not the task's: inside a tenant the task's default is the
        // tenant's connection.
        self.central_connection.clone().unwrap_or_else(|| {
            laravel::config()
                .get::<laravel::config::database::Database>()
                .map(|database| database.default.clone())
                .unwrap_or_default()
        })
    }
}

/// The application's settings, or the defaults outside an application.
pub(crate) fn current() -> TenancyConfig {
    if laravel::context::Context::current().is_none() {
        return TenancyConfig::default();
    }

    laravel::config().get::<TenancyConfig>().cloned().unwrap_or_default()
}
