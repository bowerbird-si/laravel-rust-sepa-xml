use std::fmt;

use crate::{
    Amount, Limits, MessageFormat, Sanitizer, SchemaValidationResult, SepaDate, SepaDateTime, SepaError,
};

macro_rules! codes {
    ($(#[$docs:meta])* $name:ident, $error:ident, $example:literal; $($variant:ident = $code:literal => $meaning:literal),+ $(,)?) => {
        $(#[$docs])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name {
            $(#[doc = $meaning] $variant),+
        }
        impl $name {
            /// Parses a case-insensitive code.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::", stringify!($name), ";\nassert!(", stringify!($name), "::parse(\"", $example, "\").is_ok());\n```")]
            pub fn parse(value: &str) -> Result<Self, SepaError> {
                $(if value.eq_ignore_ascii_case($code) { return Ok(Self::$variant); })+
                Err(SepaError::$error)
            }

            /// Returns the canonical uppercase ISO 20022 code.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::", stringify!($name), ";\nassert_eq!(", stringify!($name), "::parse(\"", $example, "\")?.code(), \"", $example, "\");\n# Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())\n```")]
            pub const fn code(self) -> &'static str {
                match self { $(Self::$variant => $code),+ }
            }
        }
        impl std::str::FromStr for $name {
            type Err = SepaError;
            fn from_str(value: &str) -> Result<Self, Self::Err> { Self::parse(value) }
        }
    };
}

codes!(
    /// Payment method corresponding to PHP payment information.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::PaymentMethod::Trf.code(), "TRF");
    /// ```
    PaymentMethod, InvalidPaymentMethod, "TRF";
    Trf = "TRF" => "Credit transfer.",
    Dd = "DD" => "Direct debit.",
);
codes!(
    /// Instruction priority corresponding to the PHP payment information code.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::InstructionPriority::High.code(), "HIGH");
    /// ```
    InstructionPriority, InvalidInstructionPriority, "HIGH";
    Norm = "NORM" => "Normal processing.",
    High = "HIGH" => "High priority processing.",
);
codes!(
    /// Local instrument code corresponding to PHP local instrument selection.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::LocalInstrumentCode::Core.code(), "CORE");
    /// ```
    LocalInstrumentCode, InvalidLocalInstrument, "CORE";
    Core = "CORE" => "SEPA Core.",
    B2b = "B2B" => "SEPA Business to Business.",
    Cor1 = "COR1" => "Historical SEPA Core expedited collection.",
);
codes!(
    /// Transaction service level corresponding to the PHP service level setter.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::ServiceLevel::Sepa.code(), "SEPA");
    /// ```
    ServiceLevel, InvalidServiceLevel, "SEPA";
    Sepa = "SEPA" => "Single Euro Payments Area.",
);
codes!(
    /// Direct debit sequence corresponding to PHP collection sequence type.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::SequenceType::Ooff.code(), "OOFF");
    /// ```
    SequenceType, InvalidSequenceType, "OOFF";
    Frst = "FRST" => "First collection in a recurring series.",
    Rcur = "RCUR" => "Recurring collection.",
    Ooff = "OOFF" => "One-off collection.",
    Fnal = "FNAL" => "Final collection in a recurring series.",
);

/// Code or proprietary instrument corresponding to PHP credit transfer payment type information.
///
/// ```
/// use laravel_rust_sepa_xml_core::{LocalInstrument, LocalInstrumentCode};
/// let _instrument = LocalInstrument::Code(LocalInstrumentCode::Core);
/// ```
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum LocalInstrument {
    /// An enumerated instrument.
    Code(LocalInstrumentCode),
    /// Bank-specific instrument text.
    Proprietary(String),
}

/// Chooses the rules for built-in schema validation. PHP offers baseline XSD validation.
///
/// ```
/// use laravel_rust_sepa_xml_core::ValidationMode;
/// assert_eq!(ValidationMode::default(), ValidationMode::Iso20022);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum ValidationMode {
    /// Baseline rules for the declared ISO 20022 schema.
    #[default]
    Iso20022,
    /// Apply EPC restrictions in addition to the ISO 20022 rules.
    StrictEpc,
}

// Helper macros share the setter implementation across the two payment families.
// The example expression is supplied by each model so it exercises its actual constructor.
macro_rules! with_optional {
    ($example:literal; $($(#[$attr:meta])* $method:ident => $($field:ident).+ : $ty:ty = $value:literal),* $(,)?) => {
        $($(#[$attr])*
        #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nlet _value = ", $example, ".", stringify!($method), "(", $value, ");\n# Ok::<(), SepaError>(())\n```")]
        pub fn $method(mut self, value: $ty) -> Self {
            self.$($field).+ = Some(value.into());
            self
        })*
    };
}

macro_rules! with_value {
    ($example:literal; $($(#[$attr:meta])* $method:ident => $($field:ident).+ : $ty:ty = $value:literal),* $(,)?) => {
        $($(#[$attr])*
        #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nlet _value = ", $example, ".", stringify!($method), "(", $value, ");\n# Ok::<(), SepaError>(())\n```")]
        pub fn $method(mut self, value: $ty) -> Self {
            self.$($field).+ = value.into();
            self
        })*
    };
}

/// Bank-specific flags corresponding to PHP transfer file writer options.
///
/// ```
/// use laravel_rust_sepa_xml_core::BankProfileOptions;
/// let profile = BankProfileOptions::default().with_omit_agent_if_bic_missing(true);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct BankProfileOptions {
    /// Suppress the group header control sum.
    pub omit_group_header_control_sum: bool,
    /// Suppress agent wrappers when no BIC was supplied.
    pub omit_agent_if_bic_missing: bool,
}

impl BankProfileOptions {
    with_value!("BankProfileOptions::default()";
        /// Sets the PHP bank-profile flag for suppressing the header control sum.
        with_omit_group_header_control_sum => omit_group_header_control_sum: bool = "true",
        /// Sets the PHP bank-profile flag for omitting an agent without a BIC.
        with_omit_agent_if_bic_missing => omit_agent_if_bic_missing: bool = "true",
    );
}

/// Structured and free-form address fields corresponding to PHP payment and transfer addresses.
///
/// ```
/// use laravel_rust_sepa_xml_core::PostalAddress;
/// let _address = PostalAddress::default().with_country("BE").with_building_number("0");
/// ```
#[derive(Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct PostalAddress {
    /// Street name.
    pub street_name: Option<String>,
    /// Building number.
    pub building_number: Option<String>,
    /// Floor, for schemas that support it.
    pub floor_number: Option<String>,
    /// Postal code.
    pub post_code: Option<String>,
    /// Town name.
    pub town_name: Option<String>,
    /// Two-letter country code.
    pub country: Option<String>,
    /// Unstructured address lines.
    pub address_lines: Vec<String>,
}

impl PostalAddress {
    with_optional!("PostalAddress::default()";
        /// Sets the PHP street name field.
        with_street_name => street_name: impl Into<String> = "\"Placeholder Lane\"",
        /// Sets the PHP building number field.
        with_building_number => building_number: impl Into<String> = "\"0\"",
        /// Sets the PHP floor number field.
        with_floor_number => floor_number: impl Into<String> = "\"0\"",
        /// Sets the PHP postal code field.
        with_post_code => post_code: impl Into<String> = "\"1000\"",
        /// Sets the PHP town name field.
        with_town_name => town_name: impl Into<String> = "\"Exampletown\"",
        /// Sets the PHP country field.
        with_country => country: impl Into<String> = "\"BE\"",
    );

    /// Adds an unstructured address line to the PHP postal address information.
    ///
    /// ```
    /// use laravel_rust_sepa_xml_core::PostalAddress;
    /// assert_eq!(PostalAddress::default().with_address_line("Placeholder Lane").address_lines.len(), 1);
    /// ```
    pub fn with_address_line(mut self, line: impl Into<String>) -> Self {
        self.address_lines.push(line.into());
        self
    }
}

/// Transaction remittance information corresponding to PHP remittance setters.
///
/// ```
/// use laravel_rust_sepa_xml_core::Remittance;
/// let _remittance = Remittance::default().with_unstructured("Invoice 001");
/// ```
#[derive(Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Remittance {
    /// Free-form remittance information, used when a structured reference is absent.
    pub unstructured: Option<String>,
    /// Structured creditor reference.
    pub creditor_reference: Option<String>,
    /// Optional structured creditor reference issuer.
    pub issuer: Option<String>,
}

impl Remittance {
    with_optional!("Remittance::default()";
        /// Sets the PHP unstructured remittance field.
        with_unstructured => unstructured: impl Into<String> = "\"Invoice 001\"",
        /// Sets the PHP structured creditor reference field.
        with_creditor_reference => creditor_reference: impl Into<String> = "\"RF00000001\"",
        /// Sets the PHP structured reference type or issuer.
        with_issuer => issuer: impl Into<String> = "\"ISO\"",
    );
}

/// Collection amendment corresponding to PHP direct debit amendment fields.
///
/// ```
/// use laravel_rust_sepa_xml_core::MandateAmendment;
/// let _amendment = MandateAmendment::default().with_amended_debtor_account(true);
/// ```
#[derive(Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct MandateAmendment {
    /// Previous mandate reference.
    pub original_mandate_id: Option<String>,
    /// Previous debtor account identifier.
    pub original_debtor_iban: Option<String>,
    /// Marks a debtor account change.
    pub amended_debtor_account: bool,
}

impl MandateAmendment {
    with_optional!("MandateAmendment::default()";
        /// Sets the PHP original mandate ID field.
        with_original_mandate_id => original_mandate_id: impl Into<String> = "\"MDT-001\"",
        /// Sets the PHP original debtor IBAN field.
        with_original_debtor_iban => original_debtor_iban: impl Into<String> = "\"BE00000000000000\"",
    );
    with_value!("MandateAmendment::default()";
        /// Sets the PHP debtor account amendment flag.
        with_amended_debtor_account => amended_debtor_account: bool = "true",
    );
}

/// A group header corresponding to PHP group header construction.
///
/// ```
/// use laravel_rust_sepa_xml_core::GroupHeader;
/// let header = GroupHeader::new("MSG-001", "Example Corp");
/// assert!(!header.is_test());
/// ```
#[derive(Clone)]
#[non_exhaustive]
pub struct GroupHeader {
    /// Unique message identifier.
    pub message_id: String,
    /// Initiating party name.
    pub initiating_party_name: String,
    /// Creation timestamp.
    pub creation_date_time: SepaDateTime,
    /// Optional PHP-style timestamp formatting pattern.
    pub creation_date_time_format: Option<String>,
    /// Optional identification for the initiating party.
    pub initiating_party_id: Option<String>,
    /// Optional credit transfer organisation scheme.
    pub initiating_party_scheme: Option<String>,
    /// Optional identifier issuer.
    pub issuer: Option<String>,
    is_test: bool,
}

impl GroupHeader {
    /// Constructs the PHP-style group header with the current UTC time.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::GroupHeader::new("MSG-001", "Example Corp").message_id, "MSG-001");
    /// ```
    pub fn new(message_id: impl Into<String>, initiating_party_name: impl Into<String>) -> Self {
        Self {
            message_id: message_id.into(),
            initiating_party_name: initiating_party_name.into(),
            creation_date_time: SepaDateTime::now_utc(),
            creation_date_time_format: None,
            initiating_party_id: None,
            initiating_party_scheme: None,
            issuer: None,
            is_test: false,
        }
    }

    /// Returns PHP test-message metadata.
    ///
    /// ```
    /// assert!(laravel_rust_sepa_xml_core::GroupHeader::new("MSG-001", "Example Corp").with_test(true).is_test());
    /// ```
    pub const fn is_test(&self) -> bool {
        self.is_test
    }

    with_optional!("GroupHeader::new(\"MSG-001\", \"Example Corp\")";
        /// Sets the PHP initiating party identification.
        with_initiating_party_id => initiating_party_id: impl Into<String> = "\"ORG-001\"",
        /// Sets the PHP initiating party scheme.
        with_initiating_party_scheme => initiating_party_scheme: impl Into<String> = "\"BANK\"",
        /// Sets the PHP initiating party identification issuer.
        with_issuer => issuer: impl Into<String> = "\"Example Corp\"",
        /// Sets the PHP creation timestamp formatting pattern.
        with_creation_date_time_format => creation_date_time_format: impl Into<String> = "r\"Y-m-d\\TH:i:s\"",
    );
    with_value!("GroupHeader::new(\"MSG-001\", \"Example Corp\")";
        /// Sets the PHP group header's creation timestamp.
        with_creation_date_time => creation_date_time: SepaDateTime = "SepaDateTime::from_utc(2026, 6, 15, 10, 30, 0)?",
        /// Sets the PHP test-message metadata flag.
        with_test => is_test: bool = "true",
    );
}

#[derive(Clone)]
pub(crate) struct Payment {
    pub id: String,
    pub name: String,
    pub iban: String,
    pub bic: Option<String>,
    pub due_date: Option<SepaDate>,
    pub due_date_format: Option<String>,
    pub batch_booking: Option<bool>,
    pub instruction_priority: Option<InstructionPriority>,
}

impl Payment {
    fn new(id: impl Into<String>, name: impl Into<String>, iban: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            iban: iban.into(),
            bic: None,
            due_date: None,
            due_date_format: None,
            batch_booking: None,
            instruction_priority: None,
        }
    }
}

#[derive(Clone)]
pub(crate) struct Transaction {
    pub amount: Amount,
    pub name: String,
    pub iban: String,
    pub bic: Option<String>,
    pub end_to_end_id: Option<String>,
    pub instruction_id: Option<String>,
    pub uetr: Option<String>,
    pub currency: String,
    pub postal_address: PostalAddress,
    pub remittance: Remittance,
}

impl Transaction {
    fn new(amount: Amount, name: impl Into<String>, iban: impl Into<String>) -> Self {
        Self {
            amount,
            name: name.into(),
            iban: iban.into(),
            bic: None,
            end_to_end_id: None,
            instruction_id: None,
            uetr: None,
            currency: "EUR".into(),
            postal_address: PostalAddress::default(),
            remittance: Remittance::default(),
        }
    }
}

macro_rules! payment_api {
    ($model:ident, $tx:ident, $method:ident, $example:literal, $tx_example:literal) => {
        impl $model {
            /// Returns the PHP payment information identifier.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nassert_eq!(", $example, ".id(), \"PMT-001\");\n```")]
            pub fn id(&self) -> &str { &self.payment.id }

            /// Returns the payment method fixed for this PHP payment information type.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nassert_eq!(", $example, ".payment_method(), PaymentMethod::", stringify!($method), ");\n```")]
            pub const fn payment_method(&self) -> PaymentMethod { PaymentMethod::$method }

            /// Checks a method supplied to the PHP-style payment method setter.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nassert!(", $example, ".set_payment_method(PaymentMethod::", stringify!($method), ").is_ok());\n```")]
            pub fn set_payment_method(&mut self, method: PaymentMethod) -> Result<(), SepaError> {
                if method == self.payment_method() { Ok(()) } else { Err(SepaError::InvalidPaymentMethod) }
            }

            /// Returns the requested payment date when explicitly set.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nassert!(", $example, ".due_date().is_none());\n```")]
            pub const fn due_date(&self) -> Option<SepaDate> { self.payment.due_date }

            /// Returns the optional PHP batch booking setting.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nassert!(", $example, ".batch_booking().is_none());\n```")]
            pub const fn batch_booking(&self) -> Option<bool> { self.payment.batch_booking }

            /// Adds PHP transfer information to the payment.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nlet mut payment = ", $example, ";\npayment.add_transfer(", $tx_example, ");\nassert_eq!(payment.transfers().len(), 1);\n# Ok::<(), SepaError>(())\n```")]
            pub fn add_transfer(&mut self, transfer: $tx) { self.transfers.push(transfer); }

            /// Returns the transfers in insertion order.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nassert!(", $example, ".transfers().is_empty());\n```")]
            pub fn transfers(&self) -> &[$tx] { &self.transfers }

            with_optional!($example;
                /// Sets the originating agent BIC on PHP payment information.
                with_bic => payment.bic: impl Into<String> = "\"TESTBEB0XXX\"",
                /// Sets the requested execution or collection date.
                with_due_date => payment.due_date: SepaDate = "SepaDate::from_ymd(2026, 6, 20)?",
                /// Sets the PHP payment date formatting pattern.
                with_due_date_format => payment.due_date_format: impl Into<String> = "\"Y-m-d\"",
                /// Sets the optional PHP batch booking flag.
                with_batch_booking => payment.batch_booking: bool = "true",
                /// Sets the PHP instruction priority.
                with_instruction_priority => payment.instruction_priority: InstructionPriority = "InstructionPriority::High",
            );
        }
    };
}

macro_rules! transaction_api {
    ($model:ident, $example:literal) => {
        impl $model {
            /// Returns the explicit PHP transfer end-to-end ID, when set.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nassert!(", $example, ".end_to_end_id().is_none());\n# Ok::<(), SepaError>(())\n```")]
            pub fn end_to_end_id(&self) -> Option<&str> { self.transfer.end_to_end_id.as_deref() }

            /// Returns the PHP transfer amount in exact minor units.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nassert_eq!(", $example, ".amount().cents(), 500);\n# Ok::<(), SepaError>(())\n```")]
            pub const fn amount(&self) -> Amount { self.transfer.amount }

            with_optional!($example;
                /// Sets the counterparty agent BIC.
                with_bic => transfer.bic: impl Into<String> = "\"TESTBEB0\"",
                /// Sets the PHP end-to-end identifier.
                with_end_to_end_id => transfer.end_to_end_id: impl Into<String> = "\"E2E-001\"",
                /// Sets the PHP instruction identifier.
                with_instruction_id => transfer.instruction_id: impl Into<String> = "\"INST-001\"",
                /// Sets the PHP transfer UETR for schemas that allow it.
                with_uetr => transfer.uetr: impl Into<String> = "\"00000000-0000-4000-8000-000000000001\"",
            );
            with_value!($example;
                /// Sets the PHP transaction currency, which defaults to EUR.
                with_currency => transfer.currency: impl Into<String> = "\"EUR\"",
                /// Sets the PHP counterparty postal address.
                with_postal_address => transfer.postal_address: PostalAddress = "PostalAddress::default().with_country(\"BE\")",
                /// Sets the PHP remittance information.
                with_remittance => transfer.remittance: Remittance = "Remittance::default().with_unstructured(\"Invoice 001\")",
            );
        }
    };
}

/// PHP credit transfer payment information and its transactions.
///
/// ```
/// use laravel_rust_sepa_xml_core::CreditTransferPaymentInfo;
/// let _payment = CreditTransferPaymentInfo::new("PMT-001", "Example Corp", "BE00000000000000");
/// ```
///
/// ```compile_fail
/// use laravel_rust_sepa_xml_core::{Amount, CreditTransferPaymentInfo, DirectDebitTransaction, SepaError};
/// # fn example() -> Result<(), SepaError> {
/// let mut payment = CreditTransferPaymentInfo::new("PMT-001", "Example Corp", "BE00000000000000");
/// let collection = DirectDebitTransaction::new(Amount::from_cents(500)?, "Jane Van Placeholder", "BE00000000000001");
/// payment.add_transfer(collection);
/// # Ok(())
/// # }
/// ```
#[derive(Clone)]
pub struct CreditTransferPaymentInfo {
    pub(crate) payment: Payment,
    pub(crate) local_instrument: Option<LocalInstrument>,
    pub(crate) category_purpose: Option<String>,
    pub(crate) origin_party_id: Option<String>,
    pub(crate) origin_party_scheme: Option<String>,
    pub(crate) origin_currency: String,
    pub(crate) transfers: Vec<CreditTransferTransaction>,
}

impl CreditTransferPaymentInfo {
    /// Constructs PHP credit transfer payment information for a debtor.
    ///
    /// ```
    /// use laravel_rust_sepa_xml_core::CreditTransferPaymentInfo;
    /// assert_eq!(CreditTransferPaymentInfo::new("PMT-001", "Example Corp", "BE00000000000000").id(), "PMT-001");
    /// ```
    pub fn new(
        id: impl Into<String>,
        debtor_name: impl Into<String>,
        debtor_iban: impl Into<String>,
    ) -> Self {
        Self {
            payment: Payment::new(id, debtor_name, debtor_iban),
            local_instrument: None,
            category_purpose: None,
            origin_party_id: None,
            origin_party_scheme: None,
            origin_currency: "EUR".into(),
            transfers: Vec::new(),
        }
    }

    with_optional!("CreditTransferPaymentInfo::new(\"PMT-001\", \"Example Corp\", \"BE00000000000000\")";
        /// Sets the PHP payment local instrument selection.
        with_local_instrument => local_instrument: LocalInstrument = "LocalInstrument::Code(LocalInstrumentCode::Core)",
        /// Sets the PHP payment category purpose.
        with_category_purpose => category_purpose: impl Into<String> = "\"SALA\"",
        /// Sets the PHP originating debtor identification.
        with_origin_party_id => origin_party_id: impl Into<String> = "\"ORG-001\"",
        /// Sets the PHP originating debtor identification scheme.
        with_origin_party_scheme => origin_party_scheme: impl Into<String> = "\"BANK\"",
    );
    with_value!("CreditTransferPaymentInfo::new(\"PMT-001\", \"Example Corp\", \"BE00000000000000\")";
        /// Sets the PHP originating account currency. An empty value omits the element.
        with_origin_currency => origin_currency: impl Into<String> = "\"EUR\"",
    );
}

payment_api!(
    CreditTransferPaymentInfo,
    CreditTransferTransaction,
    Trf,
    "CreditTransferPaymentInfo::new(\"PMT-001\", \"Example Corp\", \"BE00000000000000\")",
    "CreditTransferTransaction::new(Amount::from_cents(500)?, \"Jane Van Placeholder\", \"BE00000000000001\")"
);

/// PHP credit transfer transaction information.
///
/// ```
/// use laravel_rust_sepa_xml_core::{Amount, CreditTransferTransaction};
/// let _transfer = CreditTransferTransaction::new(Amount::from_cents(500)?, "Jane Van Placeholder", "BE00000000000001");
/// # Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())
/// ```
#[derive(Clone)]
pub struct CreditTransferTransaction {
    pub(crate) transfer: Transaction,
    pub(crate) service_level: Option<ServiceLevel>,
    pub(crate) local_instrument: Option<LocalInstrument>,
    pub(crate) category_purpose: Option<String>,
    pub(crate) purpose: Option<String>,
}

impl CreditTransferTransaction {
    /// Constructs PHP credit transfer information for a creditor and a positive amount.
    ///
    /// ```
    /// use laravel_rust_sepa_xml_core::{Amount, CreditTransferTransaction};
    /// let transfer = CreditTransferTransaction::new(Amount::from_cents(500)?, "Jane Van Placeholder", "BE00000000000001");
    /// assert_eq!(transfer.amount().cents(), 500);
    /// # Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())
    /// ```
    pub fn new(amount: Amount, creditor_name: impl Into<String>, creditor_iban: impl Into<String>) -> Self {
        Self {
            transfer: Transaction::new(amount, creditor_name, creditor_iban),
            service_level: None,
            local_instrument: None,
            category_purpose: None,
            purpose: None,
        }
    }

    with_optional!("CreditTransferTransaction::new(Amount::from_cents(500)?, \"Jane Van Placeholder\", \"BE00000000000001\")";
        /// Sets the PHP transaction-level service code.
        with_service_level => service_level: ServiceLevel = "ServiceLevel::Sepa",
        /// Sets the PHP transaction-level local instrument.
        with_local_instrument => local_instrument: LocalInstrument = "LocalInstrument::Code(LocalInstrumentCode::Core)",
        /// Sets the PHP transaction-level category purpose.
        with_category_purpose => category_purpose: impl Into<String> = "\"SALA\"",
        /// Sets the PHP transaction purpose code.
        with_purpose => purpose: impl Into<String> = "\"SALA\"",
    );
}

transaction_api!(
    CreditTransferTransaction,
    "CreditTransferTransaction::new(Amount::from_cents(500)?, \"Jane Van Placeholder\", \"BE00000000000001\")"
);

/// PHP direct debit payment information and its collections.
///
/// ```
/// use laravel_rust_sepa_xml_core::{DirectDebitPaymentInfo, SequenceType};
/// let _payment = DirectDebitPaymentInfo::new("PMT-001", "Example Corp", "BE00000000000000")
///     .with_sequence_type(SequenceType::Ooff).with_creditor_id("BE00ZZZ0000000001");
/// ```
#[derive(Clone)]
pub struct DirectDebitPaymentInfo {
    pub(crate) payment: Payment,
    pub(crate) local_instrument: LocalInstrumentCode,
    pub(crate) sequence_type: Option<SequenceType>,
    pub(crate) creditor_id: Option<String>,
    pub(crate) postal_address: PostalAddress,
    pub(crate) transfers: Vec<DirectDebitTransaction>,
}

impl DirectDebitPaymentInfo {
    /// Constructs PHP direct debit payment information for a creditor.
    ///
    /// ```
    /// use laravel_rust_sepa_xml_core::DirectDebitPaymentInfo;
    /// assert_eq!(DirectDebitPaymentInfo::new("PMT-001", "Example Corp", "BE00000000000000").id(), "PMT-001");
    /// ```
    pub fn new(
        id: impl Into<String>,
        creditor_name: impl Into<String>,
        creditor_iban: impl Into<String>,
    ) -> Self {
        Self {
            payment: Payment::new(id, creditor_name, creditor_iban),
            local_instrument: LocalInstrumentCode::Core,
            sequence_type: None,
            creditor_id: None,
            postal_address: PostalAddress::default(),
            transfers: Vec::new(),
        }
    }

    with_optional!("DirectDebitPaymentInfo::new(\"PMT-001\", \"Example Corp\", \"BE00000000000000\")";
        /// Sets the PHP direct debit sequence type.
        with_sequence_type => sequence_type: SequenceType = "SequenceType::Ooff",
        /// Sets the PHP creditor scheme identifier.
        with_creditor_id => creditor_id: impl Into<String> = "\"BE00ZZZ0000000001\"",
    );
    with_value!("DirectDebitPaymentInfo::new(\"PMT-001\", \"Example Corp\", \"BE00000000000000\")";
        /// Sets the PHP direct debit local instrument code, which defaults to CORE.
        with_local_instrument => local_instrument: LocalInstrumentCode = "LocalInstrumentCode::B2b",
        /// Sets the originating creditor address. The writer uppercases its country code.
        with_postal_address => postal_address: PostalAddress = "PostalAddress::default().with_country(\"be\")",
    );
}

payment_api!(
    DirectDebitPaymentInfo,
    DirectDebitTransaction,
    Dd,
    "DirectDebitPaymentInfo::new(\"PMT-001\", \"Example Corp\", \"BE00000000000000\")",
    "DirectDebitTransaction::new(Amount::from_cents(500)?, \"Jane Van Placeholder\", \"BE00000000000001\")"
);

/// PHP direct debit transfer and its mandate information.
///
/// ```
/// use laravel_rust_sepa_xml_core::{Amount, DirectDebitTransaction, SepaDate};
/// let _transfer = DirectDebitTransaction::new(Amount::from_cents(500)?, "Jane Van Placeholder", "BE00000000000001")
///     .with_mandate_id("MDT-001").with_mandate_sign_date(SepaDate::parse_iso("2026-01-15")?);
/// # Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())
/// ```
#[derive(Clone)]
pub struct DirectDebitTransaction {
    pub(crate) transfer: Transaction,
    pub(crate) mandate_id: Option<String>,
    pub(crate) mandate_sign_date: Option<SepaDate>,
    pub(crate) amendment: MandateAmendment,
    pub(crate) ultimate_debtor: Option<String>,
    pub(crate) final_collection_date: Option<SepaDate>,
}

impl DirectDebitTransaction {
    /// Constructs PHP direct debit transaction information for a debtor.
    ///
    /// ```
    /// use laravel_rust_sepa_xml_core::{Amount, DirectDebitTransaction};
    /// assert_eq!(DirectDebitTransaction::new(Amount::from_cents(500)?, "Jane Van Placeholder", "BE00000000000001").amount().cents(), 500);
    /// # Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())
    /// ```
    pub fn new(amount: Amount, debtor_name: impl Into<String>, debtor_iban: impl Into<String>) -> Self {
        Self {
            transfer: Transaction::new(amount, debtor_name, debtor_iban),
            mandate_id: None,
            mandate_sign_date: None,
            amendment: MandateAmendment::default(),
            ultimate_debtor: None,
            final_collection_date: None,
        }
    }

    /// Returns the PHP final collection date metadata.
    ///
    /// ```
    /// use laravel_rust_sepa_xml_core::{Amount, DirectDebitTransaction};
    /// assert!(DirectDebitTransaction::new(Amount::from_cents(500)?, "Jane Van Placeholder", "BE00000000000001").final_collection_date().is_none());
    /// # Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())
    /// ```
    pub const fn final_collection_date(&self) -> Option<SepaDate> {
        self.final_collection_date
    }

    with_optional!("DirectDebitTransaction::new(Amount::from_cents(500)?, \"Jane Van Placeholder\", \"BE00000000000001\")";
        /// Sets the PHP mandate identifier.
        with_mandate_id => mandate_id: impl Into<String> = "\"MDT-001\"",
        /// Sets the PHP mandate signature date.
        with_mandate_sign_date => mandate_sign_date: SepaDate = "SepaDate::from_ymd(2026, 1, 15)?",
        /// Sets the PHP ultimate debtor name.
        with_ultimate_debtor => ultimate_debtor: impl Into<String> = "\"Placeholder Holdings\"",
        /// Sets the PHP final collection date metadata.
        with_final_collection_date => final_collection_date: SepaDate = "SepaDate::from_ymd(2026, 6, 25)?",
    );
    with_value!("DirectDebitTransaction::new(Amount::from_cents(500)?, \"Jane Van Placeholder\", \"BE00000000000001\")";
        /// Sets the PHP mandate amendment information.
        with_amendment => amendment: MandateAmendment = "MandateAmendment::default().with_amended_debtor_account(true)",
    );
}

transaction_api!(
    DirectDebitTransaction,
    "DirectDebitTransaction::new(Amount::from_cents(500)?, \"Jane Van Placeholder\", \"BE00000000000001\")"
);

#[derive(Clone)]
pub(crate) struct FileOptions {
    pub header: GroupHeader,
    pub format: MessageFormat,
    pub schema_location: bool,
    pub bank_profile: BankProfileOptions,
    pub limits: Limits,
    pub sanitizer: Sanitizer,
}

impl FileOptions {
    fn new(header: GroupHeader, format: MessageFormat) -> Self {
        Self {
            header,
            format,
            schema_location: true,
            bank_profile: BankProfileOptions::default(),
            limits: Limits::default(),
            sanitizer: Sanitizer::default(),
        }
    }
}

macro_rules! file_type {
    ($(#[$attr:meta])* $name:ident, $payment:ident, $default:ident, $render:ident, $example:literal, $payment_example:literal) => {
        $(#[$attr])*
        #[derive(Clone)]
        pub struct $name {
            pub(crate) options: FileOptions,
            pub(crate) payments: Vec<$payment>,
            pub(crate) transaction_count: usize,
        }

        impl fmt::Debug for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.debug_struct(stringify!($name))
                    .field("format", &self.options.format)
                    .field("payment_blocks", &self.payments.len())
                    .finish_non_exhaustive()
            }
        }

        impl $name {
            /// Creates an empty PHP-style transfer file with the default format.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nassert!(", $example, ".payments().is_empty());\n```")]
            pub fn new(header: GroupHeader) -> Self {
                Self {
                    options: FileOptions::new(header, MessageFormat::$default()),
                    payments: Vec::new(),
                    transaction_count: 0,
                }
            }

            /// Returns the selected ISO 20022 format.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nassert!(", $example, ".format().is_supported());\n```")]
            pub fn format(&self) -> &MessageFormat { &self.options.format }

            /// Returns the PHP group header.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nassert!(!", $example, ".group_header().is_test());\n```")]
            pub fn group_header(&self) -> &GroupHeader { &self.options.header }

            /// Adds PHP payment information to the document.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nlet mut file = ", $example, ";\nfile.add_payment_info(", $payment_example, ")?;\nassert_eq!(file.payments().len(), 1);\n# Ok::<(), SepaError>(())\n```")]
            pub fn add_payment_info(&mut self, payment: $payment) -> Result<(), SepaError> {
                crate::limits::check_limit(
                    self.payments.len().saturating_add(1),
                    "max_payment_blocks",
                    self.options.limits.max_payment_blocks(),
                )?;
                let total_txs = self.transaction_count.saturating_add(payment.transfers.len());
                crate::limits::check_limit(
                    total_txs,
                    "max_transactions",
                    self.options.limits.max_transactions(),
                )?;
                self.payments.push(payment);
                self.transaction_count = total_txs;
                Ok(())
            }

            /// Returns the payment blocks in insertion order.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nassert!(", $example, ".payments().is_empty());\n```")]
            pub fn payments(&self) -> &[$payment] { &self.payments }

            /// Checks PHP-style transfer file configuration and output limits.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nassert_eq!(", $example, ".validate(), Err(SepaError::EmptyTransferFile));\n```")]
            pub fn validate(&self) -> Result<(), SepaError> {
                crate::xml::$render(self, false, false).map(|_| ())
            }

            /// Renders the document as UTF-8 XML, corresponding to PHP XML output.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nassert!(", $example, ".as_xml().is_err());\n```")]
            pub fn as_xml(&self) -> Result<String, SepaError> { crate::xml::$render(self, true, false) }

            pub(crate) fn as_validated_xml(&self) -> Result<String, SepaError> {
                crate::xml::$render(self, true, true)
            }

            /// Checks the rendered document against built-in rules corresponding to PHP XSD validation.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nassert!(", $example, ".validate_schema(ValidationMode::Iso20022).is_err());\n```")]
            pub fn validate_schema(&self, mode: ValidationMode) -> Result<SchemaValidationResult, SepaError> {
                crate::schema::validate_xml_with_limits(&self.as_xml()?, mode, self.options.limits)
            }

            with_value!($example;
                /// Selects the PHP transfer file message format.
                with_format => options.format: MessageFormat = "MessageFormat::default_credit_transfer()",
                /// Controls the PHP schema location attribute.
                with_schema_location => options.schema_location: bool = "false",
                /// Applies PHP bank-profile flags.
                with_bank_profile => options.bank_profile: BankProfileOptions = "BankProfileOptions::default()",
                /// Sets resource limits for rendering and validation.
                with_limits => options.limits: Limits = "Limits::default()",
                /// Sets or resets the per-file PHP-style text sanitiser.
                with_sanitizer => options.sanitizer: Sanitizer = "Sanitizer::default_sepa()",
            );
        }
    };
}

file_type!(
    /// Credit transfer document corresponding to PHP's credit transfer file.
    ///
    /// ```
    /// use laravel_rust_sepa_xml_core::{CreditTransferFile, GroupHeader};
    /// let _file = CreditTransferFile::new(GroupHeader::new("MSG-001", "Example Corp"));
    /// ```
    CreditTransferFile,
    CreditTransferPaymentInfo,
    default_credit_transfer,
    render_credit_transfer,
    "CreditTransferFile::new(GroupHeader::new(\"MSG-001\", \"Example Corp\"))",
    "CreditTransferPaymentInfo::new(\"PMT-001\", \"Example Corp\", \"BE00000000000000\")"
);
file_type!(
    /// Direct debit document corresponding to PHP's direct debit transfer file.
    ///
    /// ```
    /// use laravel_rust_sepa_xml_core::{DirectDebitFile, GroupHeader};
    /// let _file = DirectDebitFile::new(GroupHeader::new("MSG-001", "Example Corp"));
    /// ```
    DirectDebitFile,
    DirectDebitPaymentInfo,
    default_direct_debit,
    render_direct_debit,
    "DirectDebitFile::new(GroupHeader::new(\"MSG-001\", \"Example Corp\"))",
    "DirectDebitPaymentInfo::new(\"PMT-001\", \"Example Corp\", \"BE00000000000000\")"
);

macro_rules! redacted_debug {
    ($($model:ident),+ $(,)?) => {
        $(impl fmt::Debug for $model {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.debug_struct(stringify!($model)).finish_non_exhaustive()
            }
        })+
    };
}

redacted_debug!(
    LocalInstrument,
    PostalAddress,
    Remittance,
    MandateAmendment,
    GroupHeader,
    CreditTransferPaymentInfo,
    CreditTransferTransaction,
    DirectDebitPaymentInfo,
    DirectDebitTransaction,
);
