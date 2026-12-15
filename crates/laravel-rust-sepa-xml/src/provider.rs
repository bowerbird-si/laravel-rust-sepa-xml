use laravel::{
    config::{Config, Env},
    container::Registrar,
    foundation::ServiceProvider,
};

use crate::{CreditTransferBuilder, DirectDebitBuilder, SepaError, SepaXmlConfig};

/// Creates configured builders corresponding to the PHP credit transfer and direct debit facades.
///
/// ```
/// use laravel_rust_sepa_xml::{SepaXmlConfig, SepaXmlManager};
/// let manager = SepaXmlManager::new(SepaXmlConfig::default());
/// let _builder = manager.credit_transfer("MSG-001", "Example Corp");
/// ```
#[derive(Clone, Debug, Default)]
pub struct SepaXmlManager {
    config: SepaXmlConfig,
}

impl SepaXmlManager {
    /// Creates a manager with the given Laravel configuration.
    ///
    /// ```
    /// use laravel_rust_sepa_xml::{SepaXmlConfig, SepaXmlManager};
    /// let _manager = SepaXmlManager::new(SepaXmlConfig::default());
    /// ```
    pub const fn new(config: SepaXmlConfig) -> Self {
        Self { config }
    }

    /// Returns the configured defaults for the PHP-style facades.
    ///
    /// ```
    /// use laravel_rust_sepa_xml::SepaXmlManager;
    /// assert_eq!(SepaXmlManager::default().config().credit_transfer_format.version(), 9);
    /// ```
    pub const fn config(&self) -> &SepaXmlConfig {
        &self.config
    }

    /// Constructs the PHP-style credit transfer facade with an explicit initiating party name.
    ///
    /// ```
    /// use laravel_rust_sepa_xml::SepaXmlManager;
    /// let _builder = SepaXmlManager::default().credit_transfer("MSG-001", "Example Corp");
    /// ```
    pub fn credit_transfer(
        &self,
        message_id: impl Into<String>,
        initiating_party_name: impl Into<String>,
    ) -> CreditTransferBuilder {
        let config = &self.config;
        CreditTransferBuilder::with_settings(
            config.group_header(message_id, initiating_party_name),
            config.credit_transfer_format.clone(),
            config.bank_profile,
            config.limits,
            config.sanitizer.clone(),
        )
    }

    /// Constructs the PHP-style direct debit facade with an explicit initiating party name.
    ///
    /// ```
    /// use laravel_rust_sepa_xml::SepaXmlManager;
    /// let _builder = SepaXmlManager::default().direct_debit("MSG-001", "Example Corp");
    /// ```
    pub fn direct_debit(
        &self,
        message_id: impl Into<String>,
        initiating_party_name: impl Into<String>,
    ) -> DirectDebitBuilder {
        let config = &self.config;
        DirectDebitBuilder::with_settings(
            config.group_header(message_id, initiating_party_name),
            config.direct_debit_format.clone(),
            config.bank_profile,
            config.limits,
            config.sanitizer.clone(),
        )
    }

    /// Constructs the PHP-style credit transfer facade with the configured initiating party.
    ///
    /// ```
    /// use laravel_rust_sepa_xml::{SepaXmlConfig, SepaXmlManager};
    /// let manager = SepaXmlManager::new(SepaXmlConfig::default().with_initiating_party_name("Example Corp"));
    /// assert!(manager.credit_transfer_with_default_party("MSG-001").is_ok());
    /// ```
    pub fn credit_transfer_with_default_party(
        &self,
        message_id: impl Into<String>,
    ) -> Result<CreditTransferBuilder, SepaError> {
        Ok(self.credit_transfer(message_id, self.default_party()?))
    }

    /// Constructs the PHP-style direct debit facade with the configured initiating party.
    ///
    /// ```
    /// use laravel_rust_sepa_xml::{SepaXmlConfig, SepaXmlManager};
    /// let manager = SepaXmlManager::new(SepaXmlConfig::default().with_initiating_party_name("Example Corp"));
    /// assert!(manager.direct_debit_with_default_party("MSG-001").is_ok());
    /// ```
    pub fn direct_debit_with_default_party(
        &self,
        message_id: impl Into<String>,
    ) -> Result<DirectDebitBuilder, SepaError> {
        Ok(self.direct_debit(message_id, self.default_party()?))
    }

    fn default_party(&self) -> Result<&str, SepaError> {
        self.config
            .initiating_party_name
            .as_deref()
            .filter(|name| !name.is_empty())
            .ok_or(SepaError::MissingRequiredField {
                field: "Nm",
                payment_index: None,
                transaction_index: None,
            })
    }
}

/// Registers the SEPA XML configuration and manager in Laravel.
///
/// ```
/// use laravel::Application;
/// use laravel_rust_sepa_xml::SepaXmlServiceProvider;
/// let _app = Application::configure().with_providers(|providers| {
///     providers.add(SepaXmlServiceProvider);
/// });
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct SepaXmlServiceProvider;

impl ServiceProvider for SepaXmlServiceProvider {
    fn config(&self, config: &mut Config, _: &Env) {
        config.set(SepaXmlConfig::default());
    }

    fn register(&self, app: &mut Registrar) {
        let config = app.config().section::<SepaXmlConfig>();
        app.instance(SepaXmlManager::new(config.clone()));
    }
}
