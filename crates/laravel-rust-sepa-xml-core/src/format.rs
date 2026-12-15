use crate::SepaError;

const SUPPORTED: &[&str] = &[
    "pain.001.001.03",
    "pain.001.001.04",
    "pain.001.001.05",
    "pain.001.001.06",
    "pain.001.001.07",
    "pain.001.001.08",
    "pain.001.001.09",
    "pain.001.001.10",
    "pain.001.001.12",
    "pain.001.002.03",
    "pain.001.003.03",
    "pain.008.001.02",
    "pain.008.001.03",
    "pain.008.001.04",
    "pain.008.001.05",
    "pain.008.001.06",
    "pain.008.001.07",
    "pain.008.001.08",
    "pain.008.001.09",
    "pain.008.001.10",
    "pain.008.001.11",
    "pain.008.002.02",
    "pain.008.003.02",
];

/// A parsed ISO 20022 message identifier, equivalent to PHP's message format object.
///
/// ```
/// use laravel_rust_sepa_xml_core::MessageFormat;
/// let format = MessageFormat::parse("PAIN.001.001.09")?;
/// assert!(!format.is_supported());
/// assert_eq!(format.message_name(), "PAIN.001.001.09");
/// # Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageFormat {
    name: String,
    sub_type: u16,
    variant: u16,
    version: u8,
}

impl MessageFormat {
    /// Parses a four-part identifier and preserves its letter case.
    ///
    /// ```
    /// assert!(laravel_rust_sepa_xml_core::MessageFormat::parse("pain.01.001.09").is_err());
    /// ```
    pub fn parse(name: &str) -> Result<Self, SepaError> {
        let bytes = name.as_bytes();
        if bytes.len() != 15
            || !bytes[..4].iter().all(u8::is_ascii_alphabetic)
            || [4, 8, 12].into_iter().any(|i| bytes[i] != b'.')
            || [&bytes[5..8], &bytes[9..12], &bytes[13..]]
                .into_iter()
                .any(|part| !part.iter().all(u8::is_ascii_digit))
        {
            return Err(SepaError::InvalidMessageFormat);
        }
        let number = |part: &[u8]| part.iter().fold(0u16, |n, b| n * 10 + u16::from(b - b'0'));
        Ok(Self {
            name: name.into(),
            sub_type: number(&bytes[5..8]),
            variant: number(&bytes[9..12]),
            version: number(&bytes[13..]) as u8,
        })
    }

    /// Returns PHP's default credit transfer format.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::MessageFormat::default_credit_transfer().version(), 9);
    /// ```
    pub fn default_credit_transfer() -> Self {
        Self {
            name: "pain.001.001.09".into(),
            sub_type: 1,
            variant: 1,
            version: 9,
        }
    }

    /// Returns PHP's default direct debit format.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::MessageFormat::default_direct_debit().sub_type(), 8);
    /// ```
    pub fn default_direct_debit() -> Self {
        Self {
            name: "pain.008.001.09".into(),
            sub_type: 8,
            variant: 1,
            version: 9,
        }
    }

    /// The original identifier, corresponding to PHP's message name.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::MessageFormat::default_credit_transfer().message_name(), "pain.001.001.09");
    /// ```
    pub fn message_name(&self) -> &str {
        &self.name
    }

    /// The original four-letter PHP message type.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::MessageFormat::default_credit_transfer().message_type(), "pain");
    /// ```
    pub fn message_type(&self) -> &str {
        &self.name[..4]
    }

    /// The numeric message subtype.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::MessageFormat::default_credit_transfer().sub_type(), 1);
    /// ```
    pub const fn sub_type(&self) -> u16 {
        self.sub_type
    }

    /// The numeric message variant.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::MessageFormat::default_credit_transfer().variant(), 1);
    /// ```
    pub const fn variant(&self) -> u16 {
        self.variant
    }

    /// The numeric message version.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::MessageFormat::default_direct_debit().version(), 9);
    /// ```
    pub const fn version(&self) -> u8 {
        self.version
    }

    /// Whether this has the credit transfer type and subtype.
    ///
    /// ```
    /// assert!(laravel_rust_sepa_xml_core::MessageFormat::default_credit_transfer().is_credit_transfer());
    /// ```
    pub fn is_credit_transfer(&self) -> bool {
        self.message_type() == "pain" && self.sub_type == 1
    }

    /// Whether this has the direct debit type and subtype.
    ///
    /// ```
    /// assert!(laravel_rust_sepa_xml_core::MessageFormat::default_direct_debit().is_direct_debit());
    /// ```
    pub fn is_direct_debit(&self) -> bool {
        self.message_type() == "pain" && self.sub_type == 8
    }

    /// Whether this identifier is in the lowercase supported catalogue.
    ///
    /// ```
    /// assert!(laravel_rust_sepa_xml_core::MessageFormat::default_direct_debit().is_supported());
    /// ```
    pub fn is_supported(&self) -> bool {
        self.canonical_name().is_some()
    }

    /// The supported format catalogue in PHP catalogue order.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::MessageFormat::supported().len(), 23);
    /// ```
    pub const fn supported() -> &'static [&'static str] {
        SUPPORTED
    }

    pub(crate) fn canonical_name(&self) -> Option<&'static str> {
        SUPPORTED.iter().copied().find(|entry| *entry == self.name)
    }

    /// The schema's financial institution BIC element name.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::MessageFormat::default_credit_transfer().bic_element(), "BICFI");
    /// ```
    pub fn bic_element(&self) -> &'static str {
        if self.variant == 1 && self.version >= if self.is_credit_transfer() { 4 } else { 3 } {
            "BICFI"
        } else {
            "BIC"
        }
    }

    /// Whether the schema wraps the credit transfer execution date in a date choice.
    ///
    /// ```
    /// assert!(laravel_rust_sepa_xml_core::MessageFormat::default_credit_transfer().wraps_execution_date());
    /// ```
    pub fn wraps_execution_date(&self) -> bool {
        self.is_credit_transfer() && self.variant == 1 && self.version >= 8
    }

    /// Whether the schema permits UETR.
    ///
    /// ```
    /// assert!(laravel_rust_sepa_xml_core::MessageFormat::default_direct_debit().supports_uetr());
    /// ```
    pub fn supports_uetr(&self) -> bool {
        self.variant == 1 && self.version >= if self.is_credit_transfer() { 9 } else { 8 }
    }

    /// Whether structured postal fields are available.
    ///
    /// ```
    /// assert!(laravel_rust_sepa_xml_core::MessageFormat::default_credit_transfer().supports_structured_address());
    /// ```
    pub const fn supports_structured_address(&self) -> bool {
        self.variant == 1
    }

    /// Whether the schema permits the postal floor field.
    ///
    /// ```
    /// assert!(laravel_rust_sepa_xml_core::MessageFormat::default_credit_transfer().supports_floor());
    /// ```
    pub fn supports_floor(&self) -> bool {
        self.supports_uetr()
    }

    /// Whether the schema permits instruction priority.
    ///
    /// ```
    /// assert!(laravel_rust_sepa_xml_core::MessageFormat::default_credit_transfer().supports_instruction_priority());
    /// ```
    pub const fn supports_instruction_priority(&self) -> bool {
        self.variant == 1
    }

    /// Whether the schema permits local instrument selection.
    ///
    /// ```
    /// assert!(laravel_rust_sepa_xml_core::MessageFormat::default_direct_debit().supports_local_instrument());
    /// ```
    pub fn supports_local_instrument(&self) -> bool {
        self.variant == 1 || self.is_direct_debit()
    }

    pub(crate) fn allows_other_agent(&self, agent: &str) -> bool {
        self.variant == 1 || (self.variant == 3 && !(self.is_credit_transfer() && agent == "CdtrAgt"))
    }
}

impl std::str::FromStr for MessageFormat {
    type Err = SepaError;
    fn from_str(name: &str) -> Result<Self, Self::Err> {
        Self::parse(name)
    }
}
