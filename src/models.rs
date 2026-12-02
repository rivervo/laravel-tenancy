//! `Tenant` and `Domain`: the PHP package's models, on the central connection.

use laravel::model::model;
use laravel::time::Timestamp;
use serde_json::{Map, Value};

/// The prefix of internal keys in a tenant's `data`, such as `tenancy_db_name`.
pub const INTERNAL_PREFIX: &str = "tenancy_";

/// A tenant: the PHP package's `Tenant` model. Its custom attributes live in the `data` JSON
/// column, as PHP's `HasDataColumn` stores them.
#[model(table = "tenants")]
pub struct Tenant {
    /// The tenant's key: a UUID unless you choose one.
    pub id: String,
    /// `created_at`.
    pub created_at: Option<Timestamp>,
    /// `updated_at`.
    pub updated_at: Option<Timestamp>,
    /// The custom attributes.
    pub data: Option<Value>,
}

impl Tenant {
    /// The tenant's key: `getTenantKey()`.
    #[must_use]
    pub fn tenant_key(&self) -> &str {
        &self.id
    }

    /// A custom attribute from `data`.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.data.as_ref()?.get(key)
    }

    /// An internal attribute, such as `db_name`: `getInternal()`.
    #[must_use]
    pub fn internal(&self, key: &str) -> Option<&Value> {
        self.get(&format!("{INTERNAL_PREFIX}{key}"))
    }

    /// The custom attributes as a map.
    #[must_use]
    pub fn data_map(&self) -> Map<String, Value> {
        self.data
            .as_ref()
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default()
    }
}

/// A domain of a tenant: the PHP package's `Domain` model. Domains are stored lowercase.
#[model(table = "domains")]
pub struct Domain {
    /// The key.
    pub id: i32,
    /// The domain, such as `acme.example.com`, or a subdomain such as `acme`.
    pub domain: String,
    /// The tenant's key.
    pub tenant_id: String,
    /// `created_at`.
    pub created_at: Option<Timestamp>,
    /// `updated_at`.
    pub updated_at: Option<Timestamp>,
}
