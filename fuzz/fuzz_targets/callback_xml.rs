#![no_main]

use laravel_rust_sepa_xml_core::{
    Amount, CreditTransferBuilder, CreditTransferPaymentInfo, CreditTransferTransaction, Limits, Sanitizer,
    SepaError, ValidationMode, validate_xml,
};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let input = String::from_utf8_lossy(data.get(..8192).unwrap_or(data)).into_owned();
    let callback_output = input.clone();
    let custom = Sanitizer::custom(move |_| callback_output.clone());
    let limits = Limits::new(1, 1, 32 * 1024, 4096);
    let mut builder = CreditTransferBuilder::new("MSG-001", "Example Corp");
    let Ok(amount) = Amount::from_cents(1) else { return };
    let payment = CreditTransferPaymentInfo::new("PMT-001", "Example Corp", "BE00000000000000");
    let transfer = CreditTransferTransaction::new(amount, "Jane Van Placeholder", "BE00000000000001");
    assert!(builder.set_limits(limits).is_ok());
    assert!(builder.add_payment_info("seed", payment).is_ok());
    assert!(builder.add_transfer("seed", transfer).is_ok());
    assert!(builder.set_sanitizer(custom).is_ok());
    match builder.as_xml() {
        Ok(xml) => {
            assert!(xml.len() <= limits.max_xml_bytes());
            assert!(validate_xml(xml, ValidationMode::Iso20022).is_ok());
            assert_eq!(xml.matches("<CdtTrfTxInf>").count(), 1);
            assert_eq!(xml.matches("<InstdAmt ").count(), 1);
        }
        Err(
            SepaError::InvalidXmlCharacter { .. }
            | SepaError::LimitExceeded { .. }
            | SepaError::FieldTooLong { .. }
            | SepaError::MissingRequiredField { .. }
            | SepaError::SchemaIncompatibility { .. },
        ) => {}
        Err(error) => panic!("Unexpected error: {error}"),
    }
});
