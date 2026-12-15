# Security

Security boundaries, resource limits, XML escaping guarantees, privacy protections, and fuzz testing for `laravel-rust-sepa-xml`.

For reporting vulnerabilities privately, see [SECURITY.md](../SECURITY.md). The full threat analysis lives in [design/threat-model.md](../design/threat-model.md).

## Trust boundary

SEPA XML payment files move money when uploaded to a bank or clearing house. Every caller-supplied name, address, identifier, remittance string, date, amount, and custom sanitiser callback output is treated as untrusted input.

## What the package enforces

- **No `unsafe` code and no panicking unwraps:** both crates enforce `#![forbid(unsafe_code)]`, `clippy::unwrap_used = "deny"`, and `clippy::expect_used = "deny"`.
- **Unconditional XML escaping and static tags:** element and attribute names come only from compile-time constants. Text nodes unconditionally escape `&`, `<`, and `>`; attribute values escape `&`, `<`, `>`, `"`, and `'`. No DTDs, `<!DOCTYPE`, or custom entity declarations are emitted, and the built-in XML validator rejects them on input.
- **Custom sanitiser trust boundary:** whether you use `Sanitizer::default_sepa()`, `Sanitizer::disabled()`, or `Sanitizer::custom(...)`, every string is bounded by `max_string_bytes` both before and after sanitisation, checked for XML 1.0 forbidden control characters (`SepaError::InvalidXmlCharacter`), and XML-escaped when written.
- **Exact integer arithmetic:** `Amount` accepts only integer minor units (`1..=99_999_999_999` cents). Control sums use checked arithmetic (`checked_control_sum`) with an 18-digit ISO 20022 ceiling (`SepaError::AmountOverflow`).
- **Atomic finalization:** convenience builders validate and serialize without mutating counters or duplicating payment blocks on error, and freeze after a successful render (`SepaError::AlreadyFinalized`).
- **Privacy in diagnostics:** `SepaError`, `SchemaValidationError`, and redacted `Debug` implementations on payment models never echo raw IBANs, BICs, creditor IDs, counterparty names, or amounts.
- **Safe Laravel download headers:** `SepaXmlResponse` always sets `Content-Type: application/xml; charset=utf-8`, `X-Content-Type-Options: nosniff`, and `Cache-Control: no-store`, and rejects oversized (> 255 bytes), blank, header-injection, and path-separator attachment filenames.
- **Bounded XML parsing:** `validate_xml` and `validate_xml_with_limits` reject non-`<Document>` roots at the opening tag, reject DTD/`<!DOCTYPE` and custom entities, enforce nesting depth (`32`) and pre-allocation parser memory budgets derived from `max_xml_bytes`. On external XML, `Limits` enforces `max_xml_bytes`, `max_payment_blocks`, `max_transactions`, and the derived `max_parser_bytes` budget; `max_string_bytes` applies on the generation path.

## Resource limits

Every document enforces configurable bounds via `Limits` (default values shown):

| Limit | Default | Error when exceeded |
| --- | --- | --- |
| `max_payment_blocks` | `10_000` | `SepaError::LimitExceeded { limit: "max_payment_blocks", .. }` |
| `max_transactions` | `100_000` | `SepaError::LimitExceeded { limit: "max_transactions", .. }` |
| `max_xml_bytes` | `64 MiB` (`67_108_864`) | `SepaError::LimitExceeded { limit: "max_xml_bytes", .. }` |
| `max_string_bytes` | `4_096` bytes (pre- and post-sanitiser) | `SepaError::LimitExceeded { limit: "max_string_bytes", .. }` |

## What your application must still do

- **Authorise payment creation and downloads:** enforce authentication, role checks, dual approval, and CSRF protection on any route that triggers payment file generation or download.
- **Verify IBAN checksums and account ownership:** the built-in schema validator checks ISO 20022 `IBAN2007Identifier` syntax, not ISO 7064 MOD 97-10 check digits or beneficiary ownership. Validate IBAN check digits and bank-account ownership before queuing transfers.
- **Bound custom callbacks:** if you pass a `Sanitizer::custom` closure, keep it deterministic, side-effect free, and fast—post-callback byte limits cap the output length, not unbounded loops inside your closure.
- **Protect generated files at rest and in transit:** transmit payment files over TLS and store archived SEPA XML files encrypted with strict access controls.

## Fuzzing

Four LibFuzzer targets with committed seed corpora live under `fuzz/`:

- `sanitize` — exercises `default_sanitize` on arbitrary inputs.
- `callback_xml` — exercises custom sanitizer callback trust boundaries, field bounds, and XML escaping.
- `format_and_amount` — exercises `MessageFormat::parse`, `format_cents`, and `Amount::from_cents`.
- `serialize_and_validate` — exercises `SepaDate::parse_flexible`, `SepaDateTime::parse_rfc3339`, default and disabled sanitizers, full `pain.001` / `pain.008` serialization, and `validate_xml` round-trips.
