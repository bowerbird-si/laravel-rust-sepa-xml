use crate::SepaError;

/// Bounds work and memory per document.
///
/// ```
/// use laravel_rust_sepa_xml_core::Limits;
/// assert_eq!(Limits::default().max_payment_blocks(), 10_000);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Limits {
    max_payment_blocks: usize,
    max_transactions: usize,
    max_xml_bytes: usize,
    max_string_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self::new(10_000, 100_000, 64 * 1024 * 1024, 4096)
    }
}

impl Limits {
    /// Configures payment block, transaction, XML byte and field byte limits in that order.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::Limits::new(1, 2, 1024, 64).max_transactions(), 2);
    /// ```
    pub const fn new(
        max_payment_blocks: usize,
        max_transactions: usize,
        max_xml_bytes: usize,
        max_string_bytes: usize,
    ) -> Self {
        Self {
            max_payment_blocks,
            max_transactions,
            max_xml_bytes,
            max_string_bytes,
        }
    }

    /// Returns the maximum number of payment blocks.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::Limits::default().max_payment_blocks(), 10_000);
    /// ```
    pub const fn max_payment_blocks(self) -> usize {
        self.max_payment_blocks
    }

    /// Sets the maximum number of payment blocks.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::Limits::default().with_max_payment_blocks(2).max_payment_blocks(), 2);
    /// ```
    pub const fn with_max_payment_blocks(mut self, max: usize) -> Self {
        self.max_payment_blocks = max;
        self
    }

    /// Returns the maximum number of transactions.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::Limits::default().max_transactions(), 100_000);
    /// ```
    pub const fn max_transactions(self) -> usize {
        self.max_transactions
    }

    /// Sets the maximum number of transactions.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::Limits::default().with_max_transactions(2).max_transactions(), 2);
    /// ```
    pub const fn with_max_transactions(mut self, max: usize) -> Self {
        self.max_transactions = max;
        self
    }

    /// Returns the maximum number of XML bytes.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::Limits::default().max_xml_bytes(), 67_108_864);
    /// ```
    pub const fn max_xml_bytes(self) -> usize {
        self.max_xml_bytes
    }

    /// Sets the maximum number of XML bytes.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::Limits::default().with_max_xml_bytes(2).max_xml_bytes(), 2);
    /// ```
    pub const fn with_max_xml_bytes(mut self, max: usize) -> Self {
        self.max_xml_bytes = max;
        self
    }

    /// Returns the maximum number of field bytes.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::Limits::default().max_string_bytes(), 4_096);
    /// ```
    pub const fn max_string_bytes(self) -> usize {
        self.max_string_bytes
    }

    /// Sets the maximum number of field bytes.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::Limits::default().with_max_string_bytes(2).max_string_bytes(), 2);
    /// ```
    pub const fn with_max_string_bytes(mut self, max: usize) -> Self {
        self.max_string_bytes = max;
        self
    }
}

pub(crate) fn check_limit(value: usize, limit: &'static str, max: usize) -> Result<(), SepaError> {
    if value > max {
        return Err(SepaError::LimitExceeded { limit, max });
    }
    Ok(())
}
