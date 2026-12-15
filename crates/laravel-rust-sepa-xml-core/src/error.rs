use std::fmt;

/// A payment file error. PHP reports comparable failures through argument and transfer file configuration exceptions.
///
/// ```
/// use laravel_rust_sepa_xml_core::{Amount, SepaError};
/// assert_eq!(Amount::from_cents(0), Err(SepaError::InvalidAmount));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SepaError {
    /// The format identifier has incorrect syntax.
    InvalidMessageFormat,
    /// The format is unavailable for this document type.
    UnsupportedMessageFormat,
    /// The payment method does not apply to the document type.
    InvalidPaymentMethod,
    /// The instruction priority is outside the supported codes.
    InvalidInstructionPriority,
    /// The local instrument is outside the supported codes.
    InvalidLocalInstrument,
    /// The service level must be SEPA.
    InvalidServiceLevel,
    /// The collection sequence is outside the supported codes.
    InvalidSequenceType,
    /// A transaction amount is outside the permitted range.
    InvalidAmount,
    /// A control sum exceeds the representable range.
    AmountOverflow,
    /// A date is malformed, impossible or outside the supported calendar.
    InvalidDate,
    /// A timestamp is malformed or contains an invalid component.
    InvalidDateTime,
    /// A supplied BIC is empty.
    InvalidBic,
    /// A mandatory value is missing.
    MissingRequiredField {
        /// Model field name.
        field: &'static str,
        /// Zero-based payment block index, when applicable.
        payment_index: Option<usize>,
        /// Zero-based transaction index within the payment block, when applicable.
        transaction_index: Option<usize>,
    },
    /// A document has no payment blocks.
    EmptyTransferFile,
    /// A payment block has no transactions.
    EmptyPaymentBlock {
        /// Zero-based index of the empty block.
        payment_index: usize,
    },
    /// A feature is incompatible with the selected schema.
    SchemaIncompatibility {
        /// Static rule identifier.
        rule: &'static str,
        /// Zero-based payment block index, when applicable.
        payment_index: Option<usize>,
        /// Zero-based transaction index within the payment block, when applicable.
        transaction_index: Option<usize>,
    },
    /// A payment block name is already in use.
    DuplicatePaymentBlock,
    /// No payment block has the requested name.
    UnknownPaymentBlock,
    /// A successful render has frozen the convenience builder.
    AlreadyFinalized,
    /// A configured resource limit has been reached.
    LimitExceeded {
        /// Static name of the limit.
        limit: &'static str,
        /// Maximum permitted value.
        max: usize,
    },
    /// A field exceeds its ISO 20022 character length limit.
    FieldTooLong {
        /// Static name of the affected XML field.
        field: &'static str,
        /// Maximum permitted Unicode scalar count.
        max: usize,
    },
    /// A string contains a character forbidden in XML 1.0.
    InvalidXmlCharacter {
        /// Static name of the affected XML field.
        field: &'static str,
    },
    /// The input is malformed XML or has an unusable schema declaration.
    InvalidSchema {
        /// Static reason for rejecting the input.
        reason: &'static str,
    },
}

impl fmt::Display for SepaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for SepaError {}

/// A rule violation returned by the schema checker. PHP exposes comparable information through XSD validation.
///
/// ```
/// use laravel_rust_sepa_xml_core::{validate_xml, ValidationMode};
/// let xml = r#"<Document xmlns="urn:iso:std:iso:20022:tech:xsd:pain.001.001.09"/>"#;
/// assert_eq!(validate_xml(xml, ValidationMode::Iso20022)?.errors[0].path, "/Document");
/// # Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SchemaValidationError {
    /// Schema element path, with zero-based payment and transaction indexes where applicable.
    pub path: String,
    /// Rule identifier.
    pub rule: String,
    /// Description of the violated rule.
    pub message: String,
}

impl fmt::Display for SchemaValidationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} [{}] {}", self.path, self.rule, self.message)
    }
}

/// The verdict and diagnostics corresponding to PHP transfer file XSD validation.
///
/// ```
/// use laravel_rust_sepa_xml_core::{validate_xml, ValidationMode};
/// let xml = r#"<Document xmlns="urn:iso:std:iso:20022:tech:xsd:pain.008.001.09"/>"#;
/// assert!(!validate_xml(xml, ValidationMode::Iso20022)?.valid);
/// # Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SchemaValidationResult {
    /// Whether all checked schema rules passed.
    pub valid: bool,
    /// Bounded diagnostics with no banking values.
    pub errors: Vec<SchemaValidationError>,
}
