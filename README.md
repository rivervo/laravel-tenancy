# Tenancy for Laravel Rust

`laravel-tenancy` is a port of [stancl/tenancy](https://github.com/archtechx/tenancy) to [Laravel Rust](https://crates.io/crates/laravel-rust). It makes your application multi-tenant without changing its code: each tenant gets its own database, and requests are routed to it by domain, subdomain, path or request data.

> [!NOTE]
> This is a community port maintained by [Rivervo](https://github.com/rivervo). It is not an official package of Samuel Štancl. It follows stancl/tenancy **3.10.1**: the same `tenants` and `domains` tables, the `data` column, database names (`tenant` + key + suffix, or the tenant's `tenancy_db_name`), the SQLite, MySQL and PostgreSQL database managers, the identification middleware, events and `tenants:list` / `tenants:migrate` commands, with Rust naming. All credit for the design goes to Samuel Štancl and the package's contributors.

- [Installation](#installation)
- [Creating tenants](#creating-tenants)
- [Identifying tenants](#identifying-tenants)
- [Running code as a tenant](#running-code-as-a-tenant)
- [Tenant databases](#tenant-databases)
- [Settings](#settings)
- [Events](#events)
- [Commands](#commands)
- [Testing](#testing)
- [Differences from PHP](#differences-from-php)
- [Not yet ported (planned for a later release)](#not-yet-ported-planned-for-a-later-release)
- [License](#license)

## Installation

```shell
cargo add laravel-tenancy
```

Register the service provider in `src/app.rs` with your tenant migrations, PHP's `database/migrations/tenant`. The provider adds the `tenants` and `domains` migrations to your central database:

```rust
use laravel_tenancy::TenancyServiceProvider;

laravel::db::migrations!(fn tenant_migrations = "database/migrations/tenant");

Application::configure()
    .with_providers(|providers| {
        providers.add(
            TenancyServiceProvider::new()
                .tenant_migrations(tenant_migrations()),
        );
    })
```

Add a `build.rs` line for the tenant migrations: `println!("cargo::rerun-if-changed=database/migrations/tenant");`.

## Creating tenants

```rust
use laravel_tenancy::Tenancy;

let tenant = Tenancy::create_tenant(Some("acme".to_owned()), Map::new()).await?;
Tenancy::create_domain(&tenant, "acme.example.com").await?;

Tenancy::delete_tenant(tenant).await?;
```

As with the PHP package's default `TenancyServiceProvider`, creating a tenant creates its database and runs the tenant migrations, and deleting a tenant deletes its database. Without an id, the key is a UUID. Custom attributes go into the `data` JSON column; `tenant.get("plan")` reads one.

## Identifying tenants

Add an identification middleware to the tenant routes:

```rust
use laravel_tenancy::{InitializeTenancyByDomain, PreventAccessFromCentralDomains};

routing.web(|route| {
    route
        .middleware((InitializeTenancyByDomain, PreventAccessFromCentralDomains))
        .group(|route| {
            route.get("/", dashboard::show);
        });
});
```

| Middleware | Identifies by |
| --- | --- |
| `InitializeTenancyByDomain` | the request's domain, in the `domains` table |
| `InitializeTenancyBySubdomain::default()` | the subdomain of a central domain, such as `acme` in `acme.example.com` |
| `InitializeTenancyByDomainOrSubdomain::default()` | the subdomain when the hostname is a subdomain of a central domain, and the whole domain otherwise |
| `InitializeTenancyByPath` | the first path segment, as in `/{tenant}/dashboard` |
| `InitializeTenancyByRequestData::default()` | the `X-Tenant` header or the `tenant` query parameter |
| `PreventAccessFromCentralDomains` | gives central domains a `404` |

When no tenant matches, the request fails with `TenantCouldNotBeIdentified`, as PHP throws.

## Running code as a tenant

Inside an identified request, the default database connection is the tenant's, so your models and queries use the tenant's database. Outside requests, run code as a tenant explicitly:

```rust
Tenancy::run(&tenant, async {
    Post::query().count().await
})
.await??;

Tenancy::run_for_multiple(None, |tenant| async move { /* every tenant */ Ok(()) }).await?;

Tenancy::tenant_id();       // the current tenant's key
Tenancy::tenant().await?;   // the current tenant
Tenancy::central(async { /* on the central connection */ }).await;
```

## Tenant databases

A tenant's connection is the template connection (`template_tenant_connection`, or the central connection) pointed at the tenant's database:

- SQLite: the file `database/{prefix}{key}{suffix}`.
- MySQL and MariaDB: `CREATE DATABASE` on the template connection.
- PostgreSQL: `CREATE DATABASE ... WITH TEMPLATE=template0` on the template connection.

Set a tenant's own database name with the `tenancy_db_name` key in its data (`Tenancy::internal_key("db_name")`), and its own template connection with `tenancy_db_connection`.

## Settings

The `TenancyConfig` section is PHP's `config/tenancy.php`:

| Field | Default |
| --- | --- |
| `central_domains` | `127.0.0.1`, `localhost` |
| `database_bootstrapper` | `true` (`DatabaseTenancyBootstrapper`) |
| `central_connection` | the default connection |
| `template_tenant_connection` | `None` (the central connection) |
| `tenant_connection_name` | `tenant` |
| `prefix` / `suffix` | `tenant` / empty |
| `create_database`, `migrate_database`, `delete_database` | `true` (the default job pipelines) |

## Events

`laravel_tenancy::events` has `TenancyInitialized`, `TenancyEnded`, `DatabaseCreated`, `DatabaseMigrated` and `DatabaseDeleted`, with the tenant's key.

## Commands

```shell
laravel tenants:list
laravel tenants:migrate
laravel tenants:migrate --tenants=acme
```

## Testing

```shell
cargo test --all-features
```

The tests create SQLite tenant databases under `database/` and delete them.

## Differences from PHP

- Each tenant has its own connection, named `tenant_{key}`, because one Rust server handles many tenants' requests at once; PHP reuses one `tenant` connection per process.
- Tenancy is initialized around the request (`Tenancy::run`), and ends with it; there's no global `tenancy()->initialize()` / `end()` state.
- Tenants and domains are created with `Tenancy::create_tenant`, `create_domain` and `delete_tenant`, which run the database jobs synchronously, as PHP's default (unqueued) pipelines do.
- Template connections must be given as a URL.
- `InitializeTenancyBySubdomain` accepts only real subdomains of a central domain: with `example.com` central, `myexample.com` and `acme.myexample.com` are refused. PHP checks only that the hostname ends with the central domain's text, so it accepts both. `InitializeTenancyByDomainOrSubdomain` draws the same line, so those two hostnames take its whole-domain branch and are looked up in the `domains` table; PHP sends them to its subdomain branch.
- Unidentified tenants fail with an error rather than an `$onFail` callback.

## Not yet ported (planned for a later release)

- The cache, filesystem, queue and Redis bootstrappers.
- Single-database tenancy (`BelongsToTenant`), resource syncing, tenant impersonation and user impersonation tokens.
- Database users (`ManagesDatabaseUsers`), PostgreSQL schemas, the cached resolvers, and the `tenants:run`, `tenants:seed`, `tenants:rollback` and `tenants:migrate-fresh` commands.

## License

MIT. See [LICENSE.md](LICENSE.md).
