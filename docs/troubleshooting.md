# Troubleshooting

Diagnose `SepaError` variants, schema validation failures, and common bank portal rejections when generating SEPA XML payment files.

## Error reference

| Error | Cause | Fix |
| --- | --- | --- |
| `SepaError::InvalidMessageFormat` | Format string does not match `<4 letters>.<3 digits>.<3 digits>.<2 digits>`. | Pass a valid ISO 20022 identifier such as `"pain.001.001.09"` or use `MessageFormat::default_credit_transfer()`. |
| `SepaError::UnsupportedMessageFormat` | Format is outside the 23 supported `pain.001`/`pain.008` versions, or a `pain.008` format was passed to a credit transfer (or vice versa). | Pick one of `MessageFormat::supported()` matching the document family. |
| `SepaError::InvalidAmount` | Transaction amount is `0` or exceeds `99_999_999_999` cents (`999999999.99`). | Pass strictly positive integer cents in `1..=99_999_999_999`. |
| `SepaError::AmountOverflow` | Total `<CtrlSum>` overflowed `u64` or exceeded ISO 20022 `DecimalNumber`'s 18 total digits (`9_999_999_999_999_999.99`). | Split the batch into smaller payment files. |
| `SepaError::InvalidBic` | An empty string `""` was passed to `with_bic("")`. | Omit `with_bic(...)` for IBAN-only transfers, or supply a valid 8- or 11-character BIC. |
| `SepaError::InvalidDate` | Impossible calendar date (such as `2026-02-31` or `2025-02-29`) or unsupported string syntax. | Use `SepaDate::from_ymd`, `parse_iso("YYYY-MM-DD")`, or `parse_flexible("DD.MM.YYYY")` with a valid calendar date. |
| `SepaError::EmptyTransferFile` | Rendered a document with zero `<PmtInf>` blocks. | Add at least one payment block with `add_payment_info`. |
| `SepaError::EmptyPaymentBlock` | A `<PmtInf>` block has zero transactions. | Add at least one transaction to every payment block before calling `as_xml()`. |
| `SepaError::MissingRequiredField` | A required field (`MsgId`, `Nm`, `PmtInfId`, `IBAN`, `SeqTp`, `CdtrSchmeId`, `MndtId`, `DtOfSgntr`, or default initiating party name) is missing or empty. | Populate the named `field` at the reported `payment_index` / `transaction_index`. |
| `SepaError::SchemaIncompatibility` | Used a feature forbidden by the selected legacy variant: `<LclInstrm>` on `pain.001.002.03`/`003.03`, or missing BIC on `pain.001.002.03`/`pain.008.002.02` with `omit_agent_if_bic_missing = false`. | Switch to a variant 1 format (such as `pain.001.001.09`), supply a BIC, or enable the bank-profile omit flag when targeting a compatible profile. |
| `SepaError::DuplicatePaymentBlock` / `UnknownPaymentBlock` | Reused a payment block name or added a transfer to a block name that does not exist on a convenience builder. | Use unique block names and call `add_payment_info` before `add_transfer`. |
| `SepaError::AlreadyFinalized` | Tried to mutate a `CreditTransferBuilder` or `DirectDebitBuilder` after `as_xml()` succeeded. | Create a new builder for each file; `as_xml()` can still be called repeatedly to read the cached XML. |
| `SepaError::LimitExceeded` | Exceeded `max_payment_blocks`, `max_transactions`, `max_xml_bytes`, `max_parser_bytes`, `max_string_bytes`, or `max_address_lines`. | Reduce input size or raise the ceiling explicitly via `Limits`. |
| `SepaError::FieldTooLong` | An identifier or text field exceeded its ISO 20022 character limit (for example `MsgId` > 35 characters). | Shorten the reported `field` to at most `max` characters; financial identifiers are never silently truncated. |
| `SepaError::InvalidXmlCharacter` | A raw field or custom/disabled sanitizer output contained an XML 1.0 forbidden control character (`U+0000`–`U+0008`, `U+000B`, `U+000C`, `U+000E`–`U+001F`, `U+FFFE`, `U+FFFF`). | Use `Sanitizer::default_sepa()` or strip forbidden control characters before returning from a custom callback. |
| `SepaXmlResponseError::InvalidFilename` | Attachment filename was blank, exceeded 255 bytes, or contained control characters, `/`, `\`, `"`, or `;`. | Pass a plain basename up to 255 UTF-8 bytes such as `"sepa-2026-06.xml"`. |

## Frequently asked questions

### My bank rejects the timezone offset in `<CreDtTm>`

Some banks reject `+00:00` in `<CreDtTm>`. Set a timezone-free format on the group header:

```rust
use laravel_rust_sepa_xml::{GroupHeader, SepaDateTime};

let header = GroupHeader::new("MSG-001", "Example Corp")
    .with_creation_date_time(SepaDateTime::now_utc())
    .with_creation_date_time_format(r"Y-m-d\TH:i:s");
assert_eq!(header.message_id, "MSG-001");
```

### My bank rejects `xsi:schemaLocation` on `<Document>`

Disable it with `file.with_schema_location(false)` or `builder.set_schema_location(false)?`.

### Why does `validate_xml(..., ValidationMode::StrictEpc)` fail on a CHF transfer?

EPC SEPA rulebooks require `EUR`. For non-`EUR` ISO 20022 variant 1 transfers (such as Swiss `CHF` pain.001), validate with `ValidationMode::Iso20022`.

### Why don't errors print the failing IBAN or counterparty name?

By design. `SepaError`, `SchemaValidationError`, and `Debug` implementations omit raw banking values so logs and error trackers never leak sensitive payment data. See [Security](security.md).
