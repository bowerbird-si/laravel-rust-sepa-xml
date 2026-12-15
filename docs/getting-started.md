# Getting started

Install `laravel-rust-sepa-xml`, generate a validated ISO 20022 `pain.001.001.09` credit transfer file, and wire the Laravel service provider in a few minutes.

## Prerequisites

- Rust 1.99 or newer (edition 2024).
- `laravel-rust` 0.3 if you use the Laravel adapter crate (`laravel-rust-sepa-xml`). For framework-free projects, depend only on `laravel-rust-sepa-xml-core`.

## Installation

Add the Laravel adapter (which re-exports the core API):

```shellscript
cargo add --git https://github.com/bowerbird-si/laravel-rust-sepa-xml laravel-rust-sepa-xml
```

Or add only the framework-free core crate:

```shellscript
cargo add --git https://github.com/bowerbird-si/laravel-rust-sepa-xml laravel-rust-sepa-xml-core
```

## Minimal runnable example

This example builds a `pain.001.001.09` credit transfer with one payment block and one transaction, validates it against strict EPC SEPA rules, and prints the UTF-8 XML:

```rust
use laravel_rust_sepa_xml::{
    Amount, CreditTransferBuilder, CreditTransferPaymentInfo, CreditTransferTransaction,
    ValidationMode, validate_xml,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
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
```

The same program lives in [`crates/laravel-rust-sepa-xml/examples/quickstart.rs`](../crates/laravel-rust-sepa-xml/examples/quickstart.rs) and is built and run in CI.

## Laravel for Rust setup

Register `SepaXmlServiceProvider` and configure defaults with `SepaXmlConfig`:

```rust
use laravel::Application;
use laravel_rust_sepa_xml::{
    BankProfileOptions, Limits, MessageFormat, SepaXmlConfig, SepaXmlManager,
    SepaXmlServiceProvider,
};

async fn configure_app() -> Result<(), Box<dyn std::error::Error>> {
    let app = Application::configure()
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

    let manager = app.resolve::<SepaXmlManager>().await;
    let mut builder = manager.credit_transfer_with_default_party("MSG-APP-001")?;
    builder.set_format(MessageFormat::default_credit_transfer())?;
    Ok(())
}
```

Once registered, inject `SepaXmlManager` into handlers or jobs to build pre-configured `CreditTransferBuilder` and `DirectDebitBuilder` instances.

## Next

- Read [Credit transfers](credit-transfer.md) for all 11 `pain.001` versions, payment options, and remittance modes.
- Read [Direct debits](direct-debit.md) for `pain.008` mandates, sequence types, and amendments.
- Read [Cookbook](cookbook.md) for complete end-to-end recipes including HTTP downloads.
