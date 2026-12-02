//! The package's errors.

/// No tenant matches the request: PHP's `TenantCouldNotBeIdentified*` exceptions.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct TenantCouldNotBeIdentified(pub String);

impl TenantCouldNotBeIdentified {
    /// `TenantCouldNotBeIdentifiedOnDomainException`.
    #[must_use]
    pub fn on_domain(domain: &str) -> Self {
        Self(format!("Tenant could not be identified on domain {domain}"))
    }

    /// `TenantCouldNotBeIdentifiedByPathException`.
    #[must_use]
    pub fn by_path(id: &str) -> Self {
        Self(format!("Tenant could not be identified on path with tenant_id: {id}"))
    }

    /// `TenantCouldNotBeIdentifiedByRequestDataException`.
    #[must_use]
    pub fn by_request_data(payload: &str) -> Self {
        Self(format!(
            "Tenant could not be identified by request data with payload: {payload}"
        ))
    }

    /// `NotASubdomainException`.
    #[must_use]
    pub fn not_a_subdomain(hostname: &str) -> Self {
        Self(format!("Hostname {hostname} does not include a subdomain."))
    }
}

/// A tenant's database couldn't be created, deleted or connected to.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct TenantDatabaseError(pub String);
