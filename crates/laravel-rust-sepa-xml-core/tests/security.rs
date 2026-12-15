//! Regression tests for the payment file trust boundaries.
#![allow(
    clippy::expect_used,
    reason = "Fixture setup failures should identify the failing test operation."
)]

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use laravel_rust_sepa_xml_core::*;

const IBAN: &str = "BE00000000000000";
const BIC: &str = "TESTBEB0XXX";
const CREDITOR_ID: &str = "BE00ZZZ0000000001";
const UETR: &str = "00000000-0000-4000-8000-000000000001";

fn date(value: &str) -> SepaDate {
    SepaDate::parse_iso(value).expect("test date")
}
fn amount() -> Amount {
    Amount::from_cents(12_550).expect("test amount")
}
fn payment(id: &str) -> CreditTransferPaymentInfo {
    CreditTransferPaymentInfo::new(id, "Example Corp", IBAN)
        .with_bic(BIC)
        .with_due_date(date("2026-06-20"))
}
fn transfer() -> CreditTransferTransaction {
    CreditTransferTransaction::new(amount(), "Jane Van Placeholder", IBAN)
        .with_bic(BIC)
        .with_uetr(UETR)
}
fn builder() -> CreditTransferBuilder {
    let mut builder = CreditTransferBuilder::new("MSG-001", "Example Corp");
    builder
        .add_payment_info("batch", payment("PMT-001"))
        .expect("add payment");
    builder.add_transfer("batch", transfer()).expect("add transfer");
    builder
}

fn valid(xml: &str, mode: ValidationMode) -> bool {
    validate_xml(xml, mode).expect("XML can be parsed").valid
}

#[test]
fn payment_and_transaction_limits_are_atomic() {
    let mut builder = builder();
    builder
        .set_limits(
            Limits::default()
                .with_max_payment_blocks(1)
                .with_max_transactions(1),
        )
        .expect("set limits");
    assert_eq!(
        builder.add_payment_info("second", payment("PMT-002")),
        Err(SepaError::LimitExceeded {
            limit: "max_payment_blocks",
            max: 1
        })
    );
    assert_eq!(
        builder.add_transfer("batch", transfer()),
        Err(SepaError::LimitExceeded {
            limit: "max_transactions",
            max: 1
        })
    );
    assert!(builder.payment_info("second").is_none());
    assert_eq!(
        builder.payment_info("batch").expect("present").transfers().len(),
        1
    );
    assert!(builder.as_xml().is_ok());
}

#[test]
fn xml_output_limit_counts_escaped_bytes_and_allows_exact_boundary() {
    let mut builder = builder();
    let len = builder.file().as_xml().expect("unlimited render").len();
    builder
        .set_limits(Limits::default().with_max_xml_bytes(len - 1))
        .expect("configuration");
    assert_eq!(
        builder.as_xml(),
        Err(SepaError::LimitExceeded {
            limit: "max_xml_bytes",
            max: len - 1
        })
    );
    builder
        .set_limits(Limits::default().with_max_xml_bytes(len))
        .expect("reset limit");
    assert_eq!(builder.as_xml().expect("exact boundary").len(), len);
}

#[test]
fn oversized_input_is_rejected_before_callback() {
    let called = Arc::new(AtomicBool::new(false));
    let observed = Arc::clone(&called);
    let sanitizer = Sanitizer::custom(move |_| {
        observed.store(true, Ordering::SeqCst);
        String::from("Example Corp")
    });
    let text = "é".repeat(2049);
    assert_eq!(
        sanitizer.apply_checked(&text, "Nm", 4096),
        Err(SepaError::LimitExceeded {
            limit: "max_string_bytes",
            max: 4096
        })
    );
    assert!(!called.load(Ordering::SeqCst));
}

#[test]
fn callback_expansion_bomb_is_rejected() {
    let mut builder = builder();
    builder
        .set_sanitizer(Sanitizer::custom(|_| "A".repeat(4097)))
        .expect("set callback");
    assert_eq!(
        builder.as_xml(),
        Err(SepaError::LimitExceeded {
            limit: "max_string_bytes",
            max: 4096
        })
    );
    builder
        .set_sanitizer(Sanitizer::default_sepa())
        .expect("retry allowed");
    assert!(builder.as_xml().is_ok());
}

#[test]
fn custom_and_disabled_sanitizers_reject_xml_forbidden_characters() {
    for illegal in ['\0', '\u{8}', '\u{b}', '\u{c}', '\u{1f}', '\u{fffe}', '\u{ffff}'] {
        let mut builder = builder();
        builder
            .set_sanitizer(Sanitizer::custom(move |_| illegal.to_string()))
            .expect("set callback");
        assert_eq!(
            builder.as_xml(),
            Err(SepaError::InvalidXmlCharacter { field: "Nm" })
        );
        assert_eq!(
            Sanitizer::disabled().apply_checked(&illegal.to_string(), "Nm", 4096),
            Err(SepaError::InvalidXmlCharacter { field: "Nm" })
        );
        assert_eq!(default_sanitize(&illegal.to_string()), " ");
    }
}

#[test]
fn default_sanitizer_removes_bidi_controls_emoji_and_non_latin() {
    assert_eq!(default_sanitize("Example\u{202e}\t\n😺Δ"), "Example     ");
}

#[test]
fn raw_xml_fields_are_checked_for_size_and_characters() {
    let mut builder = builder();
    builder
        .set_group_header(GroupHeader::new("MSG\0", "Example Corp"))
        .expect("replace header");
    assert_eq!(
        builder.as_xml(),
        Err(SepaError::InvalidXmlCharacter { field: "MsgId" })
    );
    builder
        .set_group_header(GroupHeader::new("A".repeat(4097), "Example Corp"))
        .expect("replace header");
    assert_eq!(
        builder.as_xml(),
        Err(SepaError::LimitExceeded {
            limit: "max_string_bytes",
            max: 4096
        })
    );
}

#[test]
fn escapes_text_and_attributes_without_injecting_xml() {
    let mut file = CreditTransferFile::new(GroupHeader::new("MSG-&<[]>", "Example Corp")).with_sanitizer(
        Sanitizer::custom(|input| {
            if input == "Example Corp" {
                "</Nm>&]]>\r".into()
            } else {
                input.to_owned()
            }
        }),
    );
    let mut payment = payment("PMT-001");
    payment.add_transfer(
        transfer()
            .with_currency("EUR\"'&<>")
            .with_remittance(Remittance::default().with_unstructured("Ref </InstdAmt>&")),
    );
    file.add_payment_info(payment).expect("add payment");
    let xml = file.as_xml().expect("escape all fields");
    assert!(xml.contains("<MsgId>MSG-&amp;&lt;[]&gt;</MsgId>"));
    assert!(xml.contains("<Nm>&lt;/Nm&gt;&amp;]]&gt;&#13;</Nm>"));
    assert!(xml.contains("Ccy=\"EUR&quot;&apos;&amp;&lt;&gt;\""));
    assert!(xml.contains("<Ustrd>Ref &lt;/InstdAmt&gt;&amp;</Ustrd>"));
    assert!(!xml.contains("<!DOCTYPE"));
    assert!(!valid(&xml, ValidationMode::Iso20022));
}

#[test]
fn rejects_malformed_xml_dtd_and_nonpredefined_entities() {
    let mut builder = builder();
    let xml = builder.as_xml().expect("valid XML");
    let samples = [
        xml.replace(
            "<Document ",
            "<!DOCTYPE Document [<!ENTITY x SYSTEM 'urn:example'>]><Document ",
        ),
        xml.replace("Example Corp", "&unknown;"),
        xml.replace("Example Corp", "&#x0;"),
        xml.replace("Example Corp", "&#xD800;"),
        xml.replace("Example Corp", "]]>"),
        xml.replace("</GrpHdr>", "</PmtInf>"),
        xml.replace("<InitgPty>", "<InitgPty malformed=bare>"),
        xml.replace(" Ccy=\"EUR\"", " Ccy=\"EUR\" Ccy=\"EUR\""),
        xml.replace("</Document>", ""),
        format!("{xml}<Document/>"),
    ];
    for sample in samples {
        assert!(matches!(
            validate_xml(&sample, ValidationMode::Iso20022),
            Err(SepaError::InvalidSchema { .. })
        ));
    }
    let numeric = xml.replace("Example Corp", "&#69;xample&#x20;Corp");
    assert!(valid(&numeric, ValidationMode::Iso20022));
}

#[test]
fn parser_enforces_depth_bound() {
    let xml = format!("{}{}", "<Node>".repeat(33), "</Node>".repeat(33));
    assert_eq!(
        validate_xml(&xml, ValidationMode::Iso20022),
        Err(SepaError::LimitExceeded {
            limit: "max_xml_depth",
            max: 32
        })
    );
}

#[test]
fn exact_amounts_enforce_transaction_and_control_sum_bounds() {
    assert_eq!(Amount::from_cents(0), Err(SepaError::InvalidAmount));
    assert_eq!(Amount::from_cents(MAX_CENTS + 1), Err(SepaError::InvalidAmount));
    assert_eq!(
        Amount::from_cents(MAX_CENTS).expect("valid max").format(),
        "999999999.99"
    );
    assert_eq!(Amount::from_cents(1999).expect("valid amount").format(), "19.99");
    assert_eq!(
        checked_control_sum(MAX_CTRL_SUM_CENTS - 1, 1),
        Ok(MAX_CTRL_SUM_CENTS)
    );
    assert_eq!(
        checked_control_sum(MAX_CTRL_SUM_CENTS, 1),
        Err(SepaError::AmountOverflow)
    );
    assert_eq!(checked_control_sum(u64::MAX, 1), Err(SepaError::AmountOverflow));
}

#[test]
fn failed_render_can_retry_without_duplicate_payments_or_totals() {
    let mut builder = builder();
    builder
        .add_payment_info("second", payment("PMT-002"))
        .expect("add second payment");
    assert_eq!(
        builder.as_xml(),
        Err(SepaError::EmptyPaymentBlock { payment_index: 1 })
    );
    builder
        .add_transfer("second", transfer())
        .expect("complete second payment");
    let xml = builder.as_xml().expect("render after repair").to_owned();
    assert_eq!(xml.matches("<PmtInf>").count(), 2);
    assert_eq!(xml.matches("<NbOfTxs>2</NbOfTxs>").count(), 1);
    assert_eq!(xml.matches("<CtrlSum>251.00</CtrlSum>").count(), 1);
    assert_eq!(builder.as_xml(), Ok(xml.as_str()));
    assert_eq!(
        builder.set_sanitizer(Sanitizer::disabled()),
        Err(SepaError::AlreadyFinalized)
    );
    assert_eq!(
        builder.add_transfer("second", transfer()),
        Err(SepaError::AlreadyFinalized)
    );
    assert!(
        builder
            .validate_schema(ValidationMode::StrictEpc)
            .expect("validate cached XML")
            .valid
    );
}

#[test]
fn schema_rejects_bad_identifiers_and_mismatched_totals() {
    let mut builder = builder();
    let xml = builder.as_xml().expect("valid XML");
    for invalid in [
        xml.replace(IBAN, "BE0000!"),
        xml.replace(BIC, "TESTBEB_XXX"),
        xml.replace(UETR, "00000000-0000-1000-8000-000000000001"),
        xml.replace(
            "<MsgId>MSG-001</MsgId>",
            &format!("<MsgId>{}</MsgId>", "M".repeat(36)),
        ),
        xml.replace("<NbOfTxs>1</NbOfTxs>", "<NbOfTxs>2</NbOfTxs>"),
        xml.replace("<CtrlSum>125.50</CtrlSum>", "<CtrlSum>124.50</CtrlSum>"),
        xml.replace("2026-06-20", "2026-02-31"),
    ] {
        assert!(!valid(&invalid, ValidationMode::Iso20022));
    }
}

#[test]
fn baseline_and_epc_currency_name_and_identifier_rules_are_distinct() {
    let mut builder = builder();
    let xml = builder.as_xml().expect("valid XML");
    for base_only in [
        xml.replace("EUR", "CHF"),
        xml.replace("<Nm>Example Corp</Nm>", &format!("<Nm>{}</Nm>", "A".repeat(71))),
        xml.replace("MSG-001", "MSG&amp;001"),
        xml.replace("125.50", "125.50111"),
    ] {
        assert!(valid(&base_only, ValidationMode::Iso20022));
        assert!(!valid(&base_only, ValidationMode::StrictEpc));
    }
    let mut debit = DirectDebitBuilder::new("MSG-001", "Example Corp");
    debit
        .add_payment_info(
            "batch",
            DirectDebitPaymentInfo::new("PMT-001", "Example Corp", IBAN)
                .with_creditor_id("EXAMPLE-ID")
                .with_sequence_type(SequenceType::Ooff),
        )
        .expect("add payment");
    let tx = DirectDebitTransaction::new(amount(), "Jane Van Placeholder", IBAN)
        .with_mandate_id("MDT-001")
        .with_mandate_sign_date(date("2026-01-15"));
    debit.add_transfer("batch", tx).expect("add transfer");
    let xml = debit.as_xml().expect("debit XML");
    assert!(valid(xml, ValidationMode::Iso20022));
    assert!(!valid(xml, ValidationMode::StrictEpc));
}

#[test]
fn diagnostics_never_echo_banking_data() {
    let mut builder = builder();
    let xml = builder.as_xml().expect("valid XML");
    let marker = format!("{IBAN}-{BIC}-{CREDITOR_ID}-Example Corp-125.50");
    let wrong = xml
        .replace("MSG-001", &marker)
        .replace("<ChrgBr>SLEV</ChrgBr>", &format!("<{IBAN}>{marker}</{IBAN}>"));
    let result = validate_xml(&wrong, ValidationMode::Iso20022).expect("input XML");
    assert!(!result.valid);
    let diagnostics = format!(
        "{:?} {}",
        result,
        result
            .errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    );
    for secret in [IBAN, BIC, CREDITOR_ID, "Example Corp", "125.50"] {
        assert!(!diagnostics.contains(secret));
    }
    let model_diagnostics = format!(
        "{builder:?} {:?} {:?} {:?}",
        builder.file().group_header(),
        transfer(),
        amount()
    );
    for secret in [IBAN, BIC, "Example Corp", "Jane Van Placeholder", "12550"] {
        assert!(!model_diagnostics.contains(secret));
    }
    let invalid = MessageFormat::parse(&marker).expect_err("invalid message format");
    let diagnostics = format!("{invalid:?} {invalid}");
    for secret in [IBAN, BIC, CREDITOR_ID, "Example Corp", "125.50"] {
        assert!(!diagnostics.contains(secret));
    }
}

#[test]
fn calendar_arithmetic_rejects_impossible_dates() {
    for invalid in [
        "2026-02-31",
        "2025-02-29",
        "1900-02-29",
        "0000-01-01",
        "2026-13-01",
        "2026-04-00",
    ] {
        assert_eq!(SepaDate::parse_iso(invalid), Err(SepaError::InvalidDate));
    }
    assert_eq!(
        date("2000-02-28").add_days(1).expect("leap day"),
        date("2000-02-29")
    );
    assert_eq!(
        date("2026-01-01").add_days(-1).expect("prior year"),
        date("2025-12-31")
    );
    assert!(date("9999-12-31").add_days(1).is_err());
    assert!(date("0001-01-01").add_days(-1).is_err());
    assert!(SepaDateTime::parse_rfc3339("2026-06-15T10:30:00+12:99").is_err());
}

#[test]
fn fixture_banking_identifiers_are_synthetic() {
    for fixtures in [
        include_str!("../../../conformance/fixtures/credit_transfer.json"),
        include_str!("../../../conformance/fixtures/direct_debit.json"),
    ] {
        let fixtures: serde_json::Value = serde_json::from_str(fixtures).expect("fixture JSON");
        for case in fixtures["cases"].as_array().expect("fixture list") {
            let xml = case["out"]["xml"].as_str().expect("fixture XML");
            for (tag, index, marker) in [
                ("IBAN", 2, "00"),
                ("BIC", 7, "0"),
                ("BICFI", 7, "0"),
                ("UETR", 0, "00000000-0000-4000-8000-"),
            ] {
                let open = format!("<{tag}>");
                for part in xml.split(&open).skip(1) {
                    assert_eq!(part.get(index..index + marker.len()), Some(marker), "{tag}");
                }
            }
            for scheme in xml.split("<CdtrSchmeId>").skip(1) {
                let id = scheme
                    .split_once("<Othr>")
                    .expect("creditor scheme")
                    .1
                    .split_once("<Id>")
                    .expect("creditor ID")
                    .1;
                assert_eq!(id.get(2..4), Some("00"));
            }
        }
    }
}
