//! Exercises the Laravel provider, manager defaults and protected XML responses.
#![allow(
    clippy::expect_used,
    reason = "Fixture setup failures should identify the failing test operation."
)]

use laravel::{
    Application,
    http::{IntoResponse, Response},
};
use laravel_rust_sepa_xml::*;

const IBAN: &str = "BE00000000000000";
const BIC: &str = "TESTBEB0XXX";
const CREDITOR_ID: &str = "BE00ZZZ0000000001";

#[test]
fn service_provider_resolves_manager_with_application_config() {
    let app = Application::configure()
        .replace_env(laravel::config::Env::default())
        .with_providers(|providers| {
            providers.add(SepaXmlServiceProvider);
        })
        .with_config(|config, _| {
            config.set(
                SepaXmlConfig::default()
                    .with_limits(Limits::default().with_max_transactions(250))
                    .with_credit_transfer_format(MessageFormat::parse("pain.001.001.04").expect("format"))
                    .with_initiating_party_name("Example Corp")
                    .with_initiating_party_id("ORG-001")
                    .with_initiating_party_scheme("BANK")
                    .with_initiating_party_issuer("Example Corp"),
            );
        })
        .create();
    laravel::testing::__run(async {
        let manager = app.resolve::<SepaXmlManager>().await;
        assert_eq!(manager.config().limits.max_transactions(), 250);
        let credit = manager
            .credit_transfer_with_default_party("MSG-001")
            .expect("default party");
        assert_eq!(credit.file().format().message_name(), "pain.001.001.04");
        let header = credit.file().group_header();
        assert_eq!(header.initiating_party_name, "Example Corp");
        assert_eq!(header.initiating_party_id.as_deref(), Some("ORG-001"));
        assert_eq!(header.initiating_party_scheme.as_deref(), Some("BANK"));
        assert_eq!(header.issuer.as_deref(), Some("Example Corp"));
        let debit = manager.direct_debit("MSG-002", "Placeholder Holdings");
        assert_eq!(
            debit.file().group_header().initiating_party_name,
            "Placeholder Holdings"
        );
        assert_eq!(debit.file().format().message_name(), "pain.008.001.09");
    });
}

#[test]
fn missing_default_party_is_a_typed_error() {
    let manager = SepaXmlManager::default();
    assert!(matches!(
        manager.direct_debit_with_default_party("MSG-001"),
        Err(SepaError::MissingRequiredField { field: "Nm", .. })
    ));
}

fn assert_headers(response: &Response, disposition: &str) {
    assert_eq!(response.status().as_u16(), 200);
    let headers = response.headers();
    assert_eq!(headers["content-type"], "application/xml; charset=utf-8");
    assert_eq!(headers["cache-control"], "no-store");
    assert_eq!(headers["x-content-type-options"], "nosniff");
    assert_eq!(headers["content-disposition"], disposition);
}

#[test]
fn inline_and_unicode_download_headers() {
    assert_headers(&sepa_xml_response("<Document/>"), "inline");
    let response = sepa_xml_download("<Document/>", "Prélèvements.xml").expect("valid attachment");
    assert_headers(
        &response,
        "attachment; filename=\"Pr_l_vements.xml\"; filename*=UTF-8''Pr%C3%A9l%C3%A8vements.xml",
    );
}

#[test]
fn download_rejects_header_injection_and_path_separators() {
    for filename in [
        "",
        "  ",
        "x\r\nX-Test: injected",
        "x\0",
        "x/../y",
        "x\\y",
        "x\"y",
        "x;y",
    ] {
        assert!(matches!(
            SepaXmlResponse::download("<Document/>", filename),
            Err(SepaXmlResponseError::InvalidFilename)
        ));
    }
}

#[test]
fn download_enforces_filename_byte_ceiling() {
    let exact_ascii = format!("{}.xml", "a".repeat(251));
    assert_eq!(exact_ascii.len(), 255);
    assert!(SepaXmlResponse::download("<Document/>", &exact_ascii).is_ok());

    let over_ascii = format!("{}.xml", "a".repeat(252));
    assert_eq!(over_ascii.len(), 256);
    assert_eq!(
        SepaXmlResponse::download("<Document/>", &over_ascii).unwrap_err(),
        SepaXmlResponseError::InvalidFilename
    );

    // "é" is 2 UTF-8 bytes: 125 * 2 + 5 ("a.xml") = 255 bytes exact.
    let exact_utf8 = format!("{}a.xml", "é".repeat(125));
    assert_eq!(exact_utf8.len(), 255);
    assert!(SepaXmlResponse::download("<Document/>", &exact_utf8).is_ok());

    let over_utf8 = format!("{}aa.xml", "é".repeat(125));
    assert_eq!(over_utf8.len(), 256);
    assert_eq!(
        SepaXmlResponse::download("<Document/>", &over_utf8).unwrap_err(),
        SepaXmlResponseError::InvalidFilename
    );
}

#[test]
fn downloads_credit_transfer_xml() {
    let manager = SepaXmlManager::new(
        SepaXmlConfig::default()
            .with_bank_profile(BankProfileOptions::default().with_omit_group_header_control_sum(true))
            .with_sanitizer(Sanitizer::custom(str::to_ascii_uppercase)),
    );
    let mut builder = manager.credit_transfer("MSG-001", "Example Corp");
    builder
        .add_payment_info(
            "batch",
            CreditTransferPaymentInfo::new("PMT-001", "Example Corp", IBAN).with_bic(BIC),
        )
        .expect("payment");
    builder
        .add_transfer(
            "batch",
            CreditTransferTransaction::new(
                Amount::from_cents(1250).expect("amount"),
                "Jane Van Placeholder",
                IBAN,
            )
            .with_bic(BIC),
        )
        .expect("transfer");
    let response =
        SepaXmlResponse::credit_transfer(builder.file(), "payments.xml").expect("rendered response");
    assert!(response.body().contains("<CstmrCdtTrfInitn>"));
    assert!(response.body().contains("<Nm>JANE VAN PLACEHOLDER</Nm>"));
    assert_eq!(response.body().matches("<CtrlSum>").count(), 1);
    assert!(
        validate_xml(response.body(), ValidationMode::StrictEpc)
            .expect("validate XML")
            .valid
    );
    assert_headers(&response.into_response(), "attachment; filename=\"payments.xml\"");
}

#[test]
fn downloads_direct_debit_xml() {
    let manager = SepaXmlManager::new(SepaXmlConfig::default().with_initiating_party_name("Example Corp"));
    let mut builder = manager
        .direct_debit_with_default_party("MSG-001")
        .expect("configured party");
    builder
        .add_payment_info(
            "batch",
            DirectDebitPaymentInfo::new("PMT-001", "Example Corp", IBAN)
                .with_bic(BIC)
                .with_sequence_type(SequenceType::Ooff)
                .with_creditor_id(CREDITOR_ID),
        )
        .expect("payment");
    builder
        .add_transfer(
            "batch",
            DirectDebitTransaction::new(
                Amount::from_cents(1250).expect("amount"),
                "Jane Van Placeholder",
                IBAN,
            )
            .with_bic(BIC)
            .with_mandate_id("MDT-001")
            .with_mandate_sign_date(SepaDate::parse_iso("2026-01-15").expect("date")),
        )
        .expect("collection");
    let response =
        SepaXmlResponse::direct_debit(builder.file(), "collections.xml").expect("rendered response");
    assert!(response.body().contains("<CstmrDrctDbtInitn>"));
    assert!(
        validate_xml(response.body(), ValidationMode::StrictEpc)
            .expect("validate XML")
            .valid
    );
    assert_headers(
        &response.into_response(),
        "attachment; filename=\"collections.xml\"",
    );
}
