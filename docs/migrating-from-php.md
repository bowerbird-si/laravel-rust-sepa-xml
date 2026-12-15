# Migrating from PHP

Side-by-side mapping from `digitick/sepa-xml` 3.2.0 in PHP to `laravel-rust-sepa-xml`, including every intentional difference and what to do instead.

## Before and after

In PHP (`digitick/sepa-xml`):

```php
$credit = TransferFileFacadeFactory::createCustomerCredit('MSG-001', 'Example Corp');
$credit->addPaymentInfo('invoices', [
    'id'                => 'PMT-001',
    'debtorName'        => 'Example Corp',
    'debtorAccountIBAN' => 'BE00000000000000',
    'debtorAgentBIC'    => 'TESTBEB0XXX',
]);
$credit->addTransfer('invoices', [
    'amount'                => 12550,
    'creditorIban'          => 'BE00000000000001',
    'creditorBic'           => 'TESTBEB0',
    'creditorName'          => 'Jane Van Placeholder',
    'remittanceInformation' => 'Invoice 2026-001',
]);
$xml = $credit->asXML();
```

In Rust (`laravel-rust-sepa-xml`):

```rust
use laravel_rust_sepa_xml::{
    Amount, CreditTransferBuilder, CreditTransferPaymentInfo, CreditTransferTransaction,
    Remittance,
};

fn create_credit_transfer() -> Result<String, laravel_rust_sepa_xml::SepaError> {
    let mut builder = CreditTransferBuilder::new("MSG-001", "Example Corp");
    builder.add_payment_info(
        "invoices",
        CreditTransferPaymentInfo::new("PMT-001", "Example Corp", "BE00000000000000")
            .with_bic("TESTBEB0XXX"),
    )?;
    builder.add_transfer(
        "invoices",
        CreditTransferTransaction::new(
            Amount::from_cents(12550)?,
            "Jane Van Placeholder",
            "BE00000000000001",
        )
        .with_bic("TESTBEB0")
        .with_remittance(Remittance::default().with_unstructured("Invoice 2026-001")),
    )?;
    Ok(builder.as_xml()?.to_owned())
}
```

## API mapping

| PHP (`digitick/sepa-xml` 3.2.0) | Rust (`laravel-rust-sepa-xml`) |
| --- | --- |
| `TransferFileFacadeFactory::createCustomerCredit` | `CreditTransferBuilder::new` (or `SepaXmlManager::credit_transfer`) |
| `TransferFileFacadeFactory::createDirectDebit` | `DirectDebitBuilder::new` (or `SepaXmlManager::direct_debit`) |
| `GroupHeader` | `GroupHeader::new` |
| `PaymentInformation` | `CreditTransferPaymentInfo` / `DirectDebitPaymentInfo` |
| `CustomerCreditTransferInformation` | `CreditTransferTransaction` |
| `CustomerDirectDebitTransferInformation` | `DirectDebitTransaction` |
| `CustomerCreditTransferFile` | `CreditTransferFile` |
| `CustomerDirectDebitTransferFile` | `DirectDebitFile` |
| `MessageFormat` | `MessageFormat::parse`, `MessageFormat::supported` |
| `BaseDomBuilder::asXml` | `file.as_xml()` / `builder.as_xml()` |
| `DomBuilderFactory` schema-location flag | `with_schema_location(bool)` / `set_schema_location(bool)` |
| Bank profile flags (omit header CtrlSum / agents) | `BankProfileOptions` |
| Global sanitizer static callbacks | Per-document `Sanitizer::default_sepa()`, `Sanitizer::custom(...)`, `Sanitizer::disabled()` |
| `asDoc()` mutable DOM handle | Not exposed; parse the returned UTF-8 XML string with your XML library |
| `validate()` / XSD validation | `validate()` (structural) and `validate_xml(xml, ValidationMode)` (schema) |
| Money integer formatting | `Amount::from_cents(u64)` and `format_cents(u64)` |

## Intentional differences from PHP

Every diverged row in [`parity.toml`](../parity.toml) is listed below:

1. **Unsupported message formats (`format.parse`):** `MessageFormat::parse` accepts any well-formed four-part identifier, but rendering and schema validation reject formats outside the 23-format catalogue with `SepaError::UnsupportedMessageFormat` instead of emitting unverified XML.
2. **Initiating party organisation identification (`group-header.initiating-party-id`):** Always emits `<Id>`, `<SchmeNm>`, `<Issr>` in ISO 20022 XSD order and wraps organisation identification in `<OrgId><Othr>` on all variants. PHP emits `<Issr>` before `<SchmeNm>` on credit transfers and bare text inside `<InitgPty><Id>` on variants 2 and 3, failing XSD validation.
3. **Local instrument on legacy credit transfers (`payment-info.local-instrument`, `credit-transfer.tx-payment-type`):** Rejects payment-block and transaction-level `<LclInstrm>` on `pain.001.002.03` and `pain.001.003.03` with `SepaError::SchemaIncompatibility` because those XSDs forbid `<LclInstrm>`.
4. **Direct debit sequence types (`payment-info.sequence-type`):** Restricted to `SequenceType::{Frst, Rcur, Ooff, Fnal}` instead of arbitrary non-empty strings.
5. **BIC handling and legacy agent rules (`agent.bic-optional`):** Empty-string `""` BICs return `SepaError::InvalidBic`; missing BICs on variant 2 (`pain.001.002.03`, `pain.008.002.02`) return `SepaError::SchemaIncompatibility` unless `omit_agent_if_bic_missing` is enabled; missing creditor BIC on `pain.001.003.03` omits `<CdtrAgt>` instead of emitting XSD-invalid `NOTPROVIDED`.
6. **Structured postal addresses (`payment-info.creditor-postal-address`, `credit-transfer.postal-address`, `direct-debit.postal-address`):** Emits `<PstlAdr>` whenever any supported field is non-empty (without requiring `<Ctry>` or `<AdrLine>` on credit transfers) and preserves literal `"0"` values (ground floor `"0"`, building number `"0"`).
7. **Direct debit mandate amendments (`direct-debit.amendments`):** Always emits `<OrgnlMndtId>` before `<OrgnlDbtrAcct>` or `<OrgnlDbtrAgt>` per ISO 20022 XSD order, and places `SMNDA` under `<OrgnlDbtrAgt>` (or `<IBAN>` under `<OrgnlDbtrAcct>`) on `pain.008.002.02` and `pain.008.003.02`.
8. **Monetary amounts and control sums (`value.amount`):** Enforces strictly positive SEPA transaction amounts (`1..=99_999_999_999` cents) and uses checked integer arithmetic with an 18-digit `DecimalNumber` cap instead of floating-point formatting.
9. **Default character-set sanitisation (`sanitization.default`):** Uses an independently authored EPC217-08 and Unicode transliteration mapping rather than copying PHP's LGPL table. SEPA Basic Latin filtering and common European Latin transliterations match.
10. **Convenience builder finalization and output (`builder.convenience-api`):** Finalization is strictly atomic (a failed render followed by adding transactions and retrying never duplicates `<PmtInf>` blocks), no mutable DOM handle is exposed, and both credit transfer and direct debit convenience builders support optional structured remittance (with optional issuer) and optional unstructured remittance consistently.
11. **Pre-render structural validation (`validation.transfer-file`):** Rejects empty direct debit payment blocks and direct debit transactions missing `<MndtId>` or `<DtOfSgntr>` with typed pre-render `SepaError` values instead of emitting invalid XML or crashing at render time.
12. **Built-in schema validation (`validation.xsd`):** Validates all 23 supported ISO 20022 schemas in pure Rust (with `ValidationMode::Iso20022` and `ValidationMode::StrictEpc`) without bundling third-party XSD files or linking C `libxml2`. Validate against custom bank-proprietary XSD files externally using the rendered XML string.
