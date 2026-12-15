# Validation and sanitisation

Validate generated or external SEPA XML across the SEPA element subset of all 23 ISO 20022 schemas without C `libxml2`, sanitise text to EPC217-08 Basic Latin, and format exact integer amounts and calendar dates.

## Built-in ISO 20022 and strict EPC validation

Call `validate_xml(xml, mode)`, `validate_xml_with_limits(xml, mode, limits)`, `file.validate_schema(mode)`, or `builder.validate_schema(mode)` to verify a document against the rules for its declared `pain` schema.

The built-in validator covers the SEPA payment-initiation element subset across all 23 supported `pain.001` and `pain.008` schemas without bundling third-party XSD files or linking C `libxml2`. For documents that use optional non-SEPA ISO 20022 extensions or proprietary bank XSDs, validate the rendered XML string with an external XSD validator.

- **`ValidationMode::Iso20022`** checks base ISO 20022 XSD structure for the SEPA element subset, child element sequence order, version-gated tags, optional `<PmtInf><CtrlSum>`, `<ReqdExctnDt>` `<Dt>` or `<DtTm>` choices on `pain.001.001.08+`, datatype patterns (`IBAN2007Identifier`, `BIC`/`BICFI`, `CountryCode`, `UUIDv4Identifier`, `ISODate`, `ISODateTime`, field lengths), and `<NbOfTxs>` / `<CtrlSum>` arithmetic consistency. Variant 1 permits non-EUR ISO 4217 currencies (such as `CHF`), up to 7 `<AdrLine>` elements, and 140-character party names; variants 2 and 3 enforce `EUR`, up to 2 `<AdrLine>` elements, 70-character party names, and SEPA restricted identifier rules.
- **`ValidationMode::StrictEpc`** enforces all base ISO 20022 rules plus EPC132-08 / EPC130-08 / EPC131-08 restrictions on every version: `EUR`-only currency, positive amounts up to `999999999.99` with 2 fractional digits, required `<PmtInf><CtrlSum>`, `<ReqdExctnDt><Dt>` (no `<DtTm>`), 70-character party names (`<Nm>`), at most 2 `<AdrLine>` elements, `<TwnNm>` and `<Ctry>` required whenever any structured `<PstlAdr>` field is present, single-scheme `CORE` or `B2B` (no `COR1` and no mixed schemes) on `pain.008`, SEPA Basic Latin restricted identifiers, and `RestrictedPersonIdentifierSEPA` on `<CdtrSchmeId>`.

```rust
use laravel_rust_sepa_xml::{ValidationMode, validate_xml};

fn check_sepa(xml: &str) -> Result<bool, laravel_rust_sepa_xml::SepaError> {
    let report = validate_xml(xml, ValidationMode::StrictEpc)?;
    for err in &report.errors {
        eprintln!("{} [{}]: {}", err.path, err.rule, err.message);
    }
    Ok(report.valid)
}
```

Diagnostics report only the element path, rule identifier, and violation summary—never raw IBANs, BICs, names, or amounts.

## Text sanitisation (`Sanitizer`)

By default, every document uses `Sanitizer::default_sepa()`, an independently authored EPC217-08 Basic Latin transliterator and filter:

- Preserves ASCII letters (`A`–`Z`, `a`–`z`), digits (`0`–`9`), and `/ - ? : ( ) . , ' +` plus space (`0x20`).
- Transliterates German umlauts and sharp-s (`Ä`/`Ö`/`Ü`/`ä`/`ö`/`ü`/`ß` -> `Ae`/`Oe`/`Ue`/`ae`/`oe`/`ue`/`ss`) and European Latin diacritics (`Café` -> `Cafe`, `Ångström` -> `Angstroem`).
- Replaces every remaining character (control characters, newlines, tabs, bidi overrides, symbols, emojis, non-Latin scripts) with a single ASCII space.

You can override sanitisation per file or builder without mutating global state:

- `Sanitizer::default_sepa()` — default EPC217-08 SEPA Basic Latin transliteration.
- `Sanitizer::disabled()` — pass-through; the caller owns SEPA character-set compliance.
- `Sanitizer::custom(|text| ...)` — thread-safe callback (`Send + Sync + 'static`).

Regardless of sanitizer mode, the writer enforces `max_string_bytes` before and after sanitization, rejects XML 1.0 forbidden control characters with `SepaError::InvalidXmlCharacter`, and unconditionally XML-escapes every emitted text node and attribute.

## Exact integer amounts

`Amount` accepts strictly positive minor units (cents) in `1..=99_999_999_999` (`0.01` to `999999999.99`):

- `Amount::from_cents(0)` and `Amount::from_cents(100_000_000_000)` return `Err(SepaError::InvalidAmount)`.
- `format_cents(u64)` formats any cent value locale-independently using integer quotient and remainder (`0` -> `"0.00"`, `12550` -> `"125.50"`).
- `<CtrlSum>` totals use `checked_control_sum` and reject integer overflow or totals exceeding ISO 20022 `DecimalNumber`'s 18 total digits (`9_999_999_999_999_999.99`) with `SepaError::AmountOverflow`.

## Dates and timestamps

- `SepaDate::from_ymd(year, month, day)`, `SepaDate::parse_iso("2026-06-20")`, and `SepaDate::parse_flexible("15.01.2026")` validate real calendar dates and reject impossible dates such as `2026-02-31` or `2025-02-29` with `SepaError::InvalidDate`.
- `SepaDateTime::now_utc()`, `SepaDateTime::from_utc(...)`, and `SepaDateTime::parse_rfc3339(...)` format `<CreDtTm>` as RFC 3339 (`YYYY-MM-DDTHH:MM:SS+00:00`) by default, or with a PHP-style pattern via `GroupHeader::with_creation_date_time_format("Y-m-d\\TH:i:s")` for banks that reject timezone offsets.
