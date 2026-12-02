//! The `tenants:list` and `tenants:migrate` commands.

use laravel::console::{Console, command};

use crate::tenancy::Tenancy;

/// List tenants.
#[command("tenants:list")]
pub async fn list(console: &mut Console) -> laravel::Result<u8> {
    console.info("Listing all tenants.");
    for tenant in Tenancy::all().await? {
        let domains: Vec<String> = Tenancy::central(async {
            crate::Domain::query()
                .filter(crate::Domain::tenant_id.eq(tenant.id.clone()))
                .pluck(crate::Domain::domain)
                .await
        })
        .await?;
        console.line(format!("[Tenant] id: {} @ {}", tenant.id, domains.join("; ")));
    }
    Ok(0)
}

/// Run migrations for tenant(s).
#[command("tenants:migrate")]
pub async fn migrate(
    /// (optional) The tenants to run this command for. Default: all.
    #[arg(long)]
    tenants: Vec<String>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let all = Tenancy::all().await?;
    let selected: Vec<_> = all
        .into_iter()
        .filter(|tenant| tenants.is_empty() || tenants.contains(&tenant.id))
        .collect();
    for tenant in selected {
        console.line(format!("Tenant: {}", tenant.id));
        let ran = Tenancy::migrate_database(&tenant).await?;
        console.info(format!("Ran {ran} migration(s)."));
    }
    Ok(0)
}
