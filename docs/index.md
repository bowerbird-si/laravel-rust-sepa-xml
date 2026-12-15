# laravel-rust-sepa-xml

Independent Rust implementation of the behaviour of [`digitick/sepa-xml`](https://github.com/php-sepa-xml/php-sepa-xml) for generating ISO 20022 SEPA XML credit transfer (`pain.001`) and direct debit (`pain.008`) payment files.

Two crates ship from this repository: `laravel-rust-sepa-xml-core` has zero runtime dependencies and generates and validates SEPA XML anywhere in Rust, while `laravel-rust-sepa-xml` adds Laravel for Rust configuration, service provider registration, and non-cacheable XML download responses.

| If you want to… | Read |
| --- | --- |
| Install the crate and generate your first payment file | [Getting started](getting-started.md) |
| Generate `pain.001` SEPA Credit Transfer files | [Credit transfers](credit-transfer.md) |
| Generate `pain.008` SEPA Direct Debit files | [Direct debits](direct-debit.md) |
| Validate schemas, sanitise text, and format amounts and dates | [Validation and sanitisation](validation-and-sanitization.md) |
| Copy complete task recipes for payroll, mandates, DK profiles, and downloads | [Cookbook](cookbook.md) |
| Move code from `digitick/sepa-xml` in PHP | [Migrating from PHP](migrating-from-php.md) |
| Diagnose `SepaError` variants and common bank rejections | [Troubleshooting](troubleshooting.md) |
| Review resource limits, XML escaping, and privacy guarantees | [Security](security.md) |

This package is written from public ISO 20022 and EPC specifications and verified against fixtures recorded from `digitick/sepa-xml` 3.2.0. It contains no code from the upstream package.

Community package, not affiliated with Laravel.
