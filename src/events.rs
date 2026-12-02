//! The package's events, with the tenant's key.

use laravel::event::Event;

macro_rules! tenant_event {
    ($($(#[$doc:meta])* $name:ident),+ $(,)?) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, Event)]
        pub struct $name {
            /// The tenant's key.
            pub tenant_id: String,
        }
    )+};
}

tenant_event!(
    /// Tenancy was initialized for a tenant: `TenancyInitialized`.
    TenancyInitialized,
    /// Tenancy ended: `TenancyEnded`.
    TenancyEnded,
    /// A tenant's database was created: `DatabaseCreated`.
    DatabaseCreated,
    /// A tenant's database was migrated: `DatabaseMigrated`.
    DatabaseMigrated,
    /// A tenant's database was deleted: `DatabaseDeleted`.
    DatabaseDeleted,
);
