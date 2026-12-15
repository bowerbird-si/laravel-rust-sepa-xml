#![no_main]

use laravel_rust_sepa_xml_core::default_sanitize;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    let input = String::from_utf8_lossy(bytes);
    let output = default_sanitize(&input);
    assert!(
        output
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"/-?:().,'+ ".contains(&c))
    );
    assert!(output.len() <= input.len());
    assert_eq!(default_sanitize(&output), output);
});
