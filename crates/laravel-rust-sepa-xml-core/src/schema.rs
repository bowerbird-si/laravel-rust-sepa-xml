mod parser;

use crate::{
    CreditTransferFile, DirectDebitFile, Limits, MAX_CENTS, MIN_CENTS, MessageFormat, SchemaValidationError,
    SchemaValidationResult, SepaDate, SepaDateTime, SepaError, ValidationMode,
    limits::check_limit,
    sanitize::basic_latin,
    xml::{NAMESPACE, XSI},
};
use parser::Node;

const MAX_ERRORS: usize = 64;
const SCALE: u128 = 100_000;
const CENTS_TO_SCALE: u128 = SCALE / 100;
const MIN_STRICT_SCALED: u128 = (MIN_CENTS as u128) * CENTS_TO_SCALE;
const MAX_STRICT_SCALED: u128 = (MAX_CENTS as u128) * CENTS_TO_SCALE;

/// Checks a supported SEPA document using built-in rules corresponding to PHP XSD validation.
///
/// ```
/// use laravel_rust_sepa_xml_core::{validate_xml, ValidationMode};
/// let xml = r#"<Document xmlns="urn:iso:std:iso:20022:tech:xsd:pain.001.001.09"/>"#;
/// assert!(!validate_xml(xml, ValidationMode::Iso20022)?.valid);
/// # Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())
/// ```
pub fn validate_xml(xml: &str, mode: ValidationMode) -> Result<SchemaValidationResult, SepaError> {
    validate_xml_with_limits(xml, mode, Limits::default())
}

/// Renders and validates credit transfer XML, corresponding to PHP credit transfer XSD validation.
///
/// ```
/// use laravel_rust_sepa_xml_core::{validate_credit_transfer, CreditTransferFile, GroupHeader, ValidationMode};
/// let file = CreditTransferFile::new(GroupHeader::new("MSG-001", "Example Corp"));
/// assert!(validate_credit_transfer(&file, ValidationMode::Iso20022).is_err());
/// ```
pub fn validate_credit_transfer(
    file: &CreditTransferFile,
    mode: ValidationMode,
) -> Result<SchemaValidationResult, SepaError> {
    file.validate_schema(mode)
}

/// Renders and validates direct debit XML, corresponding to PHP direct debit XSD validation.
///
/// ```
/// use laravel_rust_sepa_xml_core::{validate_direct_debit, DirectDebitFile, GroupHeader, ValidationMode};
/// let file = DirectDebitFile::new(GroupHeader::new("MSG-001", "Example Corp"));
/// assert!(validate_direct_debit(&file, ValidationMode::Iso20022).is_err());
/// ```
pub fn validate_direct_debit(
    file: &DirectDebitFile,
    mode: ValidationMode,
) -> Result<SchemaValidationResult, SepaError> {
    file.validate_schema(mode)
}

/// Checks a supported SEPA document using built-in rules and custom resource limits,
/// corresponding to PHP XSD validation with bounded parser memory.
///
/// ```
/// use laravel_rust_sepa_xml_core::{Limits, ValidationMode, validate_xml_with_limits};
/// let xml = r#"<Document xmlns="urn:iso:std:iso:20022:tech:xsd:pain.001.001.09"/>"#;
/// let limits = Limits::default().with_max_xml_bytes(4096);
/// assert!(!validate_xml_with_limits(xml, ValidationMode::Iso20022, limits)?.valid);
/// # Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())
/// ```
pub fn validate_xml_with_limits(
    xml: &str,
    mode: ValidationMode,
    limits: Limits,
) -> Result<SchemaValidationResult, SepaError> {
    validate_xml_internal(xml, mode, limits, false)
}

pub(crate) fn check_emitted_leaf(
    tag: &str,
    value: &str,
    attrs: &[(&str, &str)],
    format: &MessageFormat,
) -> bool {
    let variant_one = format.variant() == 1;
    match tag {
        "IBAN" => iban(value),
        "BIC" => bic(value, false),
        "BICFI" => bic(value, true),
        "UETR" => uetr(value),
        "Ccy" => uppercase(value, 3) && (variant_one || value == "EUR"),
        "Ctry" => uppercase(value, 2),
        "CreDtTm" => date_time(value),
        "Dt" | "ReqdExctnDt" | "ReqdColltnDt" | "DtOfSgntr" => date(value),
        "InstdAmt" => {
            attrs.len() == 1
                && attrs[0].0 == "Ccy"
                && uppercase(attrs[0].1, 3)
                && (variant_one || attrs[0].1 == "EUR")
        }
        "MsgId" | "PmtInfId" | "InstrId" | "EndToEndId" | "Ref" | "Issr" | "Id" => {
            variant_one || value.chars().all(basic_latin)
        }
        "MndtId" | "OrgnlMndtId" => variant_one || (value.chars().all(basic_latin) && !value.contains(' ')),
        _ => true,
    }
}

pub(crate) fn check_creditor_identifier(value: &str, format: &MessageFormat) -> bool {
    format.variant() == 1 || creditor_identifier(value)
}

fn validate_xml_internal(
    xml: &str,
    mode: ValidationMode,
    limits: Limits,
    allow_omitted_agents: bool,
) -> Result<SchemaValidationResult, SepaError> {
    let root = parser::parse(xml, limits.max_xml_bytes())?;
    if root.name != "Document" {
        return Err(SepaError::InvalidSchema {
            reason: "document_root",
        });
    }
    let name = root
        .attr("xmlns")
        .and_then(|ns| ns.strip_prefix(NAMESPACE))
        .ok_or(SepaError::InvalidSchema {
            reason: "document_namespace",
        })?;
    let format = MessageFormat::parse(name).map_err(|_| SepaError::UnsupportedMessageFormat)?;
    if format.canonical_name() != Some(name) {
        return Err(SepaError::UnsupportedMessageFormat);
    }
    let mut validator = Validator {
        format,
        mode,
        allow_omitted_agents,
        sdd_scheme: None,
        errors: Vec::new(),
    };
    let initiation = if validator.format.is_credit_transfer() {
        "CstmrCdtTrfInitn"
    } else {
        "CstmrDrctDbtInitn"
    };
    let path = "/Document";
    let root_attrs_ok = root
        .attrs
        .iter()
        .all(|(name, _)| matches!(*name, "xmlns" | "xmlns:xsi" | "xsi:schemaLocation"))
        && root.attr("xmlns:xsi").is_none_or(|value| value == XSI)
        && (root.attr("xsi:schemaLocation").is_none() || root.attr("xmlns:xsi") == Some(XSI));
    if !root_attrs_ok {
        validator.error(
            path,
            "attributes",
            "Unexpected document attributes or namespace declaration",
        );
    }
    if root.children.len() != 1
        || root.children[0].name != initiation
        || !root.text.chars().all(parser::whitespace)
    {
        validator.error(path, "sequence", "Expected one initiation element");
    } else {
        let path = format!("{path}/{initiation}");
        let node = &root.children[0];
        let tx_name = if validator.format.is_credit_transfer() {
            "CdtTrfTxInf"
        } else {
            "DrctDbtTxInf"
        };
        let mut payments = 0usize;
        let mut transactions = 0usize;
        for payment in node.children.iter().filter(|child| child.name == "PmtInf") {
            payments += 1;
            transactions = transactions.saturating_add(
                payment
                    .children
                    .iter()
                    .filter(|child| child.name == tx_name)
                    .count(),
            );
            check_limit(payments, "max_payment_blocks", limits.max_payment_blocks())?;
            check_limit(transactions, "max_transactions", limits.max_transactions())?;
        }
        validator.check(node, &path, Kind::Initiation);
        validator.aggregates(node, &path, tx_name);
    }
    Ok(SchemaValidationResult {
        valid: validator.errors.is_empty(),
        errors: validator.errors,
    })
}

#[derive(Clone, Copy)]
enum Kind {
    Initiation,
    Header,
    Payment,
    PaymentType { transaction: bool },
    Party,
    PartyId,
    GroupId,
    GroupOrganisation,
    GroupOther,
    Organisation,
    GenericId,
    CreditorScheme,
    CreditorId,
    CreditorOther,
    ChoiceCode,
    ChoiceProprietary,
    SepaProprietary,
    ServiceLevel,
    LocalInstrument,
    Code,
    CodeWrapper,
    Execution,
    Postal,
    Account { original: bool, currency: bool },
    AccountId { original: bool },
    Agent { other: bool, smnda: bool },
    Institution { other: bool, smnda: bool },
    OtherIdentifier(&'static str),
    Transfer,
    TransferId,
    AmountWrapper,
    Amount,
    DirectDebit,
    Mandate,
    Amendment,
    Remittance,
    Structured,
    Reference,
    ReferenceType,
    ReferenceCode,
    Fixed(&'static str),
    Name,
    Identifier { no_spaces: bool },
    CreditorIdentifier,
    Text(usize),
    Count,
    Sum,
    Bool,
    Priority,
    Sequence,
    Date,
    DateTime,
    Country,
    Currency,
    Iban,
    Bic,
    Uetr,
}

use Kind::*;

#[derive(Clone, Copy)]
struct Slot {
    tag: &'static str,
    kind: Kind,
    min: usize,
    max: usize,
}

const fn one(tag: &'static str, kind: Kind) -> Slot {
    Slot {
        tag,
        kind,
        min: 1,
        max: 1,
    }
}
const fn optional(tag: &'static str, kind: Kind) -> Slot {
    Slot {
        tag,
        kind,
        min: 0,
        max: 1,
    }
}
const fn many(tag: &'static str, kind: Kind, min: usize, max: usize) -> Slot {
    Slot { tag, kind, min, max }
}

struct Validator {
    format: MessageFormat,
    mode: ValidationMode,
    allow_omitted_agents: bool,
    sdd_scheme: Option<&'static str>,
    errors: Vec<SchemaValidationError>,
}

const ID: Kind = Identifier { no_spaces: false };
const MANDATE_ID: Kind = Identifier { no_spaces: true };

impl Validator {
    fn error(&mut self, path: &str, rule: &'static str, message: &'static str) {
        if self.errors.len() < MAX_ERRORS {
            self.errors.push(SchemaValidationError {
                path: path.into(),
                rule: rule.into(),
                message: message.into(),
            });
        }
    }

    fn shape(&mut self, node: &Node<'_>, path: &str, shape: &[Slot]) {
        if !node.attrs.is_empty() {
            self.error(path, "attributes", "Unexpected attributes");
        }
        if !node.text.chars().all(parser::whitespace) {
            self.error(path, "mixed_content", "Expected element content");
        }
        let mut children = node.children.iter().peekable();
        for slot in shape {
            let mut count = 0;
            while children.peek().is_some_and(|child| child.name == slot.tag) {
                if let Some(child) = children.next() {
                    let child_path = if matches!(slot.tag, "PmtInf" | "CdtTrfTxInf" | "DrctDbtTxInf") {
                        format!("{path}/{}[{count}]", slot.tag)
                    } else {
                        format!("{path}/{}", slot.tag)
                    };
                    self.check(child, &child_path, slot.kind);
                    count += 1;
                }
            }
            if count < slot.min || count > slot.max {
                self.error(
                    path,
                    "cardinality",
                    "Child element count violates the schema sequence",
                );
            }
        }
        if children.peek().is_some() {
            self.error(path, "sequence", "Unexpected or out-of-order child element");
        }
    }

    fn choice(&mut self, node: &Node<'_>, path: &str, choices: &[Slot]) {
        if node.children.len() == 1
            && let Some(slot) = choices.iter().find(|slot| node.children[0].name == slot.tag)
        {
            self.shape(node, path, &[*slot]);
        } else {
            self.error(path, "choice", "Expected exactly one schema choice");
        }
    }

    fn strict(&self) -> bool {
        self.mode == ValidationMode::StrictEpc
    }
    fn variant_one(&self) -> bool {
        self.format.variant() == 1
    }

    fn check(&mut self, node: &Node<'_>, path: &str, kind: Kind) {
        if self.errors.len() == MAX_ERRORS {
            return;
        }
        let credit = self.format.is_credit_transfer();
        let variant_one = self.variant_one();
        match kind {
            Initiation => self.shape(
                node,
                path,
                &[one("GrpHdr", Header), many("PmtInf", Payment, 1, usize::MAX)],
            ),
            Header => self.shape(
                node,
                path,
                &[
                    one("MsgId", ID),
                    one("CreDtTm", DateTime),
                    one("NbOfTxs", Count),
                    optional("CtrlSum", Sum),
                    one("InitgPty", Party),
                ],
            ),
            Payment => self.payment(node, path),
            PaymentType { transaction } => self.payment_type(node, path, transaction),
            Party => self.shape(
                node,
                path,
                &[
                    one("Nm", Name),
                    optional("PstlAdr", Postal),
                    optional(
                        "Id",
                        if node.name == "InitgPty" && !credit {
                            GroupId
                        } else {
                            PartyId
                        },
                    ),
                ],
            ),
            PartyId => self.shape(node, path, &[one("OrgId", Organisation)]),
            GroupId => self.shape(node, path, &[one("OrgId", GroupOrganisation)]),
            GroupOrganisation => self.shape(node, path, &[one("Othr", GroupOther)]),
            GroupOther => self.shape(
                node,
                path,
                &[
                    one("Id", ID),
                    one("SchmeNm", SepaProprietary),
                    optional("Issr", ID),
                ],
            ),
            Organisation => self.shape(node, path, &[one("Othr", GenericId)]),
            GenericId => self.shape(
                node,
                path,
                &[
                    one("Id", ID),
                    optional("SchmeNm", ChoiceCode),
                    optional("Issr", ID),
                ],
            ),
            CreditorScheme => self.shape(node, path, &[one("Id", CreditorId)]),
            CreditorId => self.shape(node, path, &[one("PrvtId", CreditorOther)]),
            CreditorOther if node.name == "PrvtId" => self.shape(node, path, &[one("Othr", CreditorOther)]),
            CreditorOther => self.shape(
                node,
                path,
                &[one("Id", CreditorIdentifier), one("SchmeNm", SepaProprietary)],
            ),
            ChoiceCode => self.choice(node, path, &[one("Cd", Code), one("Prtry", Text(35))]),
            ChoiceProprietary => self.shape(node, path, &[one("Id", Fixed("SMNDA"))]),
            SepaProprietary => self.shape(node, path, &[one("Prtry", Fixed("SEPA"))]),
            ServiceLevel => self.shape(node, path, &[one("Cd", Fixed("SEPA"))]),
            LocalInstrument => {
                let codes = if variant_one && !(self.strict() && !credit) {
                    &["CORE", "B2B", "COR1"][..]
                } else {
                    &["CORE", "B2B"][..]
                };
                let code = node.child("Cd");
                let options = [one("Cd", Code), one("Prtry", Text(35))];
                self.choice(node, path, if credit { &options } else { &options[..1] });
                if let Some(code_node) = code {
                    let value = code_node.text.as_ref();
                    if !codes.contains(&value) {
                        self.error(path, "local_instrument_code", "Unsupported local instrument code");
                    } else if self.strict() && !credit {
                        let canonical = if value == "CORE" { "CORE" } else { "B2B" };
                        match self.sdd_scheme {
                            None => self.sdd_scheme = Some(canonical),
                            Some(first) if first != canonical => {
                                self.error(
                                    path,
                                    "single_sdd_scheme",
                                    "Strict EPC direct debit messages must use one local instrument scheme",
                                );
                            }
                            Some(_) => {}
                        }
                    }
                }
            }
            CodeWrapper => self.shape(node, path, &[one("Cd", Code)]),
            Execution => {
                if self.strict() {
                    self.shape(node, path, &[one("Dt", Date)]);
                } else {
                    self.choice(node, path, &[one("Dt", Date), one("DtTm", DateTime)]);
                }
            }
            Postal => self.postal(node, path),
            Account { original, currency } => {
                let options = [one("Id", AccountId { original }), optional("Ccy", Currency)];
                self.shape(node, path, if currency { &options } else { &options[..1] });
            }
            AccountId { original } => {
                let options = [one("IBAN", Iban), one("Othr", ChoiceProprietary)];
                self.choice(
                    node,
                    path,
                    if original && variant_one {
                        &options
                    } else {
                        &options[..1]
                    },
                );
            }
            Agent { other, smnda } => {
                self.shape(node, path, &[one("FinInstnId", Institution { other, smnda })])
            }
            Institution { other, smnda } => {
                let token = if smnda { "SMNDA" } else { "NOTPROVIDED" };
                let options = [
                    one(self.format.bic_element(), Bic),
                    one("Othr", OtherIdentifier(token)),
                ];
                self.choice(node, path, if other { &options } else { &options[..1] });
            }
            OtherIdentifier(value) => self.shape(node, path, &[one("Id", Fixed(value))]),
            Transfer => self.transaction(node, path),
            TransferId => {
                let options = [
                    optional("InstrId", ID),
                    one("EndToEndId", ID),
                    optional("UETR", Uetr),
                ];
                self.shape(
                    node,
                    path,
                    if self.format.supports_uetr() {
                        &options
                    } else {
                        &options[..2]
                    },
                );
            }
            AmountWrapper => self.shape(node, path, &[one("InstdAmt", Amount)]),
            DirectDebit => self.shape(node, path, &[one("MndtRltdInf", Mandate)]),
            Mandate => self.shape(
                node,
                path,
                &[
                    one("MndtId", MANDATE_ID),
                    one("DtOfSgntr", Date),
                    optional("AmdmntInd", Bool),
                    optional("AmdmntInfDtls", Amendment),
                ],
            ),
            Amendment => {
                let original_account = optional(
                    "OrgnlDbtrAcct",
                    Account {
                        original: true,
                        currency: false,
                    },
                );
                let original_agent = optional(
                    "OrgnlDbtrAgt",
                    Agent {
                        other: !variant_one,
                        smnda: true,
                    },
                );
                let id = optional("OrgnlMndtId", MANDATE_ID);
                self.shape(node, path, &[id, original_account, original_agent]);
            }
            Remittance => self.choice(node, path, &[one("Ustrd", Text(140)), one("Strd", Structured)]),
            Structured => self.shape(node, path, &[one("CdtrRefInf", Reference)]),
            Reference => self.shape(node, path, &[one("Tp", ReferenceType), one("Ref", ID)]),
            ReferenceType => self.shape(
                node,
                path,
                &[one("CdOrPrtry", ReferenceCode), optional("Issr", ID)],
            ),
            ReferenceCode => self.shape(node, path, &[one("Cd", Fixed("SCOR"))]),
            _ => self.leaf(node, path, kind),
        }
    }

    fn postal(&mut self, node: &Node<'_>, path: &str) {
        let tail = [
            optional("Ctry", Country),
            many(
                "AdrLine",
                Text(70),
                0,
                if self.variant_one() && self.mode != ValidationMode::StrictEpc {
                    7
                } else {
                    2
                },
            ),
        ];
        if !self.variant_one() {
            self.shape(node, path, &tail);
            return;
        }
        let mut slots = vec![optional("StrtNm", Text(70)), optional("BldgNb", Text(16))];
        if self.format.supports_floor() {
            slots.push(optional("Flr", Text(70)));
        }
        slots.extend([optional("PstCd", Text(16)), optional("TwnNm", Text(35))]);
        slots.extend(tail);
        self.shape(node, path, &slots);
        if self.strict() {
            let has_structured = node
                .children
                .iter()
                .any(|child| matches!(child.name, "StrtNm" | "BldgNb" | "Flr" | "PstCd" | "TwnNm"));
            if has_structured && (node.child("TwnNm").is_none() || node.child("Ctry").is_none()) {
                self.error(
                    path,
                    "epc_structured_address",
                    "Strict EPC structured addresses require TwnNm and Ctry",
                );
            }
        }
    }

    fn payment_type(&mut self, node: &Node<'_>, path: &str, transaction: bool) {
        let mut slots = Vec::with_capacity(5);
        if !transaction && self.format.supports_instruction_priority() {
            slots.push(optional("InstrPrty", Priority));
        }
        slots.push(if transaction {
            optional("SvcLvl", ServiceLevel)
        } else {
            one("SvcLvl", ServiceLevel)
        });
        if self.format.is_credit_transfer() {
            if self.format.supports_local_instrument() {
                slots.push(optional("LclInstrm", LocalInstrument));
            }
            slots.push(optional("CtgyPurp", CodeWrapper));
        } else {
            slots.extend([one("LclInstrm", LocalInstrument), one("SeqTp", Sequence)]);
        }
        self.shape(node, path, &slots);
    }

    fn payment(&mut self, node: &Node<'_>, path: &str) {
        let credit = self.format.is_credit_transfer();
        let agent = if credit { "DbtrAgt" } else { "CdtrAgt" };
        let mut slots = vec![
            one("PmtInfId", ID),
            one("PmtMtd", Fixed(if credit { "TRF" } else { "DD" })),
            optional("BtchBookg", Bool),
            one("NbOfTxs", Count),
            if self.strict() {
                one("CtrlSum", Sum)
            } else {
                optional("CtrlSum", Sum)
            },
            one("PmtTpInf", PaymentType { transaction: false }),
        ];
        if credit {
            slots.extend([
                one(
                    "ReqdExctnDt",
                    if self.format.wraps_execution_date() {
                        Execution
                    } else {
                        Date
                    },
                ),
                one("Dbtr", Party),
                one(
                    "DbtrAcct",
                    Account {
                        original: false,
                        currency: true,
                    },
                ),
            ]);
        } else {
            slots.extend([
                one("ReqdColltnDt", Date),
                one("Cdtr", Party),
                one(
                    "CdtrAcct",
                    Account {
                        original: false,
                        currency: false,
                    },
                ),
            ]);
        }
        let agent_kind = Agent {
            other: self.format.allows_other_agent(agent),
            smnda: false,
        };
        slots.extend([
            if self.allow_omitted_agents {
                optional(agent, agent_kind)
            } else {
                one(agent, agent_kind)
            },
            one("ChrgBr", Fixed("SLEV")),
        ]);
        if credit {
            slots.push(many("CdtTrfTxInf", Transfer, 1, usize::MAX));
        } else {
            slots.extend([
                one("CdtrSchmeId", CreditorScheme),
                many("DrctDbtTxInf", Transfer, 1, usize::MAX),
            ]);
        }
        self.shape(node, path, &slots);
    }

    fn transaction(&mut self, node: &Node<'_>, path: &str) {
        let account = Account {
            original: false,
            currency: false,
        };
        if self.format.is_credit_transfer() {
            let agent = Agent {
                other: self.format.allows_other_agent("CdtrAgt"),
                smnda: false,
            };
            self.shape(
                node,
                path,
                &[
                    one("PmtId", TransferId),
                    optional("PmtTpInf", PaymentType { transaction: true }),
                    one("Amt", AmountWrapper),
                    if self.format.variant() == 2 && !self.allow_omitted_agents {
                        one("CdtrAgt", agent)
                    } else {
                        optional("CdtrAgt", agent)
                    },
                    one("Cdtr", Party),
                    one("CdtrAcct", account),
                    optional("Purp", CodeWrapper),
                    optional("RmtInf", Remittance),
                ],
            );
        } else {
            self.shape(
                node,
                path,
                &[
                    one("PmtId", TransferId),
                    one("InstdAmt", Amount),
                    one("DrctDbtTx", DirectDebit),
                    if self.allow_omitted_agents {
                        optional(
                            "DbtrAgt",
                            Agent {
                                other: self.format.allows_other_agent("DbtrAgt"),
                                smnda: false,
                            },
                        )
                    } else {
                        one(
                            "DbtrAgt",
                            Agent {
                                other: self.format.allows_other_agent("DbtrAgt"),
                                smnda: false,
                            },
                        )
                    },
                    one("Dbtr", Party),
                    one("DbtrAcct", account),
                    optional("UltmtDbtr", Party),
                    optional("RmtInf", Remittance),
                ],
            );
        }
    }

    fn leaf(&mut self, node: &Node<'_>, path: &str, kind: Kind) {
        let text = node.text.as_ref();
        if !node.children.is_empty() {
            self.error(path, "text_content", "Expected a text element");
        }
        let attrs_ok = if matches!(kind, Amount) {
            node.attrs.len() == 1 && node.attr("Ccy").is_some_and(|ccy| self.currency(ccy))
        } else {
            node.attrs.is_empty()
        };
        if !attrs_ok {
            self.error(path, "attributes", "Unexpected attributes or invalid currency");
        }
        let restricted = self.strict() || !self.variant_one();
        let valid = match kind {
            Amount => decimal(text).is_some_and(|number| {
                number.total_digits <= 18
                    && number.fraction_digits <= if restricted { 2 } else { 5 }
                    && (!restricted || (MIN_STRICT_SCALED..=MAX_STRICT_SCALED).contains(&number.scaled))
            }),
            Fixed(expected) => text == expected,
            Name => length(text, if restricted { 70 } else { 140 }),
            Identifier { no_spaces } => {
                length(text, 35)
                    && (!restricted || text.chars().all(basic_latin))
                    && (!no_spaces || self.variant_one() || !text.contains(' '))
            }
            CreditorIdentifier => {
                if restricted {
                    creditor_identifier(text)
                } else {
                    length(text, 35)
                }
            }
            Text(max) => length(text, max),
            Code => length(text, 4),
            Count => (1..=15).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit()),
            Sum => {
                decimal(text).is_some_and(|number| number.total_digits <= 18 && number.fraction_digits <= 5)
            }
            Bool => matches!(
                text.trim_matches(parser::whitespace),
                "true" | "false" | "0" | "1"
            ),
            Priority => matches!(text, "NORM" | "HIGH"),
            Sequence => {
                matches!(text, "FRST" | "RCUR" | "OOFF" | "FNAL")
                    || (self.variant_one() && !self.strict() && text == "RPRE")
            }
            Date => date(text),
            DateTime => date_time(text),
            Country => uppercase(text, 2),
            Currency => self.currency(text),
            Iban => iban(text),
            Bic => bic(text, self.format.bic_element() == "BICFI"),
            Uetr => uetr(text),
            _ => false,
        };
        if !valid {
            self.error(path, "datatype", "Value violates a schema datatype restriction");
        }
    }

    fn currency(&self, text: &str) -> bool {
        uppercase(text, 3) && ((self.variant_one() && !self.strict()) || text == "EUR")
    }

    fn aggregates(&mut self, node: &Node<'_>, path: &str, tx_name: &str) {
        let mut group_count = 0;
        let mut group_sum = Some(0u128);
        for (index, payment) in node.children.iter().filter(|n| n.name == "PmtInf").enumerate() {
            let mut count = 0;
            let mut sum = Some(0u128);
            for transaction in payment.children.iter().filter(|n| n.name == tx_name) {
                count += 1;
                let wrapper = transaction.child("Amt").unwrap_or(transaction);
                let amount = wrapper.child("InstdAmt").and_then(|n| decimal(&n.text));
                sum = sum
                    .zip(amount)
                    .and_then(|(total, amount)| total.checked_add(amount.scaled));
            }
            if !totals_match(payment, count, sum) {
                self.error(
                    &format!("{path}/PmtInf[{index}]"),
                    "totals",
                    "Transaction count or control sum differs from the payment contents",
                );
            }
            group_count += count;
            group_sum = group_sum.zip(sum).and_then(|(a, b)| a.checked_add(b));
        }
        if node
            .child("GrpHdr")
            .is_some_and(|header| !totals_match(header, group_count, group_sum))
        {
            self.error(
                &format!("{path}/GrpHdr"),
                "totals",
                "Transaction count or control sum differs from the document contents",
            );
        }
    }
}

fn totals_match(node: &Node<'_>, count: usize, sum: Option<u128>) -> bool {
    node.child("NbOfTxs").and_then(|n| n.text.parse().ok()) == Some(count)
        && node
            .child("CtrlSum")
            .is_none_or(|n| sum.is_some() && decimal(&n.text).map(|n| n.scaled) == sum)
}

fn length(text: &str, max: usize) -> bool {
    let n = text.chars().take(max + 1).count();
    (1..=max).contains(&n)
}

fn uppercase(text: &str, size: usize) -> bool {
    text.len() == size && text.bytes().all(|b| b.is_ascii_uppercase())
}

fn iban(text: &str) -> bool {
    matches!(text.as_bytes(), [a, b, x, y, rest @ ..]
        if a.is_ascii_uppercase() && b.is_ascii_uppercase() && x.is_ascii_digit() && y.is_ascii_digit()
        && (1..=30).contains(&rest.len()) && rest.iter().all(u8::is_ascii_alphanumeric))
}

fn creditor_identifier(text: &str) -> bool {
    matches!(text.as_bytes(), [a, b, x, y, rest @ ..]
        if a.is_ascii_alphabetic() && b.is_ascii_alphabetic() && x.is_ascii_digit() && y.is_ascii_digit()
        && (4..=31).contains(&rest.len())
        && rest.iter().all(|&b| b != b' ' && basic_latin(char::from(b))))
}

fn bic(text: &str, modern: bool) -> bool {
    let bytes = text.as_bytes();
    if !matches!(bytes.len(), 8 | 11) {
        return false;
    }
    let upper_alnum = |b: &u8| b.is_ascii_uppercase() || b.is_ascii_digit();
    if !bytes[8..].iter().all(upper_alnum) {
        return false;
    }
    if modern {
        bytes[..4].iter().all(upper_alnum)
            && bytes[4..6].iter().all(u8::is_ascii_uppercase)
            && bytes[6..8].iter().all(upper_alnum)
    } else {
        bytes[..6].iter().all(u8::is_ascii_uppercase)
            && matches!(bytes[6], b'A'..=b'Z' | b'2'..=b'9')
            && matches!(bytes[7], b'A'..=b'N' | b'P'..=b'Z' | b'0'..=b'9')
    }
}

fn uetr(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 36
        && bytes[14] == b'4'
        && matches!(bytes[19], b'8' | b'9' | b'a' | b'b')
        && bytes.iter().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                *b == b'-'
            } else {
                matches!(b, b'0'..=b'9' | b'a'..=b'f')
            }
        })
}

fn date(text: &str) -> bool {
    SepaDate::parse_iso(text.trim_matches(parser::whitespace)).is_ok()
}

fn date_time(text: &str) -> bool {
    let text = text.trim_matches(parser::whitespace);
    if text.as_bytes().get(10) != Some(&b'T') {
        return false;
    }
    // XSD dateTime permits a local date/time and offsets up to 14 hours.
    if text.ends_with('z') || text.len() < 19 {
        return false;
    }
    let Some(tail) = text.get(19..) else {
        return false;
    };
    let tail = tail.strip_prefix('.').map_or(tail, |fraction| {
        fraction.trim_start_matches(|c: char| c.is_ascii_digit())
    });
    if tail == "Z" {
        return SepaDateTime::parse_rfc3339(text).is_ok();
    }
    if tail.starts_with(['+', '-']) {
        return tail.get(1..).is_some_and(|offset| offset <= "14:00")
            && SepaDateTime::parse_rfc3339(text).is_ok();
    }
    tail.is_empty() && SepaDateTime::parse_rfc3339(&format!("{text}Z")).is_ok()
}

struct Decimal {
    scaled: u128,
    total_digits: usize,
    fraction_digits: usize,
}

fn decimal(text: &str) -> Option<Decimal> {
    let text = text.trim_matches(parser::whitespace);
    let (negative, text) = if let Some(t) = text.strip_prefix('-') {
        (true, t)
    } else {
        (false, text.strip_prefix('+').unwrap_or(text))
    };
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    if text.is_empty()
        || (whole.is_empty() && fraction.is_empty())
        || !whole.bytes().chain(fraction.bytes()).all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let fraction = fraction.trim_end_matches('0');
    let fraction_digits = fraction.len();
    let whole = whole.trim_start_matches('0');
    let total_digits = if whole.is_empty() {
        fraction.trim_start_matches('0').len().max(1)
    } else {
        whole.len() + fraction_digits
    };
    if fraction_digits > 5 || total_digits > 18 {
        return None;
    }
    let int: u128 = if whole.is_empty() { 0 } else { whole.parse().ok()? };
    let fractional: u128 = if fraction.is_empty() {
        0
    } else {
        fraction.parse().ok()?
    };
    let scaled = int * SCALE + fractional * 10u128.pow(5 - fraction_digits as u32);
    if negative && scaled != 0 {
        return None;
    }
    Some(Decimal {
        scaled,
        total_digits,
        fraction_digits,
    })
}
