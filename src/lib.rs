//! Automatic multi-tenancy for Laravel Rust: a port of
//! [stancl/tenancy](https://github.com/archtechx/tenancy). See the
//! [README](https://github.com/rivervo/laravel-tenancy) for the guide.

mod commands;
mod config;
mod error;
pub mod events;
mod middleware;
mod models;
mod provider;
mod tenancy;

pub use crate::config::TenancyConfig;
pub use crate::error::{TenantCouldNotBeIdentified, TenantDatabaseError};
pub use crate::middleware::{
    InitializeTenancyByDomain, InitializeTenancyByDomainOrSubdomain, InitializeTenancyByPath,
    InitializeTenancyByRequestData, InitializeTenancyBySubdomain, PreventAccessFromCentralDomains,
};
pub use crate::models::{Domain, INTERNAL_PREFIX, Tenant};
pub use crate::provider::TenancyServiceProvider;
pub use crate::tenancy::Tenancy;
