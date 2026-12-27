# Changelog

All notable changes to this package. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow the package standards'
versioning rules: while the version is `0.x`, a minor release may break, a patch never does.

## [Unreleased]

## [0.4.0] - 2026-12-27

Requires `laravel-rust` 0.7 (was 0.5).

### Changed

- **Breaking:** requires `laravel-rust` 0.7 (was 0.5).

### Migration from 0.3
Update your dependencies in `Cargo.toml`.
Before:

```toml
[dependencies]
laravel-rust = "0.5"
laravel-rust-sepa-xml = "0.3"
```

After:

```toml
[dependencies]
laravel-rust = "0.7"
laravel-rust-sepa-xml = "0.4"
```

If you use only `laravel-rust-sepa-xml-core`, update it to `"0.4"`. The core crate remains independent of Laravel.

## [0.3.0] - 2026-12-23

Requires `laravel-rust` 0.5 (was 0.4).

### Changed

- **Breaking:** requires `laravel-rust` 0.5 (was 0.4).

### Added

- A Discord community badge, a "Questions and help" contact in the issue chooser and `SUPPORT.md`.

### Fixed

- The install line in the README and the requirement line in the getting-started guide name the current versions.

### Migration from 0.2

Update your dependencies in `Cargo.toml`.

Before:

```toml
[dependencies]
laravel-rust = "0.4"
laravel-rust-sepa-xml = "0.2"
```

After:

```toml
[dependencies]
laravel-rust = "0.5"
laravel-rust-sepa-xml = "0.3"
```

If you use only `laravel-rust-sepa-xml-core`, update it to `"0.3"`. The core crate remains independent of Laravel.

## [0.2.0] - 2026-12-17

Requires `laravel-rust` 0.4 (was 0.3).

### Changed

- **Breaking:** requires `laravel-rust` 0.4 (was 0.3).

### Migration from 0.1

Update your dependencies in `Cargo.toml`.

Before:

```toml
[dependencies]
laravel-rust = "0.3"
laravel-rust-sepa-xml = "0.1"
```

After:

```toml
[dependencies]
laravel-rust = "0.4"
laravel-rust-sepa-xml = "0.2"
```

If you use only `laravel-rust-sepa-xml-core`, update it to `"0.2"`. The core crate remains independent of Laravel.

## [0.1.0] - 2026-12-15

Requires `laravel-rust` 0.3 (adapter crate); `laravel-rust-sepa-xml-core` has no framework dependency.

### Added

- Independent framework-free core crate (`laravel-rust-sepa-xml-core`, zero runtime dependencies, `#![forbid(unsafe_code)]`) reproducing the public behaviour of `digitick/sepa-xml` 3.2.0 across all 23 ISO 20022 `pain.001` (11 credit transfer) and `pain.008` (12 direct debit) message schemas.
- Direct document models (`CreditTransferFile`, `DirectDebitFile`, `GroupHeader`, `CreditTransferPaymentInfo`, `DirectDebitPaymentInfo`, `CreditTransferTransaction`, `DirectDebitTransaction`) and atomic single-shot convenience builders (`CreditTransferBuilder`, `DirectDebitBuilder`).
- Exact minor-unit integer monetary arithmetic (`Amount`, `format_cents`, `checked_control_sum`) enforcing positive SEPA amounts (`1..=99_999_999_999` cents) and ISO 20022 18-digit control sums, plus strict calendar date and RFC 3339 timestamp types (`SepaDate`, `SepaDateTime`).
- Per-document EPC217-08 SEPA Basic Latin text sanitisation (`Sanitizer::default_sepa`, `Sanitizer::custom`, `Sanitizer::disabled`) with pre/post byte bounds, XML 1.0 character validation, and unconditional XML escaping.
- Built-in pure-Rust schema validator (`validate_xml`, `validate_xml_with_limits`, `validate_credit_transfer`, `validate_direct_debit`) covering the SEPA payment-initiation element subset across all 23 schemas in `ValidationMode::Iso20022` and `ValidationMode::StrictEpc` modes, with bounded parser memory and zero C `libxml2` dependency.
- Laravel for Rust 0.3 adapter crate (`laravel-rust-sepa-xml`) providing `SepaXmlServiceProvider`, `SepaXmlConfig`, `SepaXmlManager`, and `SepaXmlResponse` (`Content-Type: application/xml; charset=utf-8`, `Cache-Control: no-store`, `X-Content-Type-Options: nosniff`, and bounded RFC 5987 attachment filenames).
- Typed `#[non_exhaustive]` errors (`SepaError`, `SepaXmlResponseError`) and redacted `Debug` implementations that never echo raw banking identifiers or counterparty data, configurable resource `Limits`, four LibFuzzer targets with seed corpora, and full documentation in `docs/`.
- Documented intentional differences from `digitick/sepa-xml` 3.2.0 covering XSD-valid `<InitgPty><Id>` and `<AmdmntInfDtls>` ordering, variant 2/3 `<LclInstrm>` and agent rules, typed `SequenceType`, structured `<PstlAdr>` literal `"0"` preservation, positive integer amounts, atomic failed-render retries, pre-render direct debit validation, and built-in schema validation.
