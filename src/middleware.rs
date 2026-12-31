//! The identification middleware: `InitializeTenancyByDomain`, `InitializeTenancyBySubdomain`,
//! `InitializeTenancyByDomainOrSubdomain`, `InitializeTenancyByPath`, `InitializeTenancyByRequestData`
//! and `PreventAccessFromCentralDomains`.

use laravel::http::{Middleware, Next, Request, Response};

use crate::config;
use crate::error::TenantCouldNotBeIdentified;
use crate::models::Tenant;
use crate::tenancy::Tenancy;

fn host(request: &Request) -> String {
    let host = request.header("host").map_or_else(|| request.host(), str::to_owned);
    host.split(':').next().unwrap_or_default().to_lowercase()
}

async fn run(tenant: Tenant, request: Request, next: Next) -> laravel::Result<Response> {
    Tenancy::run(&tenant, next.run(request)).await
}

/// Whether the hostname is a subdomain of a central domain: a subdomain ends with "." + that
/// domain, so `acme.example.com` is one of `example.com`'s and `myexample.com` is not.
fn is_subdomain_of_central(hostname: &str) -> bool {
    config::current().central_domains.iter().any(|domain| {
        hostname
            .strip_suffix(domain.as_str())
            .is_some_and(|rest| rest.ends_with('.'))
    })
}

/// Identifies the tenant by the request's domain: `InitializeTenancyByDomain`.
#[derive(Debug, Clone, Copy, Default)]
pub struct InitializeTenancyByDomain;

impl Middleware for InitializeTenancyByDomain {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        let tenant = Tenancy::find_by_domain(&host(&request)).await?;
        run(tenant, request, next).await
    }
}

/// Identifies the tenant by the subdomain of a central domain, such as `acme` in
/// `acme.example.com`: `InitializeTenancyBySubdomain`.
#[derive(Debug, Clone, Copy, Default)]
pub struct InitializeTenancyBySubdomain {
    /// Which part of the hostname is the subdomain: `$subdomainIndex`.
    pub subdomain_index: usize,
}

impl Middleware for InitializeTenancyBySubdomain {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        let hostname = host(&request);
        let parts: Vec<&str> = hostname.split('.').collect();
        let central = config::current().central_domains;
        let is_central = central.contains(&hostname);
        let not_a_domain = parts.len() == 1 || parts.iter().all(|part| part.parse::<f64>().is_ok());
        let third_party = !is_subdomain_of_central(&hostname);
        if is_central || not_a_domain || third_party {
            return Err(TenantCouldNotBeIdentified::not_a_subdomain(&hostname).into());
        }
        let subdomain = parts.get(self.subdomain_index).copied().unwrap_or_default();
        let tenant = Tenancy::find_by_domain(subdomain).await?;
        run(tenant, request, next).await
    }
}

/// Identifies the tenant by its subdomain when the hostname is a subdomain of a central domain,
/// and by the whole domain otherwise: `InitializeTenancyByDomainOrSubdomain`. It lets one group of
/// routes serve both `acme.example.com` and a tenant's own `acme.test`.
#[derive(Debug, Clone, Copy, Default)]
pub struct InitializeTenancyByDomainOrSubdomain {
    /// Which part of the hostname is the subdomain, as `InitializeTenancyBySubdomain` takes it:
    /// `$subdomainIndex`.
    pub subdomain_index: usize,
}

impl Middleware for InitializeTenancyByDomainOrSubdomain {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        if is_subdomain_of_central(&host(&request)) {
            let by_subdomain = InitializeTenancyBySubdomain {
                subdomain_index: self.subdomain_index,
            };
            by_subdomain.handle(request, next).await
        } else {
            InitializeTenancyByDomain.handle(request, next).await
        }
    }
}

/// Identifies the tenant by the first segment of the path, as a route such as
/// `/{tenant}/dashboard` names it: `InitializeTenancyByPath`.
#[derive(Debug, Clone, Copy, Default)]
pub struct InitializeTenancyByPath;

impl Middleware for InitializeTenancyByPath {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        let id = request
            .path()
            .trim_start_matches('/')
            .split('/')
            .next()
            .unwrap_or_default()
            .to_owned();
        let tenant = Tenancy::find(&id)
            .await?
            .ok_or_else(|| TenantCouldNotBeIdentified::by_path(&id))?;
        run(tenant, request, next).await
    }
}

/// Identifies the tenant by the `X-Tenant` header or the `tenant` query parameter:
/// `InitializeTenancyByRequestData`. `OPTIONS` requests pass through.
#[derive(Debug, Clone, Copy)]
pub struct InitializeTenancyByRequestData {
    /// The header: `$header`.
    pub header: &'static str,
    /// The query parameter: `$queryParameter`.
    pub query_parameter: &'static str,
}

impl Default for InitializeTenancyByRequestData {
    fn default() -> Self {
        Self {
            header: "X-Tenant",
            query_parameter: "tenant",
        }
    }
}

impl Middleware for InitializeTenancyByRequestData {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        if request.method() == laravel::http::Method::OPTIONS {
            return Ok(next.run(request).await);
        }
        let payload = request.header(self.header).map(str::to_owned).or_else(|| {
            let query = request.uri().query()?;
            form_urlencoded::parse(query.as_bytes())
                .find(|(key, _)| key == self.query_parameter)
                .map(|(_, value)| value.into_owned())
        });
        let payload = payload.unwrap_or_default();
        let tenant = Tenancy::find(&payload)
            .await?
            .ok_or_else(|| TenantCouldNotBeIdentified::by_request_data(&payload))?;
        run(tenant, request, next).await
    }
}

/// Gives central domains a `404`, for tenant routes: `PreventAccessFromCentralDomains`.
#[derive(Debug, Clone, Copy, Default)]
pub struct PreventAccessFromCentralDomains;

impl Middleware for PreventAccessFromCentralDomains {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        if config::current().central_domains.contains(&host(&request)) {
            return Err(laravel::abort(404));
        }
        Ok(next.run(request).await)
    }
}
