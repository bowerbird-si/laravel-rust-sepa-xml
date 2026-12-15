use std::fmt;

use crate::SepaError;

/// Smallest accepted transaction amount in cents.
///
/// ```
/// assert_eq!(laravel_rust_sepa_xml_core::MIN_CENTS, 1);
/// ```
pub const MIN_CENTS: u64 = 1;
/// Largest accepted SEPA transaction amount in cents.
///
/// ```
/// assert_eq!(laravel_rust_sepa_xml_core::MAX_CENTS, 99_999_999_999);
/// ```
pub const MAX_CENTS: u64 = 99_999_999_999;
/// Largest supported ISO 20022 control sum in cents.
///
/// ```
/// assert_eq!(laravel_rust_sepa_xml_core::MAX_CTRL_SUM_CENTS, 999_999_999_999_999_999);
/// ```
pub const MAX_CTRL_SUM_CENTS: u64 = 999_999_999_999_999_999;

/// The exact positive minor-unit amount corresponding to a PHP transfer's amount.
///
/// ```
/// use laravel_rust_sepa_xml_core::Amount;
/// assert_eq!(Amount::from_cents(507)?.format(), "5.07");
/// # Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())
/// ```
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Amount(u64);

impl fmt::Debug for Amount {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Amount").finish_non_exhaustive()
    }
}

impl Amount {
    /// Checks the EPC transaction amount range.
    ///
    /// ```
    /// assert!(laravel_rust_sepa_xml_core::Amount::from_cents(0).is_err());
    /// ```
    pub fn from_cents(cents: u64) -> Result<Self, SepaError> {
        (MIN_CENTS..=MAX_CENTS)
            .contains(&cents)
            .then_some(Self(cents))
            .ok_or(SepaError::InvalidAmount)
    }

    /// Returns the amount in cents.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::Amount::from_cents(5)?.cents(), 5);
    /// # Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())
    /// ```
    pub const fn cents(self) -> u64 {
        self.0
    }

    /// Formats the amount as in PHP XML amount formatting.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::Amount::from_cents(5)?.format(), "0.05");
    /// # Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())
    /// ```
    pub fn format(self) -> String {
        format_cents(self.0)
    }
}

/// Formats cents as a decimal, including zero, like PHP XML amount formatting.
///
/// ```
/// assert_eq!(laravel_rust_sepa_xml_core::format_cents(0), "0.00");
/// ```
pub fn format_cents(cents: u64) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

/// Adds a minor-unit subtotal within the supported control-sum range.
///
/// ```
/// use laravel_rust_sepa_xml_core::{checked_control_sum, MAX_CTRL_SUM_CENTS};
/// assert!(checked_control_sum(MAX_CTRL_SUM_CENTS, 1).is_err());
/// ```
pub fn checked_control_sum(total: u64, cents: u64) -> Result<u64, SepaError> {
    total
        .checked_add(cents)
        .filter(|sum| *sum <= MAX_CTRL_SUM_CENTS)
        .ok_or(SepaError::AmountOverflow)
}
