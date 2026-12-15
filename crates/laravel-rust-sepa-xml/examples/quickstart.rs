//! Generate and verify a SEPA credit transfer.

use laravel_rust_sepa_xml::{
    Amount, CreditTransferBuilder, CreditTransferPaymentInfo, CreditTransferTransaction, ValidationMode,
    validate_xml,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut builder = CreditTransferBuilder::new("MSG-001", "Example Corp");
    builder.add_payment_info(
        "invoices",
        CreditTransferPaymentInfo::new("PMT-001", "Example Corp", "BE00000000000000").with_bic("TESTBEB0XXX"),
    )?;
    builder.add_transfer(
        "invoices",
        CreditTransferTransaction::new(
            Amount::from_cents(12550)?,
            "Jane Van Placeholder",
            "BE00000000000001",
        )
        .with_bic("TESTBEB0"),
    )?;
    let xml = builder.as_xml()?;
    let validation = validate_xml(xml, ValidationMode::StrictEpc)?;
    if !validation.valid {
        return Err(format!("Payment file failed validation: {:?}", validation.errors).into());
    }
    print!("{xml}");
    Ok(())
}
