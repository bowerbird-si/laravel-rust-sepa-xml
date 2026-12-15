use crate::{
    Amount, CreditTransferFile, CreditTransferTransaction, DirectDebitFile, DirectDebitTransaction, Limits,
    LocalInstrument, LocalInstrumentCode, MessageFormat, Remittance, SepaDate, SepaError,
    checked_control_sum, format_cents,
    limits::check_limit,
    sanitize::check_raw,
    schema,
    types::{FileOptions, Payment, PostalAddress, Transaction},
};

pub(crate) const NAMESPACE: &str = "urn:iso:std:iso:20022:tech:xsd:";
pub(crate) const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";
const DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";

struct Writer<'a> {
    options: &'a FileOptions,
    xml: Option<String>,
    validate_schema: bool,
    bytes: usize,
    depth: usize,
    payment: Option<usize>,
    transaction: Option<usize>,
}

impl<'a> Writer<'a> {
    fn new(options: &'a FileOptions, store_xml: bool, validate_schema: bool) -> Self {
        Self {
            options,
            xml: store_xml.then(String::new),
            validate_schema,
            bytes: 0,
            depth: 0,
            payment: None,
            transaction: None,
        }
    }

    fn push(&mut self, value: &str) -> Result<(), SepaError> {
        let max = self.options.limits.max_xml_bytes();
        let size = self
            .bytes
            .checked_add(value.len())
            .filter(|size| *size <= max)
            .ok_or(SepaError::LimitExceeded {
                limit: "max_xml_bytes",
                max,
            })?;
        if let Some(xml) = &mut self.xml {
            xml.push_str(value);
        }
        self.bytes = size;
        Ok(())
    }

    fn indent(&mut self) -> Result<(), SepaError> {
        for _ in 0..self.depth {
            self.push("  ")?;
        }
        Ok(())
    }

    fn open(&mut self, tag: &'static str, attrs: &[(&str, &str)]) -> Result<(), SepaError> {
        self.indent()?;
        self.push("<")?;
        self.push(tag)?;
        for (key, value) in attrs {
            self.push(" ")?;
            self.push(key)?;
            self.push("=\"")?;
            self.escaped(value, true)?;
            self.push("\"")?;
        }
        self.push(">")
    }

    fn close(&mut self, tag: &str) -> Result<(), SepaError> {
        self.push("</")?;
        self.push(tag)?;
        self.push(">\n")
    }

    fn element(
        &mut self,
        tag: &'static str,
        children: impl FnOnce(&mut Self) -> Result<(), SepaError>,
    ) -> Result<(), SepaError> {
        self.container(tag, &[], children)
    }

    fn container(
        &mut self,
        tag: &'static str,
        attrs: &[(&str, &str)],
        children: impl FnOnce(&mut Self) -> Result<(), SepaError>,
    ) -> Result<(), SepaError> {
        self.open(tag, attrs)?;
        self.push("\n")?;
        self.depth += 1;
        children(self)?;
        self.depth -= 1;
        self.indent()?;
        self.close(tag)
    }

    fn escaped(&mut self, value: &str, attribute: bool) -> Result<(), SepaError> {
        let mut start = 0;
        for (i, c) in value.char_indices() {
            let entity = match c {
                '&' => "&amp;",
                '<' => "&lt;",
                '>' => "&gt;",
                '"' if attribute => "&quot;",
                '\'' if attribute => "&apos;",
                '\r' => "&#13;",
                '\n' if attribute => "&#10;",
                '\t' if attribute => "&#9;",
                _ => continue,
            };
            self.push(&value[start..i])?;
            self.push(entity)?;
            start = i + c.len_utf8();
        }
        self.push(&value[start..])
    }

    fn text_with_attrs(
        &mut self,
        tag: &'static str,
        value: &str,
        attrs: &[(&'static str, &str)],
    ) -> Result<(), SepaError> {
        let max = self.options.limits.max_string_bytes();
        check_raw(value, tag, max)?;
        for (field, value) in attrs {
            check_raw(value, field, max)?;
        }
        if let Some(max_chars) = max_field_chars(tag, self.options.format.variant())
            && value.chars().take(max_chars + 1).count() > max_chars
        {
            return Err(SepaError::FieldTooLong {
                field: tag,
                max: max_chars,
            });
        }
        if self.validate_schema && !schema::check_emitted_leaf(tag, value, attrs, &self.options.format) {
            return Err(self.incompatible("schema_validation"));
        }
        if value.is_empty() && attrs.is_empty() {
            self.indent()?;
            self.push("<")?;
            self.push(tag)?;
            return self.push("/>\n");
        }
        self.open(tag, attrs)?;
        self.escaped(value, false)?;
        self.close(tag)
    }

    fn text(&mut self, tag: &'static str, value: &str) -> Result<(), SepaError> {
        self.text_with_attrs(tag, value, &[])
    }

    fn cleaned(&mut self, tag: &'static str, value: &str) -> Result<(), SepaError> {
        let processed =
            self.options
                .sanitizer
                .apply_checked(value, tag, self.options.limits.max_string_bytes())?;
        self.text(tag, &processed)
    }

    fn required(&self, field: &'static str) -> SepaError {
        SepaError::MissingRequiredField {
            field,
            payment_index: self.payment,
            transaction_index: self.transaction,
        }
    }

    fn incompatible(&self, rule: &'static str) -> SepaError {
        SepaError::SchemaIncompatibility {
            rule,
            payment_index: self.payment,
            transaction_index: self.transaction,
        }
    }

    fn required_text(&mut self, tag: &'static str, value: &str, sanitize: bool) -> Result<(), SepaError> {
        if value.is_empty() {
            return Err(self.required(tag));
        }
        if sanitize {
            let processed =
                self.options
                    .sanitizer
                    .apply_checked(value, tag, self.options.limits.max_string_bytes())?;
            if processed.is_empty() {
                return Err(self.required(tag));
            }
            return self.text(tag, &processed);
        }
        self.text(tag, value)
    }

    fn format(&self) -> &MessageFormat {
        &self.options.format
    }

    fn coded(&mut self, tag: &'static str, code: &str) -> Result<(), SepaError> {
        self.element(tag, |w| w.text("Cd", code))
    }
}

fn nonempty(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|value| !value.is_empty())
}

const fn max_field_chars(tag: &str, variant: u16) -> Option<usize> {
    match tag.as_bytes() {
        b"MsgId" | b"PmtInfId" | b"InstrId" | b"EndToEndId" | b"MndtId" | b"OrgnlMndtId" | b"Ref"
        | b"Issr" | b"Id" | b"Prtry" | b"TwnNm" => Some(35),
        b"Nm" => Some(if variant == 1 { 140 } else { 70 }),
        b"Ustrd" => Some(140),
        b"StrtNm" | b"Flr" | b"AdrLine" => Some(70),
        b"BldgNb" | b"PstCd" => Some(16),
        b"Cd" => Some(4),
        b"IBAN" => Some(34),
        b"BIC" | b"BICFI" => Some(11),
        b"UETR" => Some(36),
        b"Ctry" => Some(2),
        _ => None,
    }
}

fn organisation(
    w: &mut Writer<'_>,
    id: &str,
    scheme: Option<&str>,
    issuer: Option<&str>,
    group: bool,
) -> Result<(), SepaError> {
    w.element("Id", |w| {
        w.element("OrgId", |w| {
            w.element("Othr", |w| {
                w.required_text("Id", id, !group)?;
                if group && w.format().is_direct_debit() {
                    w.element("SchmeNm", |w| w.text("Prtry", "SEPA"))?;
                } else if let Some(scheme) = scheme {
                    w.element("SchmeNm", |w| w.cleaned("Cd", scheme))?;
                }
                if let Some(issuer) = issuer {
                    w.text("Issr", issuer)?;
                }
                Ok(())
            })
        })
    })
}

fn group_header(w: &mut Writer<'_>, count: usize, total: u64) -> Result<(), SepaError> {
    let header = &w.options.header;
    let max = w.options.limits.max_string_bytes();
    if let Some(pattern) = &header.creation_date_time_format {
        check_raw(pattern, "CreDtTm", max)?;
    }
    check_limit(header.creation_date_time.fraction_len(), "max_string_bytes", max)?;
    let timestamp = header.creation_date_time_format.as_deref().map_or_else(
        || header.creation_date_time.format_rfc3339(),
        |pattern| header.creation_date_time.format(pattern),
    );
    w.element("GrpHdr", |w| {
        w.required_text("MsgId", &header.message_id, false)?;
        w.required_text("CreDtTm", &timestamp, false)?;
        w.text("NbOfTxs", &count.to_string())?;
        if !w.options.bank_profile.omit_group_header_control_sum {
            w.text("CtrlSum", &format_cents(total))?;
        }
        w.element("InitgPty", |w| {
            w.required_text("Nm", &header.initiating_party_name, true)?;
            if let Some(id) = nonempty(&header.initiating_party_id) {
                organisation(
                    w,
                    id,
                    nonempty(&header.initiating_party_scheme),
                    nonempty(&header.issuer),
                    true,
                )?;
            }
            Ok(())
        })
    })
}

fn payment_header(
    w: &mut Writer<'_>,
    payment: &Payment,
    count: usize,
    total: u64,
    method: &str,
) -> Result<(), SepaError> {
    w.required_text("PmtInfId", &payment.id, false)?;
    w.text("PmtMtd", method)?;
    if let Some(batch) = payment.batch_booking {
        w.text("BtchBookg", if batch { "true" } else { "false" })?;
    }
    w.text("NbOfTxs", &count.to_string())?;
    w.text("CtrlSum", &format_cents(total))
}

fn local_instrument(w: &mut Writer<'_>, value: &LocalInstrument) -> Result<(), SepaError> {
    if !w.format().supports_local_instrument() {
        return Err(w.incompatible("local_instrument_not_supported"));
    }
    match value {
        LocalInstrument::Code(code) => w.coded("LclInstrm", code.code()),
        LocalInstrument::Proprietary(text) => {
            w.element("LclInstrm", |w| w.required_text("Prtry", text, false))
        }
    }
}

fn payment_type(
    w: &mut Writer<'_>,
    payment: &Payment,
    tail: impl FnOnce(&mut Writer<'_>) -> Result<(), SepaError>,
) -> Result<(), SepaError> {
    w.element("PmtTpInf", |w| {
        if let Some(priority) = payment
            .instruction_priority
            .filter(|_| w.format().supports_instruction_priority())
        {
            w.text("InstrPrty", priority.code())?;
        }
        w.coded("SvcLvl", "SEPA")?;
        tail(w)
    })
}

fn due_date(w: &mut Writer<'_>, payment: &Payment, default_date: SepaDate) -> Result<(), SepaError> {
    let tag = if w.format().is_credit_transfer() {
        "ReqdExctnDt"
    } else {
        "ReqdColltnDt"
    };
    let date = payment.due_date.unwrap_or(default_date);
    let date = if let Some(pattern) = &payment.due_date_format {
        check_raw(pattern, tag, w.options.limits.max_string_bytes())?;
        date.format(pattern)
    } else {
        date.format_iso()
    };
    if w.format().wraps_execution_date() {
        w.element(tag, |w| w.required_text("Dt", &date, false))
    } else {
        w.required_text(tag, &date, false)
    }
}

fn account(
    w: &mut Writer<'_>,
    tag: &'static str,
    iban: &str,
    currency: Option<&str>,
) -> Result<(), SepaError> {
    w.element(tag, |w| {
        w.element("Id", |w| w.required_text("IBAN", iban, false))?;
        if let Some(currency) = currency.filter(|value| !value.is_empty()) {
            w.text("Ccy", currency)?;
        }
        Ok(())
    })
}

fn agent(w: &mut Writer<'_>, tag: &'static str, bic: Option<&str>) -> Result<(), SepaError> {
    if let Some(bic) = bic {
        if bic.is_empty() {
            return Err(SepaError::InvalidBic);
        }
        return w.element(tag, |w| {
            w.element("FinInstnId", |w| w.text(w.format().bic_element(), bic))
        });
    }
    if w.options.bank_profile.omit_agent_if_bic_missing
        || (w.format().is_credit_transfer() && w.format().variant() == 3 && tag == "CdtrAgt")
    {
        return Ok(());
    }
    if !w.format().allows_other_agent(tag) {
        return Err(w.incompatible("agent_requires_bic"));
    }
    other_agent(w, tag, "NOTPROVIDED")
}

fn other_agent(w: &mut Writer<'_>, tag: &'static str, identifier: &str) -> Result<(), SepaError> {
    w.element(tag, |w| {
        w.element("FinInstnId", |w| w.element("Othr", |w| w.text("Id", identifier)))
    })
}

fn address(w: &mut Writer<'_>, adr: &PostalAddress, origin: bool) -> Result<(), SepaError> {
    let structured = w.format().supports_structured_address();
    let floor = !origin && w.format().supports_floor();
    let fields = [
        ("StrtNm", structured.then(|| nonempty(&adr.street_name)).flatten()),
        (
            "BldgNb",
            structured.then(|| nonempty(&adr.building_number)).flatten(),
        ),
        ("Flr", floor.then(|| nonempty(&adr.floor_number)).flatten()),
        ("PstCd", structured.then(|| nonempty(&adr.post_code)).flatten()),
        ("TwnNm", structured.then(|| nonempty(&adr.town_name)).flatten()),
    ];
    let country = nonempty(&adr.country);
    let lines = if origin { &[][..] } else { &adr.address_lines };
    crate::limits::check_limit(lines.len(), "max_address_lines", 64)?;
    if fields.iter().all(|(_, value)| value.is_none())
        && country.is_none()
        && !lines.iter().any(|line| !line.is_empty())
    {
        return Ok(());
    }
    w.element("PstlAdr", |w| {
        for (tag, value) in fields {
            if let Some(value) = value {
                w.cleaned(tag, value)?;
            }
        }
        if let Some(country) = country {
            check_raw(country, "Ctry", w.options.limits.max_string_bytes())?;
            if origin {
                w.text("Ctry", &country.to_ascii_uppercase())?;
            } else {
                w.text("Ctry", country)?;
            }
        }
        let mut emitted_lines = 0usize;
        let max_lines = if w.format().variant() == 1 { 7 } else { 2 };
        for line in lines.iter().filter(|line| !line.is_empty()) {
            emitted_lines += 1;
            if w.validate_schema && emitted_lines > max_lines {
                return Err(w.incompatible("schema_validation"));
            }
            w.text("AdrLine", line)?;
        }
        Ok(())
    })
}

fn payment_id(w: &mut Writer<'_>, t: &Transaction) -> Result<(), SepaError> {
    w.element("PmtId", |w| {
        if let Some(id) = nonempty(&t.instruction_id) {
            w.text("InstrId", id)?;
        }
        w.required_text("EndToEndId", t.end_to_end_id.as_deref().unwrap_or(&t.name), true)?;
        if let Some(uetr) = nonempty(&t.uetr).filter(|_| w.format().supports_uetr()) {
            w.text("UETR", uetr)?;
        }
        Ok(())
    })
}

fn instructed_amount(w: &mut Writer<'_>, t: &Transaction) -> Result<(), SepaError> {
    w.text_with_attrs("InstdAmt", &t.amount.format(), &[("Ccy", &t.currency)])
}

fn remittance(w: &mut Writer<'_>, remittance: &Remittance) -> Result<(), SepaError> {
    if let Some(reference) = nonempty(&remittance.creditor_reference) {
        w.element("RmtInf", |w| {
            w.element("Strd", |w| {
                w.element("CdtrRefInf", |w| {
                    w.element("Tp", |w| {
                        w.coded("CdOrPrtry", "SCOR")?;
                        if let Some(issuer) = nonempty(&remittance.issuer) {
                            w.cleaned("Issr", issuer)?;
                        }
                        Ok(())
                    })?;
                    w.required_text("Ref", reference, true)
                })
            })
        })
    } else if let Some(value) = nonempty(&remittance.unstructured) {
        w.element("RmtInf", |w| w.cleaned("Ustrd", value))
    } else {
        Ok(())
    }
}

fn credit_transaction(w: &mut Writer<'_>, tx: &CreditTransferTransaction) -> Result<(), SepaError> {
    let t = &tx.transfer;
    w.element("CdtTrfTxInf", |w| {
        payment_id(w, t)?;
        let category = nonempty(&tx.category_purpose);
        if tx.service_level.is_some() || tx.local_instrument.is_some() || category.is_some() {
            w.element("PmtTpInf", |w| {
                if let Some(level) = tx.service_level {
                    w.coded("SvcLvl", level.code())?;
                }
                if let Some(instrument) = &tx.local_instrument {
                    local_instrument(w, instrument)?;
                }
                if let Some(category) = category {
                    w.coded("CtgyPurp", category)?;
                }
                Ok(())
            })?;
        }
        w.element("Amt", |w| instructed_amount(w, t))?;
        agent(w, "CdtrAgt", t.bic.as_deref())?;
        w.element("Cdtr", |w| {
            w.required_text("Nm", &t.name, true)?;
            address(w, &t.postal_address, false)
        })?;
        account(w, "CdtrAcct", &t.iban, None)?;
        if let Some(purpose) = nonempty(&tx.purpose) {
            w.coded("Purp", purpose)?;
        }
        remittance(w, &t.remittance)
    })
}

fn mandate(w: &mut Writer<'_>, tx: &DirectDebitTransaction) -> Result<(), SepaError> {
    let id = nonempty(&tx.mandate_id).ok_or_else(|| w.required("MndtId"))?;
    let date = tx.mandate_sign_date.ok_or_else(|| w.required("DtOfSgntr"))?;
    let original_id = nonempty(&tx.amendment.original_mandate_id);
    let original_iban = nonempty(&tx.amendment.original_debtor_iban);
    let amended = tx.amendment.amended_debtor_account;
    w.element("DrctDbtTx", |w| {
        w.element("MndtRltdInf", |w| {
            w.required_text("MndtId", id, true)?;
            w.text("DtOfSgntr", &date.format_iso())?;
            if original_id.is_some() || original_iban.is_some() || amended {
                w.text("AmdmntInd", "true")?;
                w.element("AmdmntInfDtls", |w| {
                    if let Some(id) = original_id {
                        w.required_text("OrgnlMndtId", id, true)?;
                    }
                    if let Some(iban) = original_iban {
                        check_raw(iban, "IBAN", w.options.limits.max_string_bytes())?;
                    }
                    if w.format().variant() == 1 && (amended || original_iban.is_some()) {
                        w.element("OrgnlDbtrAcct", |w| {
                            w.element("Id", |w| w.element("Othr", |w| w.text("Id", "SMNDA")))
                        })?;
                    } else if amended {
                        other_agent(w, "OrgnlDbtrAgt", "SMNDA")?;
                    } else if let Some(iban) = original_iban {
                        account(w, "OrgnlDbtrAcct", iban, None)?;
                    }
                    Ok(())
                })?;
            }
            Ok(())
        })
    })
}

fn debit_transaction(w: &mut Writer<'_>, tx: &DirectDebitTransaction) -> Result<(), SepaError> {
    let t = &tx.transfer;
    w.element("DrctDbtTxInf", |w| {
        payment_id(w, t)?;
        instructed_amount(w, t)?;
        mandate(w, tx)?;
        agent(w, "DbtrAgt", t.bic.as_deref())?;
        w.element("Dbtr", |w| {
            w.required_text("Nm", &t.name, true)?;
            address(w, &t.postal_address, false)
        })?;
        account(w, "DbtrAcct", &t.iban, None)?;
        if let Some(name) = nonempty(&tx.ultimate_debtor) {
            w.element("UltmtDbtr", |w| w.required_text("Nm", name, true))?;
        }
        remittance(w, &t.remittance)
    })
}

fn document(
    w: &mut Writer<'_>,
    name: &str,
    initiation: &'static str,
    total: Totals,
    payments: impl FnOnce(&mut Writer<'_>) -> Result<(), SepaError>,
) -> Result<(), SepaError> {
    let ns = format!("{NAMESPACE}{name}");
    let location = format!("{ns} {name}.xsd");
    let attrs = [
        ("xmlns", ns.as_str()),
        ("xmlns:xsi", XSI),
        ("xsi:schemaLocation", location.as_str()),
    ];
    let attrs = if w.options.schema_location {
        &attrs[..]
    } else {
        &attrs[..2]
    };
    w.push(DECLARATION)?;
    w.container("Document", attrs, |w| {
        w.element(initiation, |w| {
            group_header(w, total.count, total.sum)?;
            payments(w)
        })
    })
}

struct Totals {
    count: usize,
    sum: u64,
}

fn totals<'a, T: 'a>(
    payments: impl ExactSizeIterator<Item = &'a [T]>,
    limits: Limits,
    amount: impl Fn(&T) -> Amount,
) -> Result<(Vec<Totals>, Totals), SepaError> {
    if payments.len() == 0 {
        return Err(SepaError::EmptyTransferFile);
    }
    check_limit(payments.len(), "max_payment_blocks", limits.max_payment_blocks())?;
    let mut groups = Vec::with_capacity(payments.len());
    let mut total = Totals { count: 0, sum: 0 };
    for (payment_index, transactions) in payments.enumerate() {
        let count = transactions.len();
        if count == 0 {
            return Err(SepaError::EmptyPaymentBlock { payment_index });
        }
        total.count = total.count.saturating_add(count);
        check_limit(total.count, "max_transactions", limits.max_transactions())?;
        let sum = transactions.iter().try_fold(0, |subtotal, tx| {
            checked_control_sum(subtotal, amount(tx).cents())
        })?;
        total.sum = checked_control_sum(total.sum, sum)?;
        groups.push(Totals { count, sum });
    }
    Ok((groups, total))
}

pub(crate) fn render_credit_transfer(
    file: &CreditTransferFile,
    store_xml: bool,
    validate_schema: bool,
) -> Result<String, SepaError> {
    let mut w = Writer::new(&file.options, store_xml, validate_schema);
    let format = w
        .format()
        .canonical_name()
        .filter(|_| w.format().is_credit_transfer())
        .ok_or(SepaError::UnsupportedMessageFormat)?;
    let (blocks, total) = totals(
        file.payments.iter().map(|p| p.transfers()),
        file.options.limits,
        |tx| tx.amount(),
    )?;
    let today = SepaDate::today_utc();
    document(&mut w, format, "CstmrCdtTrfInitn", total, |w| {
        for (i, (p, subtotal)) in file.payments.iter().zip(&blocks).enumerate() {
            w.payment = Some(i);
            let payment = &p.payment;
            w.element("PmtInf", |w| {
                payment_header(w, payment, subtotal.count, subtotal.sum, "TRF")?;
                payment_type(w, payment, |w| {
                    if let Some(instrument) = &p.local_instrument {
                        local_instrument(w, instrument)?;
                    }
                    if let Some(category) = nonempty(&p.category_purpose) {
                        w.coded("CtgyPurp", category)?;
                    }
                    Ok(())
                })?;
                due_date(w, payment, today)?;
                w.element("Dbtr", |w| {
                    w.required_text("Nm", &payment.name, true)?;
                    if let Some(id) = nonempty(&p.origin_party_id) {
                        organisation(w, id, nonempty(&p.origin_party_scheme), None, false)?;
                    }
                    Ok(())
                })?;
                account(w, "DbtrAcct", &payment.iban, Some(&p.origin_currency))?;
                agent(w, "DbtrAgt", payment.bic.as_deref())?;
                w.text("ChrgBr", "SLEV")?;
                for (j, tx) in p.transfers.iter().enumerate() {
                    w.transaction = Some(j);
                    credit_transaction(w, tx)?;
                }
                w.transaction = None;
                Ok(())
            })?;
        }
        Ok(())
    })?;
    Ok(w.xml.unwrap_or_default())
}

pub(crate) fn render_direct_debit(
    file: &DirectDebitFile,
    store_xml: bool,
    validate_schema: bool,
) -> Result<String, SepaError> {
    let mut w = Writer::new(&file.options, store_xml, validate_schema);
    let format = w
        .format()
        .canonical_name()
        .filter(|_| w.format().is_direct_debit())
        .ok_or(SepaError::UnsupportedMessageFormat)?;
    let (blocks, total) = totals(
        file.payments.iter().map(|p| p.transfers()),
        file.options.limits,
        |tx| tx.amount(),
    )?;
    let today = SepaDate::today_utc();
    document(&mut w, format, "CstmrDrctDbtInitn", total, |w| {
        for (i, (p, subtotal)) in file.payments.iter().zip(&blocks).enumerate() {
            w.payment = Some(i);
            let payment = &p.payment;
            w.element("PmtInf", |w| {
                let seq = p.sequence_type.ok_or_else(|| w.required("SeqTp"))?;
                let creditor_id = nonempty(&p.creditor_id).ok_or_else(|| w.required("CdtrSchmeId"))?;
                payment_header(w, payment, subtotal.count, subtotal.sum, "DD")?;
                payment_type(w, payment, |w| {
                    if w.validate_schema
                        && w.format().variant() != 1
                        && p.local_instrument == LocalInstrumentCode::Cor1
                    {
                        return Err(w.incompatible("local_instrument_not_supported"));
                    }
                    w.coded("LclInstrm", p.local_instrument.code())?;
                    w.text("SeqTp", seq.code())
                })?;
                due_date(w, payment, today)?;
                w.element("Cdtr", |w| {
                    w.required_text("Nm", &payment.name, true)?;
                    address(w, &p.postal_address, true)
                })?;
                account(w, "CdtrAcct", &payment.iban, None)?;
                agent(w, "CdtrAgt", payment.bic.as_deref())?;
                w.text("ChrgBr", "SLEV")?;
                w.element("CdtrSchmeId", |w| {
                    w.element("Id", |w| {
                        w.element("PrvtId", |w| {
                            w.element("Othr", |w| {
                                let sanitized = w.options.sanitizer.apply_checked(
                                    creditor_id,
                                    "Id",
                                    w.options.limits.max_string_bytes(),
                                )?;
                                if sanitized.is_empty() {
                                    return Err(w.required("Id"));
                                }
                                if w.validate_schema
                                    && !schema::check_creditor_identifier(&sanitized, w.format())
                                {
                                    return Err(w.incompatible("schema_validation"));
                                }
                                w.text("Id", &sanitized)?;
                                w.element("SchmeNm", |w| w.text("Prtry", "SEPA"))
                            })
                        })
                    })
                })?;
                for (j, tx) in p.transfers.iter().enumerate() {
                    w.transaction = Some(j);
                    debit_transaction(w, tx)?;
                }
                w.transaction = None;
                Ok(())
            })?;
        }
        Ok(())
    })?;
    Ok(w.xml.unwrap_or_default())
}
