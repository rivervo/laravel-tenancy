# Changelog

All notable changes to this package are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## Unreleased

- Added: `InitializeTenancyByDomainOrSubdomain`, PHP's middleware of the same name. It identifies by subdomain when the hostname is a subdomain of a central domain, and by the whole domain otherwise, so one group of routes serves both `acme.example.com` and a tenant's own `acme.test`. It draws the subdomain line the same way `InitializeTenancyBySubdomain` does since 0.5.1, so `acme.myexample.com` takes the whole-domain branch rather than identifying the `acme` tenant.

## 0.6.0 — 2026-12-30

- Requires laravel-rust 0.7 (no code changes), including laravel-rust-database 0.7. Applications on laravel-rust 0.5 stay on 0.5.1, which has the same subdomain fix. This release covers both laravel-rust 0.6 and 0.7.
- Cargo.lock updated to the latest compatible dependencies.

## 0.5.1 — 2026-12-30

- Fixed: `InitializeTenancyBySubdomain` treated any hostname that ends with a central domain's text as one of its subdomains, so with `example.com` central, `acme.myexample.com` identified the `acme` tenant. It now requires the dot before the central domain. Thanks @vikramparmar385 for the report, #2.

## 0.5.0 — 2026-12-24

- Requires laravel-rust 0.5 (no code changes). Applications on laravel-rust 0.4 stay on the previous release.

## 0.4.0 — 2026-12-17

- Requires laravel-rust 0.4 (no code changes). Applications on laravel-rust 0.3 stay on the previous release. Thanks @MElkmeshi, #1.
- Cargo.lock updated to the latest compatible dependencies.

## 0.3.0 — 2026-12-09

- Requires laravel-rust 0.3 (unified database API without sqlx; migrations take `laravel::db::Transaction` instead of `AnyTransaction`). Applications on laravel-rust 0.2 stay on the previous release.
- Requires laravel-rust-database 0.3, the internal crate of laravel-rust 0.3 this package uses directly.
- No direct `sqlx` dependency any more: tenant database statements use `laravel::db::AssertSqlSafe`.

## 0.2.0 — 2026-12-04

- Requires laravel-rust 0.2. Its `laravel::db::migrations!` macro is now declared at module level (`laravel::db::migrations!(fn migrations = "...");`), so applications on laravel-rust 0.1 stay on the previous release.

## 0.1.0 — 2026-12-02

First release.
