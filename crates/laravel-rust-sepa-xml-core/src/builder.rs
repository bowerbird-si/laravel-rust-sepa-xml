use std::{collections::HashMap, fmt};

use crate::{
    BankProfileOptions, CreditTransferFile, CreditTransferPaymentInfo, CreditTransferTransaction,
    DirectDebitFile, DirectDebitPaymentInfo, DirectDebitTransaction, GroupHeader, Limits, MessageFormat,
    Sanitizer, SchemaValidationResult, SepaDate, SepaError, ValidationMode, limits::check_limit,
};

fn decimal_digits(mut value: usize) -> usize {
    let mut digits = 1;
    while value >= 10 {
        value /= 10;
        digits += 1;
    }
    digits
}

macro_rules! convenience {
    ($(#[$docs:meta])* $name:ident, $file:ident, $payment:ident, $transfer:ident,
        $default:ident, $today_offset:expr, $batch:expr, $example:literal, $payment_example:literal, $transfer_example:literal
    ) => {
        $(#[$docs])*
        #[derive(Clone)]
        pub struct $name {
            file: $file,
            names: HashMap<String, usize>,
            transaction_count: usize,
            today: SepaDate,
            cached_xml: Option<String>,
        }

        impl fmt::Debug for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.debug_struct(stringify!($name))
                    .field("file", &self.file)
                    .field("finalized", &self.cached_xml.is_some())
                    .finish_non_exhaustive()
            }
        }

        impl $name {
            /// Constructs the PHP-style facade with the default format.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nlet _builder = ", $example, ";\n```")]
            pub fn new(message_id: impl Into<String>, party_name: impl Into<String>) -> Self {
                Self::from_empty_file($file::new(GroupHeader::new(message_id, party_name)))
            }

            /// Creates an empty payment builder with application defaults.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nlet builder = ", stringify!($name), "::with_settings(GroupHeader::new(\"MSG-001\", \"Example Corp\"), MessageFormat::", stringify!($default), "(), BankProfileOptions::default(), Limits::default(), Sanitizer::default());\nassert!(builder.file().payments().is_empty());\n```")]
            pub fn with_settings(header: GroupHeader, format: MessageFormat, profile: BankProfileOptions, limits: Limits, sanitizer: Sanitizer) -> Self {
                Self::from_empty_file($file::new(header).with_format(format).with_bank_profile(profile).with_limits(limits).with_sanitizer(sanitizer))
            }

            fn from_empty_file(file: $file) -> Self {
                Self {
                    file,
                    names: HashMap::new(),
                    transaction_count: 0,
                    today: SepaDate::today_utc(),
                    cached_xml: None,
                }
            }

            /// Sets the date used for subsequently inserted payment blocks with no due date.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\n", $example, ".set_today(SepaDate::parse_iso(\"2026-06-15\")?)?;\n# Ok::<(), SepaError>(())\n```")]
            pub fn set_today(&mut self, today: SepaDate) -> Result<(), SepaError> {
                self.ensure_open()?;
                self.today = today;
                Ok(())
            }

            /// Replaces the PHP group header before finalization.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\n", $example, ".set_group_header(GroupHeader::new(\"MSG-002\", \"Example Corp\"))?;\n# Ok::<(), SepaError>(())\n```")]
            pub fn set_group_header(&mut self, header: GroupHeader) -> Result<(), SepaError> {
                self.ensure_open()?;
                self.file.options.header = header;
                Ok(())
            }

            /// Returns the group header and payment blocks through the underlying file.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nassert!(", $example, ".file().payments().is_empty());\n```")]
            pub const fn file(&self) -> &$file { &self.file }

            /// Sets the PHP transfer file message format before finalization.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\n", $example, ".set_format(MessageFormat::", stringify!($default), "())?;\n# Ok::<(), SepaError>(())\n```")]
            pub fn set_format(&mut self, format: MessageFormat) -> Result<(), SepaError> {
                self.ensure_open()?;
                self.file.options.format = format;
                Ok(())
            }

            /// Toggles the PHP schema location attribute before finalization.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\n", $example, ".set_schema_location(false)?;\n# Ok::<(), SepaError>(())\n```")]
            pub fn set_schema_location(&mut self, enabled: bool) -> Result<(), SepaError> {
                self.ensure_open()?;
                self.file.options.schema_location = enabled;
                Ok(())
            }

            /// Sets PHP bank-profile options before finalization.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\n", $example, ".set_bank_profile(BankProfileOptions::default())?;\n# Ok::<(), SepaError>(())\n```")]
            pub fn set_bank_profile(&mut self, profile: BankProfileOptions) -> Result<(), SepaError> {
                self.ensure_open()?;
                self.file.options.bank_profile = profile;
                Ok(())
            }

            /// Sets or resets the PHP-style text sanitiser before finalization.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\n", $example, ".set_sanitizer(Sanitizer::disabled())?;\n# Ok::<(), SepaError>(())\n```")]
            pub fn set_sanitizer(&mut self, sanitizer: Sanitizer) -> Result<(), SepaError> {
                self.ensure_open()?;
                self.file.options.sanitizer = sanitizer;
                Ok(())
            }

            /// Sets resource limits before finalization.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\n", $example, ".set_limits(Limits::default())?;\n# Ok::<(), SepaError>(())\n```")]
            pub fn set_limits(&mut self, limits: Limits) -> Result<(), SepaError> {
                self.ensure_open()?;
                check_limit(self.names.len(), "max_payment_blocks", limits.max_payment_blocks())?;
                check_limit(self.transaction_count, "max_transactions", limits.max_transactions())?;
                self.file.options.limits = limits;
                Ok(())
            }

            /// Adds PHP-style named payment information and applies facade defaults.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nlet mut builder = ", $example, ";\nbuilder.add_payment_info(\"batch\", ", $payment_example, ")?;\n# Ok::<(), SepaError>(())\n```")]
            pub fn add_payment_info(&mut self, name: impl Into<String>, mut payment: $payment) -> Result<(), SepaError> {
                self.ensure_open()?;
                let name = name.into();
                let limits = self.file.options.limits;
                check_limit(name.len(), "max_string_bytes", limits.max_string_bytes())?;
                if self.names.contains_key(&name) { return Err(SepaError::DuplicatePaymentBlock); }
                check_limit(
                    self.file.payments.len().saturating_add(1),
                    "max_payment_blocks",
                    limits.max_payment_blocks(),
                )?;
                let count = self.transaction_count.saturating_add(payment.transfers.len());
                check_limit(count, "max_transactions", limits.max_transactions())?;
                check_limit(payment.payment.id.len(), "max_string_bytes", limits.max_string_bytes())?;
                for (index, tx) in payment.transfers.iter().enumerate() {
                    if tx.transfer.end_to_end_id.is_none() {
                        let generated_len = payment.payment.id.len().saturating_add(decimal_digits(index));
                        check_limit(generated_len, "max_string_bytes", limits.max_string_bytes())?;
                    }
                }
                if payment.payment.due_date.is_none() {
                    payment.payment.due_date = Some(self.today.add_days($today_offset)?);
                }
                payment.payment.batch_booking = payment.payment.batch_booking.or($batch);
                for (index, tx) in payment.transfers.iter_mut().enumerate() {
                    tx.transfer.end_to_end_id.get_or_insert_with(|| format!("{}{index}", payment.payment.id));
                }
                let index = self.file.payments.len();
                self.file.add_payment_info(payment)?;
                self.names.insert(name, index);
                self.transaction_count = count;
                Ok(())
            }

            /// Looks up payment information by its PHP facade name.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nassert!(", $example, ".payment_info(\"batch\").is_none());\n```")]
            pub fn payment_info(&self, name: &str) -> Option<&$payment> {
                self.names.get(name).and_then(|index| self.file.payments.get(*index))
            }

            /// Adds PHP-style transfer information to a named block.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nlet mut builder = ", $example, ";\nbuilder.add_payment_info(\"batch\", ", $payment_example, ")?;\nbuilder.add_transfer(\"batch\", ", $transfer_example, ")?;\n# Ok::<(), SepaError>(())\n```")]
            pub fn add_transfer(&mut self, name: &str, mut transfer: $transfer) -> Result<(), SepaError> {
                self.ensure_open()?;
                let limits = self.file.options.limits;
                check_limit(name.len(), "max_string_bytes", limits.max_string_bytes())?;
                let payment = self.names.get(name).and_then(|index| self.file.payments.get_mut(*index))
                    .ok_or(SepaError::UnknownPaymentBlock)?;
                let count = self.transaction_count.saturating_add(1);
                check_limit(count, "max_transactions", limits.max_transactions())?;
                if transfer.transfer.end_to_end_id.is_none() {
                    let generated_len = payment.id().len().saturating_add(decimal_digits(payment.transfers.len()));
                    check_limit(generated_len, "max_string_bytes", limits.max_string_bytes())?;
                    transfer.transfer.end_to_end_id = Some(format!("{}{}", payment.id(), payment.transfers.len()));
                }
                payment.add_transfer(transfer);
                self.transaction_count = count;
                Ok(())
            }

            /// Checks the entire document without freezing the PHP-style builder.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nassert_eq!(", $example, ".validate(), Err(SepaError::EmptyTransferFile));\n```")]
            pub fn validate(&self) -> Result<(), SepaError> {
                if self.cached_xml.is_some() { return Ok(()); }
                self.file.validate()
            }

            /// Validates XML using the selected rules without finalizing the builder.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nassert!(", $example, ".validate_schema(ValidationMode::Iso20022).is_err());\n```")]
            pub fn validate_schema(&self, mode: ValidationMode) -> Result<SchemaValidationResult, SepaError> {
                match &self.cached_xml {
                    Some(xml) => crate::schema::validate_xml_with_limits(xml, mode, self.file.options.limits),
                    None => self.file.validate_schema(mode),
                }
            }

            /// Renders and caches XML atomically, corresponding to the PHP facade's XML output.
            ///
            /// Validates structural and ISO 20022 schema rules before caching so a failing document
            /// leaves the builder open for repair.
            #[doc = concat!("\n```\nuse laravel_rust_sepa_xml_core::*;\nassert!(", $example, ".as_xml().is_err());\n```")]
            pub fn as_xml(&mut self) -> Result<&str, SepaError> {
                if self.cached_xml.is_none() {
                    let rendered = self.file.as_xml()?;
                    let report = crate::schema::validate_rendered_document(
                        &rendered,
                        self.file.options.limits,
                        self.file.options.bank_profile.omit_agent_if_bic_missing,
                    )?;
                    if !report.valid {
                        return Err(SepaError::SchemaIncompatibility {
                            rule: "schema_validation",
                            payment_index: None,
                            transaction_index: None,
                        });
                    }
                    self.cached_xml = Some(rendered);
                }
                Ok(self.cached_xml.as_deref().unwrap_or_default())
            }

            fn ensure_open(&self) -> Result<(), SepaError> {
                if self.cached_xml.is_some() { Err(SepaError::AlreadyFinalized) } else { Ok(()) }
            }
        }
    };
}

convenience!(
    /// Single-shot credit transfer builder corresponding to the PHP credit transfer facade.
    ///
    /// ```
    /// use laravel_rust_sepa_xml_core::CreditTransferBuilder;
    /// let _builder = CreditTransferBuilder::new("MSG-001", "Example Corp");
    /// ```
    CreditTransferBuilder,
    CreditTransferFile,
    CreditTransferPaymentInfo,
    CreditTransferTransaction,
    default_credit_transfer,
    0,
    Some(false),
    "CreditTransferBuilder::new(\"MSG-001\", \"Example Corp\")",
    "CreditTransferPaymentInfo::new(\"PMT-001\", \"Example Corp\", \"BE00000000000000\")",
    "CreditTransferTransaction::new(Amount::from_cents(500)?, \"Jane Van Placeholder\", \"BE00000000000001\")"
);

convenience!(
    /// Single-shot direct debit builder corresponding to the PHP direct debit facade.
    ///
    /// ```
    /// use laravel_rust_sepa_xml_core::DirectDebitBuilder;
    /// let _builder = DirectDebitBuilder::new("MSG-001", "Example Corp");
    /// ```
    DirectDebitBuilder,
    DirectDebitFile,
    DirectDebitPaymentInfo,
    DirectDebitTransaction,
    default_direct_debit,
    5,
    None,
    "DirectDebitBuilder::new(\"MSG-001\", \"Example Corp\")",
    "DirectDebitPaymentInfo::new(\"PMT-001\", \"Example Corp\", \"BE00000000000000\")",
    "DirectDebitTransaction::new(Amount::from_cents(500)?, \"Jane Van Placeholder\", \"BE00000000000001\")"
);
