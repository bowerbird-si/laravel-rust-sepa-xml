//! Compiles and verifies the documentation examples and cookbook recipes.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "Test assertions should report failing documentation checks directly."
)]

use laravel::Application;
use laravel::http::{IntoResponse, Response};
use laravel_rust_sepa_xml::{
    Amount, BankProfileOptions, CreditTransferBuilder, CreditTransferFile, CreditTransferPaymentInfo,
    CreditTransferTransaction, DirectDebitBuilder, DirectDebitPaymentInfo, DirectDebitTransaction,
    GroupHeader, InstructionPriority, Limits, MandateAmendment, MessageFormat, PostalAddress, Remittance,
    Sanitizer, SepaDate, SepaError, SepaXmlConfig, SepaXmlManager, SepaXmlResponse, SepaXmlResponseError,
    SepaXmlServiceProvider, SequenceType, ValidationMode, validate_xml,
};

#[test]
fn cookbook_multi_batch_payroll() {
    let mut builder = CreditTransferBuilder::new("MSG-PAYROLL-2026-06", "Example Corp");

    builder
        .add_payment_info(
            "vendors",
            CreditTransferPaymentInfo::new("PMT-VENDORS", "Example Corp", "BE00000000000000")
                .with_bic("TESTBEB0XXX")
                .with_batch_booking(true)
                .with_due_date(SepaDate::from_ymd(2026, 6, 20).expect("date")),
        )
        .expect("vendors block");
    builder
        .add_transfer(
            "vendors",
            CreditTransferTransaction::new(
                Amount::from_cents(19995).expect("amount"),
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
        )
        .expect("vendor transfer");

    builder
        .add_payment_info(
            "payroll-ch",
            CreditTransferPaymentInfo::new("PMT-SALA-CH", "Example Corp", "CH0000000000000000000")
                .with_bic("TESTCHB0XXX")
                .with_origin_currency("CHF")
                .with_instruction_priority(InstructionPriority::High)
                .with_category_purpose("SALA")
                .with_due_date(SepaDate::from_ymd(2026, 6, 25).expect("date")),
        )
        .expect("payroll block");
    builder
        .add_transfer(
            "payroll-ch",
            CreditTransferTransaction::new(
                Amount::from_cents(250000).expect("amount"),
                "Jane Van Placeholder",
                "CH0000000000000000001",
            )
            .with_bic("TESTCHB0")
            .with_currency("CHF")
            .with_purpose("SALA")
            .with_remittance(Remittance::default().with_unstructured("Salary 2026-06")),
        )
        .expect("payroll transfer");

    let xml = builder.as_xml().expect("xml").to_owned();
    let report = validate_xml(&xml, ValidationMode::Iso20022).expect("validate");
    assert!(report.valid, "{:?}", report.errors);
    assert!(!validate_xml(&xml, ValidationMode::StrictEpc).expect("epc").valid);
}

#[test]
fn cookbook_recurring_direct_debit_with_amendment() {
    let mut builder = DirectDebitBuilder::new("MSG-SDD-2026-06", "Example Corp");

    builder
        .add_payment_info(
            "subscriptions",
            DirectDebitPaymentInfo::new("PMT-SUBS-06", "Example Corp", "BE00000000000000")
                .with_bic("TESTBEB0XXX")
                .with_sequence_type(SequenceType::Rcur)
                .with_creditor_id("BE00ZZZ0000000001")
                .with_due_date(SepaDate::from_ymd(2026, 6, 25).expect("date")),
        )
        .expect("subscriptions block");

    builder
        .add_transfer(
            "subscriptions",
            DirectDebitTransaction::new(
                Amount::from_cents(4999).expect("amount"),
                "Jane Van Placeholder",
                "BE00000000000001",
            )
            .with_bic("TESTBEB0")
            .with_mandate_id("MNDT-2026-001")
            .with_mandate_sign_date(SepaDate::parse_flexible("15.01.2026").expect("date"))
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
        )
        .expect("subscription transfer");

    let xml = builder.as_xml().expect("xml").to_owned();
    let report = validate_xml(&xml, ValidationMode::StrictEpc).expect("validate");
    assert!(report.valid, "{:?}", report.errors);
    assert!(xml.contains("<BldgNb>0</BldgNb>"));
    assert!(xml.contains("<Flr>0</Flr>"));
}

#[test]
fn cookbook_dk_profile() {
    let profile = BankProfileOptions::default()
        .with_omit_group_header_control_sum(true)
        .with_omit_agent_if_bic_missing(true);

    let mut payment = CreditTransferPaymentInfo::new("PMT-DK-001", "Example Corp", "DE00000000000000000000")
        .with_due_date(SepaDate::from_ymd(2026, 6, 20).expect("date"));
    payment.add_transfer(CreditTransferTransaction::new(
        Amount::from_cents(7500).expect("amount"),
        "Placeholder Holdings",
        "DE00000000000000000001",
    ));

    let mut file = CreditTransferFile::new(GroupHeader::new("MSG-DK-001", "Example Corp"))
        .with_format(MessageFormat::parse("pain.001.001.03").expect("format"))
        .with_schema_location(false)
        .with_bank_profile(profile);
    file.add_payment_info(payment).expect("payment");
    let xml = file.as_xml().expect("xml");
    assert!(!xml.contains("xsi:schemaLocation"));
    assert!(!xml.contains("<DbtrAgt>"));
}

#[test]
fn cookbook_laravel_provider_and_download() {
    let app = Application::configure()
        .replace_env(laravel::config::Env::default())
        .with_providers(|providers| {
            providers.add(SepaXmlServiceProvider);
        })
        .with_config(|config, _| {
            config.set(
                SepaXmlConfig::default()
                    .with_initiating_party_name("Example Corp")
                    .with_bank_profile(BankProfileOptions::default())
                    .with_limits(Limits::default().with_max_transactions(5_000)),
            );
        })
        .create();

    laravel::testing::__run(async {
        let manager = app.resolve::<SepaXmlManager>().await;
        let mut builder = manager
            .credit_transfer_with_default_party("MSG-HTTP-001")
            .expect("builder");
        builder
            .add_payment_info(
                "batch",
                CreditTransferPaymentInfo::new("PMT-HTTP-001", "Example Corp", "BE00000000000000")
                    .with_bic("TESTBEB0XXX"),
            )
            .expect("batch");
        builder
            .add_transfer(
                "batch",
                CreditTransferTransaction::new(
                    Amount::from_cents(5000).expect("amount"),
                    "Jane Van Placeholder",
                    "BE00000000000001",
                )
                .with_bic("TESTBEB0"),
            )
            .expect("transfer");

        let response: Result<Response, SepaXmlResponseError> =
            SepaXmlResponse::download(builder.as_xml().expect("xml"), "sepa-2026-06.xml")
                .map(IntoResponse::into_response);
        let response = response.expect("response");
        assert_eq!(response.headers()["cache-control"], "no-store");
        assert_eq!(response.headers()["x-content-type-options"], "nosniff");
    });
}

#[test]
fn cookbook_retry_and_custom_sanitizer() {
    let mut builder = CreditTransferBuilder::new("MSG-RETRY-001", "Example Corp");
    builder
        .set_sanitizer(Sanitizer::custom(|input| input.to_ascii_uppercase()))
        .expect("sanitizer");
    builder
        .add_payment_info(
            "batch",
            CreditTransferPaymentInfo::new("PMT-RETRY-001", "Example Corp", "BE00000000000000")
                .with_bic("TESTBEB0XXX"),
        )
        .expect("batch");

    assert_eq!(
        builder.as_xml(),
        Err(SepaError::EmptyPaymentBlock { payment_index: 0 })
    );

    builder
        .add_transfer(
            "batch",
            CreditTransferTransaction::new(
                Amount::from_cents(1500).expect("amount"),
                "Jane Van Placeholder",
                "BE00000000000001",
            )
            .with_bic("TESTBEB0"),
        )
        .expect("transfer");

    let xml = builder.as_xml().expect("xml").to_owned();
    assert_eq!(xml.matches("<PmtInf>").count(), 1);
    assert!(xml.contains("<Nm>JANE VAN PLACEHOLDER</Nm>"));
}

#[test]
fn strict_epc_caps_address_lines_and_writer_bounds_slice() {
    let mut builder = CreditTransferBuilder::new("MSG-ADRLINE-1", "Example Corp");
    builder
        .add_payment_info(
            "batch",
            CreditTransferPaymentInfo::new("PMT-ADRLINE-1", "Example Corp", "BE00000000000000")
                .with_bic("TESTBEB0XXX"),
        )
        .expect("batch");
    builder
        .add_transfer(
            "batch",
            CreditTransferTransaction::new(
                Amount::from_cents(1000).expect("amount"),
                "Jane Van Placeholder",
                "BE00000000000001",
            )
            .with_bic("TESTBEB0")
            .with_postal_address(
                PostalAddress::default()
                    .with_country("BE")
                    .with_address_line("Line 1")
                    .with_address_line("Line 2")
                    .with_address_line("Line 3"),
            ),
        )
        .expect("transfer");

    let xml = builder.as_xml().expect("xml");
    assert!(validate_xml(xml, ValidationMode::Iso20022).expect("iso").valid);
    assert!(!validate_xml(xml, ValidationMode::StrictEpc).expect("epc").valid);

    let mut huge_address = PostalAddress::default().with_country("BE");
    for _ in 0..65 {
        huge_address = huge_address.with_address_line("");
    }
    let mut payment = CreditTransferPaymentInfo::new("PMT-ADRLINE-2", "Example Corp", "BE00000000000000")
        .with_bic("TESTBEB0XXX");
    payment.add_transfer(
        CreditTransferTransaction::new(
            Amount::from_cents(1000).expect("amount"),
            "Jane Van Placeholder",
            "BE00000000000001",
        )
        .with_bic("TESTBEB0")
        .with_postal_address(huge_address),
    );
    let mut file = CreditTransferFile::new(GroupHeader::new("MSG-ADRLINE-2", "Example Corp"));
    file.add_payment_info(payment).expect("payment");
    assert_eq!(
        file.as_xml(),
        Err(SepaError::LimitExceeded {
            limit: "max_address_lines",
            max: 64
        })
    );
}
