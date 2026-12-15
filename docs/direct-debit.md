# Direct debits

Generate ISO 20022 SEPA Direct Debit (`pain.008`) files across all 12 supported versions, with typed sequence types, creditor identifiers, mandates, and XSD-valid mandate amendments.

## Supported `pain.008` versions

The default direct debit format is `pain.008.001.09`. All 12 supported formats are:

| Format | BIC tag | `<UETR>` & `<Flr>` | Structured `<PstlAdr>` | `SMNDA` location | Local instruments |
| --- | --- | --- | --- | --- | --- |
| `pain.008.001.02` | `<BIC>` | No | Yes | `<OrgnlDbtrAcct><Id><Othr>` | `CORE`, `B2B`, `COR1` |
| `pain.008.001.03` – `pain.008.001.07` | `<BICFI>` | No | Yes | `<OrgnlDbtrAcct><Id><Othr>` | `CORE`, `B2B`, `COR1` |
| `pain.008.001.08`, `001.09` (default), `001.10`, `001.11` | `<BICFI>` | Yes | Yes | `<OrgnlDbtrAcct><Id><Othr>` | `CORE`, `B2B`, `COR1` |
| `pain.008.002.02` (variant 2) | `<BIC>` (required) | No | `<Ctry>` / `<AdrLine>` only | `<OrgnlDbtrAgt><FinInstnId><Othr>` | `CORE`, `B2B` |
| `pain.008.003.02` (variant 3) | `<BIC>` (`NOTPROVIDED` allowed) | No | `<Ctry>` / `<AdrLine>` only | `<OrgnlDbtrAgt><FinInstnId><Othr>` | `CORE`, `B2B` |

## Required direct debit fields

Pre-render validation (`validate()` and `as_xml()`) enforces every structural SEPA Direct Debit requirement before emitting XML:

1. At least one payment block (`SepaError::EmptyTransferFile`).
2. At least one transaction per payment block (`SepaError::EmptyPaymentBlock`).
3. A typed `SequenceType` on every payment block (`Frst`, `Rcur`, `Ooff`, or `Fnal`), otherwise `SepaError::MissingRequiredField { field: "SeqTp", .. }`.
4. A non-empty creditor scheme identifier (`with_creditor_id(...)`), otherwise `SepaError::MissingRequiredField { field: "CdtrSchmeId", .. }`.
5. A non-empty mandate identifier (`with_mandate_id(...)`) and valid calendar signature date (`with_mandate_sign_date(...)`) on every transaction, otherwise `SepaError::MissingRequiredField` for `"MndtId"` or `"DtOfSgntr"`.

## Convenience builder defaults

`DirectDebitBuilder` applies SEPA Direct Debit defaults while keeping finalization strictly atomic:

- **Default due date (`<ReqdColltnDt>`):** today + 5 calendar days (UTC) when unset. Use `set_today(date)` in tests.
- **Default local instrument:** `LocalInstrumentCode::Core` (`CORE`). Override with `with_local_instrument(LocalInstrumentCode::B2b)` or `Cor1`.
- **Default batch booking:** `None` (omitted from `<PmtInf>` unless set explicitly).
- **Default end-to-end ID:** `{payment_block_id}{zero_based_tx_index}` when unset.
- **Remittance:** both structured creditor reference (`SCOR`, with optional `<Issr>`) and unstructured `<Ustrd>` are optional and supported consistently.

## Creditor and debtor details

- **Creditor postal address (`<Cdtr><PstlAdr>`):** set via `DirectDebitPaymentInfo::with_postal_address(...)`. On variant 1, emits `<StrtNm>`, `<BldgNb>`, `<PstCd>`, `<TwnNm>`, and uppercased `<Ctry>`; on variants 2 and 3, emits uppercased `<Ctry>` only. Literal `"0"` values are preserved.
- **Debtor postal address (`<Dbtr><PstlAdr>`):** set via `DirectDebitTransaction::with_postal_address(...)`. On variant 1, emits `<StrtNm>`, `<BldgNb>`, `<Flr>` (v8+ only), `<PstCd>`, `<TwnNm>`, `<Ctry>`, and `<AdrLine>`; on variants 2 and 3, emits `<Ctry>` and `<AdrLine>` only. Literal `"0"` values are preserved.
- **Ultimate debtor (`<UltmtDbtr><Nm>`):** set via `with_ultimate_debtor(...)`.
- **Final collection date metadata:** `with_final_collection_date(SepaDate)` stores metadata inspectable via `final_collection_date()` (not emitted into XML, matching `digitick/sepa-xml` 3.2.0).

## Mandate amendments

Attach a `MandateAmendment` to `DirectDebitTransaction::with_amendment(...)`:

```rust
use laravel_rust_sepa_xml::{
    Amount, DirectDebitBuilder, DirectDebitPaymentInfo, DirectDebitTransaction,
    MandateAmendment, SepaDate, SequenceType,
};

fn build_amended_collection() -> Result<String, laravel_rust_sepa_xml::SepaError> {
    let mut builder = DirectDebitBuilder::new("MSG-SDD-AMD-1", "Example Corp");
    builder.add_payment_info(
        "recurring",
        DirectDebitPaymentInfo::new("PMT-SDD-1", "Example Corp", "BE00000000000000")
            .with_bic("TESTBEB0XXX")
            .with_sequence_type(SequenceType::Rcur)
            .with_creditor_id("BE00ZZZ0000000001")
            .with_due_date(SepaDate::from_ymd(2026, 6, 25)?),
    )?;
    builder.add_transfer(
        "recurring",
        DirectDebitTransaction::new(
            Amount::from_cents(3000)?,
            "Jane Van Placeholder",
            "BE00000000000001",
        )
        .with_bic("TESTBEB0")
        .with_mandate_id("MNDT-NEW-001")
        .with_mandate_sign_date(SepaDate::from_ymd(2026, 1, 15)?)
        .with_amendment(
            MandateAmendment::default()
                .with_original_mandate_id("MNDT-OLD-001")
                .with_amended_debtor_account(true),
        ),
    )?;
    Ok(builder.as_xml()?.to_owned())
}
```

`<OrgnlMndtId>` is always emitted before `<OrgnlDbtrAcct>` or `<OrgnlDbtrAgt>` in ISO 20022 XSD order. On `pain.008.002.02` and `pain.008.003.02`, an amended debtor account emits `<OrgnlDbtrAgt><FinInstnId><Othr><Id>SMNDA</Id></Othr></FinInstnId></OrgnlDbtrAgt>`, while supplying only `original_debtor_iban` emits `<OrgnlDbtrAcct><Id><IBAN>...</IBAN></Id></OrgnlDbtrAcct>`.
