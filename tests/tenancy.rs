//! A port of the PHP package's `TenantDatabaseManagerTest`, `DatabasePreparationTest`,
//! identification middleware tests and `CommandsTest`, where they map, on SQLite.

use laravel::db::{self, Values};
use laravel::testing::prelude::*;
use laravel_tenancy::{
    InitializeTenancyByDomain, InitializeTenancyByDomainOrSubdomain, InitializeTenancyByRequestData,
    InitializeTenancyBySubdomain, PreventAccessFromCentralDomains, Tenancy, TenancyConfig, TenancyServiceProvider,
    Tenant,
};
use serde_json::{Map, json};

async fn posts() -> laravel::Result<String> {
    let count = db::table("posts").count().await?;
    Ok(format!("{}:{count}", Tenancy::tenant_id().unwrap_or_default()))
}

laravel::db::migrations!(fn tenant_migrations = "tests/database/migrations/tenant");

fn app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([("DATABASE_URL", "sqlite::memory:")])
        .with_providers(|providers| {
            providers.add(TenancyServiceProvider::new().tenant_migrations(tenant_migrations()));
        })
        .with_config(|settings, _| {
            let tenancy = settings.section_mut::<TenancyConfig>();
            tenancy.central_domains = vec!["example.com".to_owned(), "localhost".to_owned()];
            tenancy.prefix = "test_tenant_".to_owned();
            tenancy.suffix = ".sqlite".to_owned();
        })
        .with_routing(|routing, _| {
            routing.api(|route| {
                route.get("/by-domain", posts).middleware(InitializeTenancyByDomain);
                route
                    .get("/by-subdomain", posts)
                    .middleware(InitializeTenancyBySubdomain::default());
                route
                    .get("/by-domain-or-subdomain", posts)
                    .middleware(InitializeTenancyByDomainOrSubdomain::default());
                route
                    .get("/by-header", posts)
                    .middleware(InitializeTenancyByRequestData::default());
                route
                    .get("/tenant-only", async || "tenant")
                    .middleware(PreventAccessFromCentralDomains);
            });
        })
        .refresh_database()
        .create()
}

async fn tenant(id: &str) -> Tenant {
    Tenancy::create_tenant(
        Some(format!("{id}-{}", laravel::str::random(8).to_lowercase())),
        Map::new(),
    )
    .await
    .expect("a tenant")
}

async fn insert_post(tenant: &Tenant, title: &str) {
    Tenancy::run(tenant, async {
        db::table("posts")
            .insert(Values::new().set("title", title.to_owned()))
            .await
    })
    .await
    .expect("tenancy")
    .expect("an insert");
}

#[laravel::test(app = app)]
async fn creating_a_tenant_creates_and_migrates_its_database(_app: Application) -> laravel::Result<()> {
    let tenant = tenant("acme").await;
    assert_eq!(
        Tenancy::database_name(&tenant),
        format!("test_tenant_{}.sqlite", tenant.id)
    );
    assert!(Tenancy::database_exists(&tenant).await?);
    insert_post(&tenant, "Hello").await;
    let count = Tenancy::run(&tenant, async { db::table("posts").count().await }).await??;
    assert_eq!(count, 1);

    assert!(!Tenancy::initialized());
    Tenancy::delete_tenant(tenant.clone()).await?;
    assert!(!Tenancy::database_exists(&tenant).await?);
    assert!(Tenancy::find(&tenant.id).await?.is_none());
    Ok(())
}

#[laravel::test(app = app)]
async fn tenant_databases_are_separate(_app: Application) -> laravel::Result<()> {
    let one = tenant("one").await;
    let two = tenant("two").await;
    insert_post(&one, "a").await;
    insert_post(&one, "b").await;
    insert_post(&two, "c").await;
    let counts = (
        Tenancy::run(&one, async { db::table("posts").count().await }).await??,
        Tenancy::run(&two, async { db::table("posts").count().await }).await??,
    );
    assert_eq!(counts, (2, 1));
    assert_eq!(Tenancy::all().await?.len(), 2);
    Tenancy::delete_tenant(one).await?;
    Tenancy::delete_tenant(two).await?;
    Ok(())
}

#[laravel::test(app = app)]
async fn tenants_are_identified_by_domain_subdomain_and_header(app: Application) -> laravel::Result<()> {
    let acme = tenant("acme").await;
    insert_post(&acme, "Hello").await;
    Tenancy::create_domain(&acme, "Acme.Test").await?;
    Tenancy::create_domain(&acme, "acme").await?;
    let expected = format!("{}:1", acme.id);

    app.get("/api/by-domain")
        .header("host", "acme.test")
        .await
        .assert_ok()
        .assert_see(&expected);
    app.get("/api/by-domain")
        .header("host", "unknown.test")
        .await
        .assert_status(500);
    app.get("/api/by-subdomain")
        .header("host", "acme.example.com")
        .await
        .assert_ok()
        .assert_see(&expected);
    app.get("/api/by-subdomain")
        .header("host", "example.com")
        .await
        .assert_status(500);
    // a domain that only ends with the central domain's letters is not one of its subdomains (#2)
    app.get("/api/by-subdomain")
        .header("host", "acme.myexample.com")
        .await
        .assert_status(500);
    app.get("/api/by-subdomain")
        .header("host", "myexample.com")
        .await
        .assert_status(500);
    app.get("/api/by-header")
        .header("X-Tenant", &acme.id)
        .await
        .assert_ok()
        .assert_see(&expected);
    app.get(format!("/api/by-header?tenant={}", acme.id))
        .await
        .assert_ok()
        .assert_see(&expected);

    app.get("/api/tenant-only")
        .header("host", "example.com")
        .await
        .assert_not_found();
    app.get("/api/tenant-only")
        .header("host", "acme.test")
        .await
        .assert_ok();
    Tenancy::delete_tenant(acme).await?;
    Ok(())
}

#[laravel::test(app = app)]
async fn one_middleware_identifies_by_domain_or_subdomain(app: Application) -> laravel::Result<()> {
    let acme = tenant("acme").await;
    insert_post(&acme, "Hello").await;
    Tenancy::create_domain(&acme, "Acme.Test").await?;
    Tenancy::create_domain(&acme, "acme").await?;
    let expected = format!("{}:1", acme.id);

    // a subdomain of a central domain is identified by its subdomain
    app.get("/api/by-domain-or-subdomain")
        .header("host", "acme.example.com")
        .await
        .assert_ok()
        .assert_see(&expected);
    // every other hostname is identified by the whole domain
    app.get("/api/by-domain-or-subdomain")
        .header("host", "acme.test")
        .await
        .assert_ok()
        .assert_see(&expected);
    // a central domain is not a tenant's
    app.get("/api/by-domain-or-subdomain")
        .header("host", "example.com")
        .await
        .assert_status(500);
    // `myexample.com` is not under `example.com` (#2), so it is looked up whole and not found,
    // rather than identifying the `acme` tenant through the subdomain branch
    app.get("/api/by-domain-or-subdomain")
        .header("host", "acme.myexample.com")
        .await
        .assert_status(500);
    app.get("/api/by-domain-or-subdomain")
        .header("host", "unknown.test")
        .await
        .assert_status(500);
    Tenancy::delete_tenant(acme).await?;
    Ok(())
}

#[laravel::test(app = app)]
async fn the_database_name_can_be_set_per_tenant(_app: Application) -> laravel::Result<()> {
    let mut data = Map::new();
    data.insert(Tenancy::internal_key("db_name"), json!("custom_test_db.sqlite"));
    let tenant = Tenancy::create_tenant(None, data).await?;
    assert_eq!(Tenancy::database_name(&tenant), "custom_test_db.sqlite");
    assert_eq!(tenant.id.len(), 36);
    Tenancy::delete_tenant(tenant).await?;
    Ok(())
}

#[laravel::test(app = app)]
async fn the_commands_list_and_migrate_tenants(app: Application) -> laravel::Result<()> {
    let tenant = tenant("cmd").await;
    app.command("tenants:list").await.assert_successful();
    app.command("tenants:migrate").await.assert_successful();
    Tenancy::delete_tenant(tenant).await?;
    Ok(())
}
