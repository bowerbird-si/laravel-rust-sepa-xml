use std::fmt;

use crate::{BankProfileOptions, GroupHeader, Limits, MessageFormat, Sanitizer};

/// Laravel configuration for the SEPA XML builders. These settings correspond to PHP facade options.
///
/// ```
/// use laravel_rust_sepa_xml::{Limits, SepaXmlConfig};
/// let config = SepaXmlConfig::default().with_limits(Limits::default().with_max_transactions(500));
/// assert_eq!(config.limits.max_transactions(), 500);
/// ```
#[derive(Clone)]
#[non_exhaustive]
pub struct SepaXmlConfig {
    /// Default format for credit transfers.
    pub credit_transfer_format: MessageFormat,
    /// Default format for collections.
    pub direct_debit_format: MessageFormat,
    /// Bank-specific output settings.
    pub bank_profile: BankProfileOptions,
    /// Resource limits applied per document.
    pub limits: Limits,
    /// Per-document text strategy.
    pub sanitizer: Sanitizer,
    /// Default initiating party name, required when using the default-party factories.
    pub initiating_party_name: Option<String>,
    /// Default initiating party identification.
    pub initiating_party_id: Option<String>,
    /// Default initiating party identification scheme.
    pub initiating_party_scheme: Option<String>,
    /// Default initiating party identification issuer.
    pub initiating_party_issuer: Option<String>,
}

impl fmt::Debug for SepaXmlConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SepaXmlConfig")
            .field("credit_transfer_format", &self.credit_transfer_format)
            .field("direct_debit_format", &self.direct_debit_format)
            .field("bank_profile", &self.bank_profile)
            .field("limits", &self.limits)
            .field("sanitizer", &self.sanitizer)
            .finish_non_exhaustive()
    }
}

impl Default for SepaXmlConfig {
    fn default() -> Self {
        Self {
            credit_transfer_format: MessageFormat::default_credit_transfer(),
            direct_debit_format: MessageFormat::default_direct_debit(),
            bank_profile: BankProfileOptions::default(),
            limits: Limits::default(),
            sanitizer: Sanitizer::default(),
            initiating_party_name: None,
            initiating_party_id: None,
            initiating_party_scheme: None,
            initiating_party_issuer: None,
        }
    }
}

impl SepaXmlConfig {
    /// Sets the default PHP credit transfer format.
    ///
    /// ```
    /// use laravel_rust_sepa_xml::{MessageFormat, SepaXmlConfig};
    /// let _config = SepaXmlConfig::default().with_credit_transfer_format(MessageFormat::parse("pain.001.001.03")?);
    /// # Ok::<(), laravel_rust_sepa_xml::SepaError>(())
    /// ```
    pub fn with_credit_transfer_format(mut self, format: MessageFormat) -> Self {
        self.credit_transfer_format = format;
        self
    }

    /// Sets the default PHP direct debit format.
    ///
    /// ```
    /// use laravel_rust_sepa_xml::{MessageFormat, SepaXmlConfig};
    /// let _config = SepaXmlConfig::default().with_direct_debit_format(MessageFormat::parse("pain.008.001.02")?);
    /// # Ok::<(), laravel_rust_sepa_xml::SepaError>(())
    /// ```
    pub fn with_direct_debit_format(mut self, format: MessageFormat) -> Self {
        self.direct_debit_format = format;
        self
    }

    /// Sets the default PHP bank-profile options.
    ///
    /// ```
    /// use laravel_rust_sepa_xml::{BankProfileOptions, SepaXmlConfig};
    /// let _config = SepaXmlConfig::default().with_bank_profile(BankProfileOptions::default());
    /// ```
    pub fn with_bank_profile(mut self, profile: BankProfileOptions) -> Self {
        self.bank_profile = profile;
        self
    }

    /// Sets the default resource limits.
    ///
    /// ```
    /// use laravel_rust_sepa_xml::{Limits, SepaXmlConfig};
    /// let _config = SepaXmlConfig::default().with_limits(Limits::default().with_max_transactions(250));
    /// ```
    pub fn with_limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    /// Sets the default PHP-style text sanitiser.
    ///
    /// ```
    /// use laravel_rust_sepa_xml::{Sanitizer, SepaXmlConfig};
    /// let _config = SepaXmlConfig::default().with_sanitizer(Sanitizer::disabled());
    /// ```
    pub fn with_sanitizer(mut self, sanitizer: Sanitizer) -> Self {
        self.sanitizer = sanitizer;
        self
    }

    /// Sets the PHP initiating party name used by the default-party factories.
    ///
    /// ```
    /// use laravel_rust_sepa_xml::SepaXmlConfig;
    /// let config = SepaXmlConfig::default().with_initiating_party_name("Example Corp");
    /// assert_eq!(config.initiating_party_name.as_deref(), Some("Example Corp"));
    /// ```
    pub fn with_initiating_party_name(mut self, name: impl Into<String>) -> Self {
        self.initiating_party_name = Some(name.into());
        self
    }

    /// Sets the default PHP initiating party identifier.
    ///
    /// ```
    /// use laravel_rust_sepa_xml::SepaXmlConfig;
    /// let _config = SepaXmlConfig::default().with_initiating_party_id("ORG-001");
    /// ```
    pub fn with_initiating_party_id(mut self, id: impl Into<String>) -> Self {
        self.initiating_party_id = Some(id.into());
        self
    }

    /// Sets the default PHP initiating party scheme.
    ///
    /// ```
    /// use laravel_rust_sepa_xml::SepaXmlConfig;
    /// let _config = SepaXmlConfig::default().with_initiating_party_scheme("BANK");
    /// ```
    pub fn with_initiating_party_scheme(mut self, scheme: impl Into<String>) -> Self {
        self.initiating_party_scheme = Some(scheme.into());
        self
    }

    /// Sets the default PHP initiating party issuer.
    ///
    /// ```
    /// use laravel_rust_sepa_xml::SepaXmlConfig;
    /// let _config = SepaXmlConfig::default().with_initiating_party_issuer("Example Corp");
    /// ```
    pub fn with_initiating_party_issuer(mut self, issuer: impl Into<String>) -> Self {
        self.initiating_party_issuer = Some(issuer.into());
        self
    }

    pub(crate) fn group_header(
        &self,
        message_id: impl Into<String>,
        party_name: impl Into<String>,
    ) -> GroupHeader {
        let mut header = GroupHeader::new(message_id, party_name);
        header.initiating_party_id.clone_from(&self.initiating_party_id);
        header
            .initiating_party_scheme
            .clone_from(&self.initiating_party_scheme);
        header.issuer.clone_from(&self.initiating_party_issuer);
        header
    }
}
