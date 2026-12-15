//! Independent Rust implementation of the behaviour of digitick/sepa-xml: generate ISO 20022 SEPA XML credit transfer and direct debit files.
//!
//! Upstream: <https://github.com/php-sepa-xml/php-sepa-xml>
//!
//! ```
//! assert_eq!(laravel_rust_sepa_xml::version(), env!("CARGO_PKG_VERSION"));
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod config;
mod http;
mod provider;

pub use config::SepaXmlConfig;
pub use http::{SepaXmlResponse, SepaXmlResponseError, sepa_xml_download, sepa_xml_response};
pub use laravel_rust_sepa_xml_core::*;
pub use provider::{SepaXmlManager, SepaXmlServiceProvider};

/// The version of this crate.
///
/// ```
/// assert!(!laravel_rust_sepa_xml::version().is_empty());
/// ```
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert_eq!(super::version(), env!("CARGO_PKG_VERSION"));
    }
}
