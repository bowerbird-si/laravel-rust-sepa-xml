#![no_main]

use laravel_rust_sepa_xml_core::{
    Amount, CreditTransferBuilder, CreditTransferPaymentInfo, CreditTransferTransaction, DirectDebitBuilder,
    DirectDebitPaymentInfo, DirectDebitTransaction, Limits, MessageFormat, Remittance, Sanitizer, SepaDate,
    SepaDateTime, SepaError, SequenceType, ValidationMode, validate_xml,
};
use libfuzzer_sys::fuzz_target;

const IBAN: &str = "BE00000000000000";
const BIC: &str = "TESTBEB0XXX";

fn exercise(result: Result<&str, SepaError>, limits: Limits, transaction: &str, expect_valid: bool) {
    if let Ok(xml) = result {
        assert!(xml.len() <= limits.max_xml_bytes());
        assert_eq!(xml.matches(transaction).count(), 1);
        let iso = validate_xml(xml, ValidationMode::Iso20022);
        assert!(iso.is_ok());
        if expect_valid {
            assert!(iso.is_ok_and(|report| report.valid));
        }
        assert!(validate_xml(xml, ValidationMode::StrictEpc).is_ok());
    }
}

fuzz_target!(|data: &[u8]| {
    let Some((&selector, bytes)) = data.split_first() else {
        return;
    };
    let text = String::from_utf8_lossy(bytes.get(..8192).unwrap_or(bytes));
    let _ = validate_xml(&text, ValidationMode::Iso20022);
    let _ = SepaDate::parse_flexible(&text);
    let _ = SepaDateTime::parse_rfc3339(&text);

    let catalogue = MessageFormat::supported();
    let candidate = catalogue[usize::from(selector) % catalogue.len()];
    let Ok(format) = MessageFormat::parse(candidate) else {
        return;
    };
    let Ok(amount) = Amount::from_cents(u64::from(selector) + 1) else {
        return;
    };
    let Ok(signature) = SepaDate::from_ymd(2026, 1, 15) else {
        return;
    };
    let limits = Limits::new(1, 1, 16 * 1024, 4096);
    let sanitizer = if selector.is_multiple_of(2) {
        Sanitizer::default()
    } else {
        Sanitizer::disabled()
    };
    let remittance = Remittance::default().with_unstructured(text.as_ref());
    let (name, id) = if selector.is_multiple_of(3) {
        (text.as_ref(), "MSG-001")
    } else {
        ("Example Corp", text.as_ref())
    };
    if format.is_credit_transfer() {
        let mut builder = CreditTransferBuilder::new(id, name);
        assert!(builder.set_format(format).is_ok());
        assert!(builder.set_limits(limits).is_ok());
        assert!(builder.set_sanitizer(sanitizer).is_ok());
        assert!(
            builder
                .add_payment_info(
                    "seed",
                    CreditTransferPaymentInfo::new("PMT-001", "Example Corp", IBAN).with_bic(BIC)
                )
                .is_ok()
        );
        assert!(
            builder
                .add_transfer(
                    "seed",
                    CreditTransferTransaction::new(amount, "Jane Van Placeholder", IBAN)
                        .with_bic(BIC)
                        .with_remittance(remittance)
                )
                .is_ok()
        );
        exercise(builder.as_xml(), limits, "<CdtTrfTxInf>", true);
    } else {
        let mut builder = DirectDebitBuilder::new(id, name);
        assert!(builder.set_format(format).is_ok());
        assert!(builder.set_limits(limits).is_ok());
        assert!(builder.set_sanitizer(sanitizer).is_ok());
        assert!(
            builder
                .add_payment_info(
                    "seed",
                    DirectDebitPaymentInfo::new("PMT-001", "Example Corp", IBAN)
                        .with_bic(BIC)
                        .with_sequence_type(SequenceType::Ooff)
                        .with_creditor_id("BE00ZZZ0000000001")
                )
                .is_ok()
        );
        assert!(
            builder
                .add_transfer(
                    "seed",
                    DirectDebitTransaction::new(amount, "Jane Van Placeholder", IBAN)
                        .with_bic(BIC)
                        .with_mandate_id("MDT-001")
                        .with_mandate_sign_date(signature)
                        .with_remittance(remittance)
                )
                .is_ok()
        );
        exercise(builder.as_xml(), limits, "<DrctDbtTxInf>", true);
    }
});
