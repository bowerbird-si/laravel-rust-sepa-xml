# Cookbook

End-to-end recipes for multi-batch payroll transfers, recurring direct debits with mandate amendments, German DK bank profiles, Laravel HTTP downloads, and custom sanitisation.

## Multi-batch payroll with structured creditor references

**Goal:** Build a `pain.001.001.09` file containing two payment blocks (one batch-booked EUR vendor run with ISO 11649 `SCOR` remittance, and one CHF payroll block) and verify base ISO 20022 validity.

```rust
use laravel_rust_sepa_xml::{
    Amount, CreditTransferBuilder, CreditTransferPaymentInfo, CreditTransferTransaction,
    InstructionPriority, Remittance, SepaDate, ValidationMode, validate_xml,
};

fn build_multi_batch() -> Result<String, laravel_rust_sepa_xml::SepaError> {
    let mut builder = CreditTransferBuilder::new("MSG-PAYROLL-2026-06", "Example Corp");

    builder.add_payment_info(
        "vendors",
        CreditTransferPaymentInfo::new("PMT-VENDORS", "Example Corp", "BE00000000000000")
            .with_bic("TESTBEB0XXX")
            .with_batch_booking(true)
            .with_due_date(SepaDate::from_ymd(2026, 6, 20)?),
    )?;
    builder.add_transfer(
        "vendors",
        CreditTransferTransaction::new(
            Amount::from_cents(19995)?,
            "Placeholder Holdings",
            "BE00000000000001",
        )
        .with_bic("TESTBEB0")
        .with_end_to_end_id("INV-2026-0042")
        .with_remittance(
            Remittance::default()
                .with_creditor_reference("RF00123456")
                .with_issuer("ISO"),
        ),
    )?;

    builder.add_payment_info(
        "payroll-ch",
        CreditTransferPaymentInfo::new("PMT-SALA-CH", "Example Corp", "CH0000000000000000000")
            .with_bic("TESTCHB0XXX")
            .with_origin_currency("CHF")
            .with_instruction_priority(InstructionPriority::High)
            .with_category_purpose("SALA")
            .with_due_date(SepaDate::from_ymd(2026, 6, 25)?),
    )?;
    builder.add_transfer(
        "payroll-ch",
        CreditTransferTransaction::new(
            Amount::from_cents(250000)?,
            "Jane Van Placeholder",
            "CH0000000000000000001",
        )
        .with_bic("TESTCHB0")
        .with_currency("CHF")
        .with_purpose("SALA")
        .with_remittance(Remittance::default().with_unstructured("Salary 2026-06")),
    )?;

    let xml = builder.as_xml()?.to_owned();
    let report = validate_xml(&xml, ValidationMode::Iso20022)?;
    assert!(report.valid);
    Ok(xml)
}
```

**How it works and pitfalls:** Use `ValidationMode::Iso20022` for non-`EUR` variant 1 documents because `ValidationMode::StrictEpc` restricts `<InstdAmt Ccy>` to `EUR`. When both `creditor_reference` and `unstructured` are set on `Remittance`, only `<Strd>` is emitted.

## Recurring SEPA Direct Debit with mandate amendment

**Goal:** Collect a recurring `pain.008.001.09` subscription where the customer switched debtor accounts under an existing mandate (`SMNDA`) and provided a structured debtor address.

```rust
use laravel_rust_sepa_xml::{
    Amount, DirectDebitBuilder, DirectDebitPaymentInfo, DirectDebitTransaction,
    MandateAmendment, PostalAddress, Remittance, SepaDate, SequenceType, ValidationMode,
    validate_xml,
};

fn build_sdd_collection() -> Result<String, laravel_rust_sepa_xml::SepaError> {
    let mut builder = DirectDebitBuilder::new("MSG-SDD-2026-06", "Example Corp");

    builder.add_payment_info(
        "subscriptions",
        DirectDebitPaymentInfo::new("PMT-SUBS-06", "Example Corp", "BE00000000000000")
            .with_bic("TESTBEB0XXX")
            .with_sequence_type(SequenceType::Rcur)
            .with_creditor_id("BE00ZZZ0000000001")
            .with_due_date(SepaDate::from_ymd(2026, 6, 25)?),
    )?;

    builder.add_transfer(
        "subscriptions",
        DirectDebitTransaction::new(
            Amount::from_cents(4999)?,
            "Jane Van Placeholder",
            "BE00000000000001",
        )
        .with_bic("TESTBEB0")
        .with_mandate_id("MNDT-2026-001")
        .with_mandate_sign_date(SepaDate::parse_flexible("15.01.2026")?)
        .with_amendment(
            MandateAmendment::default()
                .with_original_mandate_id("MNDT-2025-999")
                .with_amended_debtor_account(true),
        )
        .with_postal_address(
            PostalAddress::default()
                .with_street_name("Placeholder Lane")
                .with_building_number("0")
                .with_floor_number("0")
                .with_post_code("1000")
                .with_town_name("Exampletown")
                .with_country("BE"),
        )
        .with_remittance(Remittance::default().with_unstructured("Monthly plan 2026-06")),
    )?;

    let xml = builder.as_xml()?.to_owned();
    let report = validate_xml(&xml, ValidationMode::StrictEpc)?;
    assert!(report.valid);
    Ok(xml)
}
```

**How it works and pitfalls:** `DirectDebitPaymentInfo` requires both `with_sequence_type(...)` and `with_creditor_id(...)`, and every `DirectDebitTransaction` requires both `with_mandate_id(...)` and `with_mandate_sign_date(...)`. Omitting any of them returns `SepaError::MissingRequiredField` before XML is emitted.

## German DK bank profile (no group control sum, IBAN-only)

**Goal:** Emit a `pain.001.001.03` file for a bank portal following the German DK profile that rejects `<GrpHdr><CtrlSum>` and omits `<DbtrAgt>`/`<CdtrAgt>` when BICs are absent.

```rust
use laravel_rust_sepa_xml::{
    Amount, BankProfileOptions, CreditTransferFile, CreditTransferPaymentInfo,
    CreditTransferTransaction, GroupHeader, MessageFormat, SepaDate,
};

fn build_dk_profile() -> Result<String, laravel_rust_sepa_xml::SepaError> {
    let profile = BankProfileOptions::default()
        .with_omit_group_header_control_sum(true)
        .with_omit_agent_if_bic_missing(true);

    let mut payment =
        CreditTransferPaymentInfo::new("PMT-DK-001", "Example Corp", "DE00000000000000000000")
            .with_due_date(SepaDate::from_ymd(2026, 6, 20)?);
    payment.add_transfer(CreditTransferTransaction::new(
        Amount::from_cents(7500)?,
        "Placeholder Holdings",
        "DE00000000000000000001",
    ));

    let mut file = CreditTransferFile::new(GroupHeader::new("MSG-DK-001", "Example Corp"))
        .with_format(MessageFormat::parse("pain.001.001.03")?)
        .with_schema_location(false)
        .with_bank_profile(profile);
    file.add_payment_info(payment)?;
    file.as_xml()
}
```

**How it works and pitfalls:** Because base ISO 20022 XSDs require `<DbtrAgt>`, `validate_xml` reports missing `<DbtrAgt>` when `omit_agent_if_bic_missing` is enabled—enable this flag only when targeting a bank profile that expects omitted agents.

## Laravel controller returning a non-cacheable SEPA XML download

**Goal:** Inject `SepaXmlManager` in a Laravel for Rust handler, generate a credit transfer, and return an attachment download with safe headers (`Cache-Control: no-store`, `X-Content-Type-Options: nosniff`, and RFC 5987 filename encoding).

```rust
use laravel::http::{IntoResponse, Response};
use laravel_rust_sepa_xml::{
    Amount, CreditTransferPaymentInfo, CreditTransferTransaction, SepaXmlManager,
    SepaXmlResponse, SepaXmlResponseError,
};

fn download_batch(manager: &SepaXmlManager) -> Result<Response, SepaXmlResponseError> {
    let mut builder = manager.credit_transfer("MSG-HTTP-001", "Example Corp");
    builder.add_payment_info(
        "batch",
        CreditTransferPaymentInfo::new("PMT-HTTP-001", "Example Corp", "BE00000000000000")
            .with_bic("TESTBEB0XXX"),
    )?;
    builder.add_transfer(
        "batch",
        CreditTransferTransaction::new(
            Amount::from_cents(5000)?,
            "Jane Van Placeholder",
            "BE00000000000001",
        )
        .with_bic("TESTBEB0"),
    )?;

    let response = SepaXmlResponse::download(builder.as_xml()?, "sepa-2026-06.xml")?;
    Ok(response.into_response())
}
```

**How it works and pitfalls:** `SepaXmlResponse::download` rejects empty filenames, control characters (including `\r` and `\n`), path separators (`/` and `\`), quotes, and semicolons with `SepaXmlResponseError::InvalidFilename`.

## Atomic failed-render recovery with custom sanitisation

**Goal:** Recover cleanly if a builder render fails validation (for example, an empty payment block) and apply a per-document custom sanitiser without touching global state.

```rust
use laravel_rust_sepa_xml::{
    Amount, CreditTransferBuilder, CreditTransferPaymentInfo, CreditTransferTransaction,
    Sanitizer, SepaError,
};

fn build_with_retry_and_custom_sanitizer() -> Result<String, SepaError> {
    let mut builder = CreditTransferBuilder::new("MSG-RETRY-001", "Example Corp");
    builder.set_sanitizer(Sanitizer::custom(|input| input.to_ascii_uppercase()))?;
    builder.add_payment_info(
        "batch",
        CreditTransferPaymentInfo::new("PMT-RETRY-001", "Example Corp", "BE00000000000000")
            .with_bic("TESTBEB0XXX"),
    )?;

    // First attempt fails because the payment block has no transactions yet.
    assert_eq!(
        builder.as_xml(),
        Err(SepaError::EmptyPaymentBlock { payment_index: 0 })
    );

    // Add the missing transaction and retry cleanly with no duplicate <PmtInf>.
    builder.add_transfer(
        "batch",
        CreditTransferTransaction::new(
            Amount::from_cents(1500)?,
            "Jane Van Placeholder",
            "BE00000000000001",
        )
        .with_bic("TESTBEB0"),
    )?;

    let xml = builder.as_xml()?.to_owned();
    assert_eq!(xml.matches("<PmtInf>").count(), 1);
    Ok(xml)
}
```

**How it works and pitfalls:** Custom sanitiser callbacks are still bounded by `Limits::max_string_bytes()` before and after the callback returns, checked for XML 1.0 forbidden characters, and XML-escaped on output.
