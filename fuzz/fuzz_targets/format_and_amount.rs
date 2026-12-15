#![no_main]

use laravel_rust_sepa_xml_core::{Amount, MAX_CENTS, MessageFormat, format_cents};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    if let Ok(input) = std::str::from_utf8(bytes)
        && let Ok(format) = MessageFormat::parse(input)
    {
        assert_eq!(format.message_name(), input);
        assert!(format.sub_type() < 1000 && format.variant() < 1000 && format.version() < 100);
        assert_eq!(
            format.is_supported(),
            MessageFormat::supported()
                .iter()
                .any(|v| v.eq_ignore_ascii_case(input))
        );
    }
    let mut number = [0; 8];
    let length = bytes.len().min(number.len());
    number[..length].copy_from_slice(&bytes[..length]);
    let cents = u64::from_le_bytes(number);
    let formatted = format_cents(cents);
    let (whole, fractional) = formatted.split_once('.').unwrap_or_default();
    assert_eq!(whole.parse::<u64>(), Ok(cents / 100));
    assert_eq!(fractional.parse::<u64>(), Ok(cents % 100));
    assert_eq!(fractional.len(), 2);
    assert_eq!(
        Amount::from_cents(cents).is_ok(),
        (1..=MAX_CENTS).contains(&cents)
    );
});
