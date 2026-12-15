//! Comparisons against the checked-in conformance cases and their observed outputs.
#![allow(
    clippy::expect_used,
    reason = "Fixture setup failures should identify the failing test operation."
)]

use laravel_rust_sepa_xml_core::*;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Cases {
    cases: Vec<Value>,
}

const CREDIT: &str = "credit_transfer";
const DEBIT: &str = "direct_debit";
const UTILITIES: &str = "utilities";
const ERRORS: &str = "errors";

fn data(group: &str) -> Vec<(Value, Value)> {
    let (cases, fixtures) = match group {
        CREDIT => (
            include_str!("../../../conformance/cases/credit_transfer.json"),
            include_str!("../../../conformance/fixtures/credit_transfer.json"),
        ),
        DEBIT => (
            include_str!("../../../conformance/cases/direct_debit.json"),
            include_str!("../../../conformance/fixtures/direct_debit.json"),
        ),
        UTILITIES => (
            include_str!("../../../conformance/cases/utilities.json"),
            include_str!("../../../conformance/fixtures/utilities.json"),
        ),
        ERRORS => (
            include_str!("../../../conformance/cases/errors.json"),
            include_str!("../../../conformance/fixtures/errors.json"),
        ),
        _ => panic!("Unknown test group"),
    };
    let cases: Cases = serde_json::from_str(cases).expect("case file");
    let fixtures: Cases = serde_json::from_str(fixtures).expect("fixture file");
    assert_eq!(cases.cases.len(), fixtures.cases.len());
    cases
        .cases
        .into_iter()
        .map(|case| {
            let fixture = fixtures
                .cases
                .iter()
                .find(|f| f["id"] == case["id"])
                .expect("fixture for case");
            (case, fixture["out"].clone())
        })
        .collect()
}

fn entry(group: &str, id: &str) -> (Value, Value) {
    data(group)
        .into_iter()
        .find(|(case, _)| case["id"] == id)
        .expect("named fixture")
}

fn required<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key]
        .as_str()
        .unwrap_or_else(|| panic!("Missing test field {key}"))
}

fn either<'a>(value: &'a Value, direct: &str, facade: &str) -> Option<&'a str> {
    value[direct].as_str().or_else(|| value[facade].as_str())
}

fn header(case: &Value) -> GroupHeader {
    let input = &case["group_header"];
    let timestamp = SepaDateTime::from_utc(2026, 6, 15, 10, 30, 0).expect("fixed time");
    let mut group = GroupHeader::new(
        required(input, "message_id"),
        required(input, "initiating_party_name"),
    )
    .with_creation_date_time(timestamp);
    group.initiating_party_id = input["initiating_party_id"].as_str().map(str::to_owned);
    group.initiating_party_scheme = input["initiating_party_scheme"].as_str().map(str::to_owned);
    group.issuer = input["issuer"].as_str().map(str::to_owned);
    group.creation_date_time_format = input["creation_date_time_format"].as_str().map(str::to_owned);
    group
}

fn profile(case: &Value) -> BankProfileOptions {
    BankProfileOptions::default()
        .with_omit_group_header_control_sum(case["omit_group_header_control_sum"] == true)
        .with_omit_agent_if_bic_missing(case["omit_agent_if_bic_missing"] == true)
}

fn case_format(case: &Value) -> MessageFormat {
    MessageFormat::parse(required(case, "pain_format")).expect("case format")
}

fn address(input: &Value, origin: bool) -> PostalAddress {
    let mut address = PostalAddress::default();
    let prefix = if origin { "origin_" } else { "" };
    let get = |field: &str| input[format!("{prefix}{field}")].as_str().map(str::to_owned);
    address.country = get("country");
    address.street_name = get("street_name");
    address.building_number = get("building_number");
    address.floor_number = get("floor_number");
    address.post_code = get("post_code");
    address.town_name = get("town_name");
    address.address_lines = input["postal_address"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|line| line.as_str().expect("address line").to_owned())
        .collect();
    address
}

fn remittance(input: &Value) -> Remittance {
    let mut remittance = Remittance::default();
    remittance.unstructured =
        either(input, "remittance_information", "remittanceInformation").map(str::to_owned);
    remittance.creditor_reference = input["creditor_reference"].as_str().map(str::to_owned);
    remittance.issuer = input["creditor_reference_type"].as_str().map(str::to_owned);
    remittance
}

fn amount(input: &Value) -> Amount {
    Amount::from_cents(input["amount"].as_u64().expect("test cents")).expect("positive amount")
}

fn fixture_date(date: &str) -> SepaDate {
    SepaDate::parse_flexible(date).expect("fixture date")
}

fn credit_payment(p: &Value) -> CreditTransferPaymentInfo {
    let mut payment = CreditTransferPaymentInfo::new(
        required(p, "id"),
        either(p, "origin_name", "debtorName").expect("debtor name"),
        either(p, "origin_iban", "debtorAccountIBAN").expect("debtor account"),
    );
    if let Some(bic) = either(p, "origin_bic", "debtorAgentBIC") {
        payment = payment.with_bic(bic);
    }
    if let Some(date) = either(p, "due_date", "dueDate") {
        payment = payment.with_due_date(fixture_date(date));
    }
    if let Some(batch) = p["batch_booking"].as_bool() {
        payment = payment.with_batch_booking(batch);
    }
    if let Some(priority) = p["instruction_priority"].as_str() {
        payment =
            payment.with_instruction_priority(InstructionPriority::parse(priority).expect("case priority"));
    }
    if let Some(code) = p["local_instrument_code"].as_str() {
        payment = payment.with_local_instrument(LocalInstrument::Code(
            LocalInstrumentCode::parse(code).expect("case code"),
        ));
    } else if let Some(proprietary) = p["local_instrument_proprietary"].as_str() {
        payment = payment.with_local_instrument(LocalInstrument::Proprietary(proprietary.into()));
    }
    if let Some(value) = p["category_purpose_code"].as_str() {
        payment = payment.with_category_purpose(value);
    }
    if let Some(value) = p["origin_party_id"].as_str() {
        payment = payment.with_origin_party_id(value);
    }
    if let Some(value) = p["origin_party_scheme"].as_str() {
        payment = payment.with_origin_party_scheme(value);
    }
    if let Some(value) = p["origin_currency"].as_str() {
        payment = payment.with_origin_currency(value);
    }
    payment
}

fn credit_transfer(t: &Value) -> CreditTransferTransaction {
    let mut transfer = CreditTransferTransaction::new(
        amount(t),
        either(t, "name", "creditorName").expect("creditor name"),
        either(t, "iban", "creditorIban").expect("creditor account"),
    )
    .with_postal_address(address(t, false))
    .with_remittance(remittance(t));
    if let Some(value) = either(t, "bic", "creditorBic") {
        transfer = transfer.with_bic(value);
    }
    if let Some(value) = t["instruction_id"].as_str() {
        transfer = transfer.with_instruction_id(value);
    }
    if let Some(value) = t["end_to_end_id"].as_str() {
        transfer = transfer.with_end_to_end_id(value);
    }
    if let Some(value) = t["uetr"].as_str() {
        transfer = transfer.with_uetr(value);
    }
    if let Some(value) = t["currency"].as_str() {
        transfer = transfer.with_currency(value);
    }
    if let Some(value) = t["service_level_code"].as_str() {
        transfer = transfer.with_service_level(ServiceLevel::parse(value).expect("fixture service level"));
    }
    if let Some(value) = t["local_instrument_code"].as_str() {
        transfer = transfer.with_local_instrument(LocalInstrument::Code(
            LocalInstrumentCode::parse(value).expect("fixture instrument"),
        ));
    }
    if let Some(value) = t["category_purpose_code"].as_str() {
        transfer = transfer.with_category_purpose(value);
    }
    if let Some(value) = t["purpose_code"].as_str() {
        transfer = transfer.with_purpose(value);
    }
    transfer
}

fn debit_payment(p: &Value) -> DirectDebitPaymentInfo {
    let mut payment = DirectDebitPaymentInfo::new(
        required(p, "id"),
        either(p, "origin_name", "creditorName").expect("creditor name"),
        either(p, "origin_iban", "creditorAccountIBAN").expect("creditor account"),
    )
    .with_postal_address(address(p, true));
    if let Some(bic) = either(p, "origin_bic", "creditorAgentBIC") {
        payment = payment.with_bic(bic);
    }
    if let Some(date) = either(p, "due_date", "dueDate") {
        payment = payment.with_due_date(fixture_date(date));
    }
    if let Some(batch) = p["batch_booking"].as_bool() {
        payment = payment.with_batch_booking(batch);
    }
    if let Some(priority) = p["instruction_priority"].as_str() {
        payment = payment
            .with_instruction_priority(InstructionPriority::parse(priority).expect("fixture priority"));
    }
    if let Some(value) = either(p, "creditor_id", "creditorId") {
        payment = payment.with_creditor_id(value);
    }
    if let Some(value) = either(p, "sequence_type", "seqType") {
        payment = payment.with_sequence_type(SequenceType::parse(value).expect("fixture sequence"));
    }
    if let Some(value) = p["local_instrument_code"].as_str() {
        payment =
            payment.with_local_instrument(LocalInstrumentCode::parse(value).expect("fixture instrument"));
    }
    payment
}

fn debit_transfer(t: &Value) -> DirectDebitTransaction {
    let mut amendment =
        MandateAmendment::default().with_amended_debtor_account(t["amended_debtor_account"] == true);
    amendment.original_mandate_id = t["original_mandate_id"].as_str().map(str::to_owned);
    amendment.original_debtor_iban = t["original_debtor_iban"].as_str().map(str::to_owned);
    let mut transfer = DirectDebitTransaction::new(
        amount(t),
        either(t, "name", "debtorName").expect("debtor name"),
        either(t, "iban", "debtorIban").expect("debtor account"),
    )
    .with_postal_address(address(t, false))
    .with_remittance(remittance(t))
    .with_amendment(amendment);
    if let Some(value) = either(t, "bic", "debtorBic") {
        transfer = transfer.with_bic(value);
    }
    if let Some(value) = t["instruction_id"].as_str() {
        transfer = transfer.with_instruction_id(value);
    }
    if let Some(value) = t["end_to_end_id"].as_str() {
        transfer = transfer.with_end_to_end_id(value);
    }
    if let Some(value) = t["uetr"].as_str() {
        transfer = transfer.with_uetr(value);
    }
    if let Some(value) = either(t, "mandate_id", "debtorMandate") {
        transfer = transfer.with_mandate_id(value);
    }
    if let Some(value) = either(t, "mandate_sign_date", "debtorMandateSignDate") {
        transfer = transfer.with_mandate_sign_date(fixture_date(value));
    }
    if let Some(value) = t["ultimate_debtor_name"].as_str() {
        transfer = transfer.with_ultimate_debtor(value);
    }
    transfer
}

fn direct_credit(case: &Value) -> CreditTransferFile {
    let mut file = CreditTransferFile::new(header(case))
        .with_format(case_format(case))
        .with_bank_profile(profile(case))
        .with_schema_location(case["with_schema_location"] != false);
    if case["disable_sanitizer"] == true {
        file = file.with_sanitizer(Sanitizer::disabled());
    }
    for p in case["payments"].as_array().expect("credit payment blocks") {
        let mut payment = credit_payment(p);
        for t in p["transfers"].as_array().expect("transfers") {
            payment.add_transfer(credit_transfer(t));
        }
        file.add_payment_info(payment).expect("payment limit");
    }
    file
}

fn direct_debit(case: &Value) -> DirectDebitFile {
    let mut file = DirectDebitFile::new(header(case))
        .with_format(case_format(case))
        .with_bank_profile(profile(case));
    for p in case["payments"].as_array().expect("debit payment blocks") {
        let mut payment = debit_payment(p);
        for t in p["transfers"].as_array().expect("transfers") {
            payment.add_transfer(debit_transfer(t));
        }
        file.add_payment_info(payment).expect("payment limit");
    }
    file
}

fn render(case: &Value) -> Result<String, SepaError> {
    match required(case, "fn") {
        "credit_transfer" => direct_credit(case).as_xml(),
        "direct_debit" => direct_debit(case).as_xml(),
        "credit_transfer_facade" | "credit_transfer_facade_failed_render_retry" => {
            let mut builder = CreditTransferBuilder::with_settings(
                header(case),
                case_format(case),
                profile(case),
                Limits::default(),
                Sanitizer::default(),
            );
            builder.set_today(fixture_date("2026-06-15"))?;
            if let Some(payments) = case["payments"].as_object() {
                for (name, p) in payments {
                    builder.add_payment_info(name, credit_payment(&p["info"]))?;
                    for t in p["transfers"].as_array().expect("facade transfers") {
                        builder.add_transfer(name, credit_transfer(t))?;
                    }
                }
            } else {
                builder.add_payment_info("retry", credit_payment(&case["payment_info"]))?;
                assert_eq!(
                    builder.as_xml(),
                    Err(SepaError::EmptyPaymentBlock { payment_index: 0 })
                );
                builder.add_transfer("retry", credit_transfer(&case["transfer"]))?;
            }
            let xml = builder.as_xml()?.to_owned();
            assert_eq!(builder.as_xml()?, xml);
            Ok(xml)
        }
        "direct_debit_facade" => {
            let mut builder = DirectDebitBuilder::with_settings(
                header(case),
                case_format(case),
                profile(case),
                Limits::default(),
                Sanitizer::default(),
            );
            builder.set_today(fixture_date("2026-06-15"))?;
            for (name, p) in case["payments"].as_object().expect("facade payments") {
                builder.add_payment_info(name, debit_payment(&p["info"]))?;
                for t in p["transfers"].as_array().expect("facade transfers") {
                    builder.add_transfer(name, debit_transfer(t))?;
                }
            }
            let xml = builder.as_xml()?.to_owned();
            assert_eq!(builder.as_xml()?, xml);
            Ok(xml)
        }
        other => panic!("Unexpected case function {other}"),
    }
}

fn expected_missing(field: &'static str, transaction_index: Option<usize>) -> SepaError {
    SepaError::MissingRequiredField {
        field,
        payment_index: Some(0),
        transaction_index,
    }
}

fn compare_render(case: &Value, fixture: &Value) {
    let id = required(case, "id");
    let expected = required(fixture, "xml");
    let rendered = render(case);
    match id {
        "sct-empty-bic-string-php-quirk" => assert_eq!(rendered, Err(SepaError::InvalidBic)),
        "sdd-empty-payment-block-php-bug" => {
            assert_eq!(rendered, Err(SepaError::EmptyPaymentBlock { payment_index: 0 }))
        }
        "sdd-missing-mandate-id-php-bug" => assert_eq!(rendered, Err(expected_missing("MndtId", Some(0)))),
        _ => {
            let xml = rendered.unwrap_or_else(|error| panic!("{id}: {error}"));
            match id {
                "sct-group-header-org-id-both-php-order-bug" => {
                    let issuer = "              <Issr>KBO-BCE</Issr>\n";
                    let corrected = expected.replace(issuer, "").replace(
                        "              </SchmeNm>\n",
                        &format!("              </SchmeNm>\n{issuer}"),
                    );
                    assert_eq!(xml, corrected);
                }
                "sct-facade-failed-render-retry-php-bug" => {
                    let duplicate = expected
                        .match_indices("    <PmtInf>\n")
                        .nth(1)
                        .expect("duplicate payment block")
                        .0;
                    let close = expected
                        .find("  </CstmrCdtTrfInitn>\n")
                        .expect("initiation close");
                    assert_eq!(xml, format!("{}{}", &expected[..duplicate], &expected[close..]));
                }
                "sct-creditor-structured-only-and-zero-address-php-quirk" => {
                    assert_eq!(xml.matches("<PstlAdr>").count(), 2);
                    assert_eq!(xml.matches("<BldgNb>0</BldgNb>").count(), 2);
                    assert_eq!(xml.matches("<Flr>0</Flr>").count(), 2);
                    assert!(xml.contains("<StrtNm>Placeholder Lane</StrtNm>"));
                }
                "sdd-debtor-zero-building-floor-php-quirk" => {
                    assert_eq!(xml.matches("<BldgNb>0</BldgNb>").count(), 2);
                    assert_eq!(xml.matches("<Flr>0</Flr>").count(), 1);
                }
                "sdd-amendment-both-php-order-bug" => {
                    let original = "              <OrgnlMndtId>MNDT-OLD-002</OrgnlMndtId>\n";
                    let corrected = expected.replace(original, "").replace(
                        "              <OrgnlDbtrAcct>\n",
                        &format!("{original}              <OrgnlDbtrAcct>\n"),
                    );
                    assert_eq!(xml, corrected);
                }
                "sdd-pain00800302-amendment-smnda-php-bug" => {
                    let corrected = expected
                        .replace("OrgnlDbtrAcct", "OrgnlDbtrAgt")
                        .replace(
                            "<Id>\n                  <Othr>",
                            "<FinInstnId>\n                  <Othr>",
                        )
                        .replace(
                            "</Othr>\n                </Id>",
                            "</Othr>\n                </FinInstnId>",
                        );
                    assert_eq!(xml, corrected);
                }
                _ => assert_eq!(xml, expected, "{id}"),
            }
            let baseline = validate_xml(&xml, ValidationMode::Iso20022).expect("rendered XML");
            assert_eq!(
                baseline.valid,
                !id.ends_with("dk-profile") && id != "sdd-bank-profile-omit-ctrl-sum-and-agents",
                "{id}: {:?}",
                baseline.errors
            );
        }
    }
}

fn check(group: &str, id: &str) {
    let (case, fixture) = entry(group, id);
    compare_render(&case, &fixture);
}

#[test]
fn format_parse() {
    for (case, fixture) in data(UTILITIES)
        .into_iter()
        .filter(|(case, _)| case["fn"] == "message_format_parse")
    {
        let result = &fixture["result"];
        let format = MessageFormat::parse(required(&case, "input")).expect("format");
        assert_eq!(format.message_name(), required(result, "message_name"));
        assert_eq!(format.message_type(), required(result, "type"));
        assert_eq!(json!(format.sub_type()), result["sub_type"]);
        assert_eq!(json!(format.variant()), result["variant"]);
        assert_eq!(json!(format.version()), result["version"]);
        assert_eq!(format.is_supported(), result["is_supported"] == true);
        assert_eq!(format.is_credit_transfer(), result["is_credit_transfer"] == true);
        assert_eq!(format.is_direct_debit(), result["is_direct_debit"] == true);
    }
    let (_, fixture) = entry(UTILITIES, "format-supported-list");
    assert_eq!(json!(MessageFormat::supported()), fixture["result"]["supported"]);
    assert_eq!(
        MessageFormat::default_credit_transfer().message_name(),
        fixture["result"]["defaults"]["SCT"]
    );
    assert_eq!(
        MessageFormat::default_direct_debit().message_name(),
        fixture["result"]["defaults"]["SDD"]
    );

    let (mut case, _) = entry(CREDIT, "sct-default-pain00100109-basic");
    case["pain_format"] = json!("PAIN.001.001.09");
    assert_eq!(render(&case), Err(SepaError::UnsupportedMessageFormat));
    case["pain_format"] = json!("pain.001.001.99");
    assert_eq!(render(&case), Err(SepaError::UnsupportedMessageFormat));
}

#[test]
fn format_credit_transfer_versions() {
    let mut formats = Vec::new();
    for (case, fixture) in data(CREDIT) {
        compare_render(&case, &fixture);
        formats.push(case["pain_format"].as_str().expect("format").to_owned());
    }
    assert!(
        MessageFormat::supported()
            .iter()
            .filter(|f| f.starts_with("pain.001."))
            .all(|f| formats.iter().any(|actual| actual == f))
    );
}

#[test]
fn format_direct_debit_versions() {
    let mut formats = Vec::new();
    for (case, fixture) in data(DEBIT) {
        compare_render(&case, &fixture);
        formats.push(case["pain_format"].as_str().expect("format").to_owned());
    }
    assert!(
        MessageFormat::supported()
            .iter()
            .filter(|f| f.starts_with("pain.008."))
            .all(|f| formats.iter().any(|actual| actual == f))
    );
}

#[test]
fn format_schema_location() {
    check(CREDIT, "sct-default-pain00100109-basic");
    check(CREDIT, "sct-without-schema-location");
}

#[test]
fn group_header_core() {
    check(CREDIT, "sct-multi-payment-blocks-and-batch-booking");
    check(CREDIT, "sct-custom-creation-datetime-format");
}

#[test]
fn group_header_initiating_party_id() {
    check(CREDIT, "sct-group-header-org-id-scheme");
    check(CREDIT, "sct-group-header-org-id-issuer");
    check(CREDIT, "sct-group-header-org-id-both-php-order-bug");
    check(DEBIT, "sdd-group-header-org-id-and-issuer");
}

#[test]
fn group_header_omit_control_sum() {
    check(CREDIT, "sct-bank-profile-omit-ctrl-sum");
    check(DEBIT, "sdd-bank-profile-omit-ctrl-sum-and-agents");
}

#[test]
fn payment_info_core() {
    check(CREDIT, "sct-default-pain00100109-basic");
    check(CREDIT, "sct-multi-payment-blocks-and-batch-booking");
    check(DEBIT, "sdd-default-pain00800109-core-frst");
}

#[test]
fn payment_info_batch_booking() {
    check(CREDIT, "sct-multi-payment-blocks-and-batch-booking");
    check(DEBIT, "sdd-sequence-types-and-b2b");
}

#[test]
fn payment_info_execution_and_collection_date() {
    check(CREDIT, "sct-pain00100103-legacy");
    check(CREDIT, "sct-pain00100108-reqd-exctn-dt-wrapped");
    check(CREDIT, "sct-facade-default-due-date");
    check(DEBIT, "sdd-facade-default-due-date");
}

#[test]
fn payment_info_instruction_priority() {
    check(CREDIT, "sct-payment-type-priority-local-category-origin-id");
    check(CREDIT, "sct-pain00100203-variant2");
    check(DEBIT, "sdd-sequence-types-and-b2b");
}

#[test]
fn payment_info_category_purpose() {
    check(CREDIT, "sct-payment-type-priority-local-category-origin-id");
}

#[test]
fn payment_info_origin_party_id() {
    check(CREDIT, "sct-payment-type-priority-local-category-origin-id");
}

#[test]
fn payment_info_origin_account_currency() {
    check(CREDIT, "sct-default-pain00100109-basic");
    check(CREDIT, "sct-payment-type-priority-local-category-origin-id");
}

#[test]
fn payment_info_creditor_postal_address() {
    check(DEBIT, "sdd-creditor-and-debtor-addresses-and-ultimate-debtor");
    check(DEBIT, "sdd-pain00800202-variant2");
    check(DEBIT, "sdd-debtor-zero-building-floor-php-quirk");
}

#[test]
fn payment_info_creditor_scheme_id() {
    check(DEBIT, "sdd-default-pain00800109-core-frst");
}

#[test]
fn agent_bic_and_bicfi() {
    check(CREDIT, "sct-pain00100103-legacy");
    check(CREDIT, "sct-pain00100104");
    check(DEBIT, "sdd-pain00800102-legacy");
    check(DEBIT, "sdd-pain00800103");
}

#[test]
fn credit_transfer_transaction() {
    check(CREDIT, "sct-default-pain00100109-basic");
    check(CREDIT, "sct-creditor-structured-address-v9");
    check(CREDIT, "sct-pain00100108-reqd-exctn-dt-wrapped");
}

#[test]
fn credit_transfer_purpose_code() {
    check(CREDIT, "sct-payment-type-priority-local-category-origin-id");
}

#[test]
fn credit_transfer_postal_address() {
    check(CREDIT, "sct-creditor-structured-address-v9");
    check(CREDIT, "sct-creditor-structured-only-and-zero-address-php-quirk");
    check(CREDIT, "sct-pain00100103-legacy");
    check(CREDIT, "sct-pain00100203-variant2");
}

#[test]
fn direct_debit_transaction() {
    check(DEBIT, "sdd-default-pain00800109-core-frst");
    check(DEBIT, "sdd-pain00800108-uetr-and-flr");
    check(DEBIT, "sdd-pain00800102-legacy");
}

#[test]
fn direct_debit_postal_address() {
    check(DEBIT, "sdd-creditor-and-debtor-addresses-and-ultimate-debtor");
    check(DEBIT, "sdd-debtor-zero-building-floor-php-quirk");
    check(DEBIT, "sdd-pain00800108-uetr-and-flr");
    check(DEBIT, "sdd-pain00800202-variant2");
}

#[test]
fn direct_debit_ultimate_debtor() {
    check(DEBIT, "sdd-creditor-and-debtor-addresses-and-ultimate-debtor");
}

#[test]
fn direct_debit_amendments() {
    check(DEBIT, "sdd-amendment-original-mandate-id");
    check(DEBIT, "sdd-amendment-smnda-account-change");
    check(DEBIT, "sdd-amendment-both-php-order-bug");
    check(DEBIT, "sdd-pain00800302-amendment-smnda-php-bug");
}

#[test]
fn remittance_unstructured() {
    check(CREDIT, "sct-default-pain00100109-basic");
    check(DEBIT, "sdd-default-pain00800109-core-frst");
}

#[test]
fn remittance_structured_scor() {
    check(CREDIT, "sct-structured-remittance-scor-with-issuer");
    check(CREDIT, "sct-structured-remittance-scor-no-issuer");
    check(DEBIT, "sdd-structured-remittance-scor");
}

#[test]
fn builder_convenience_api() {
    check(CREDIT, "sct-facade-defaults-and-idempotency");
    check(CREDIT, "sct-facade-default-due-date");
    check(CREDIT, "sct-facade-failed-render-retry-php-bug");
    check(DEBIT, "sdd-facade-defaults-and-idempotency");
    check(DEBIT, "sdd-facade-default-due-date");
}

#[test]
fn group_header_test_flag() {
    let (case, fixture) = entry(UTILITIES, "group-header-test-flag-metadata");
    let header = GroupHeader::new(required(&case, "message_id"), required(&case, "name"));
    assert_eq!(json!(header.is_test()), fixture["result"]["default_is_test"]);
    assert_eq!(
        json!(header.with_test(true).is_test()),
        fixture["result"]["explicit_true_is_test"]
    );
}

#[test]
fn payment_info_local_instrument() {
    check(CREDIT, "sct-payment-type-priority-local-category-origin-id");
    check(DEBIT, "sdd-default-pain00800109-core-frst");
    check(DEBIT, "sdd-sequence-types-and-b2b");
    let (mut case, _) = entry(CREDIT, "sct-pain00100203-variant2");
    let (mut debit, _) = entry(DEBIT, "sdd-pain00800202-variant2");
    debit["payments"][0]["local_instrument_code"] = json!("COR1");
    assert!(
        !validate_xml(
            &render(&debit).expect("render legacy debit"),
            ValidationMode::Iso20022
        )
        .expect("legacy schema validation")
        .valid
    );
    case["payments"][0]["local_instrument_proprietary"] = json!("BANK");
    assert_eq!(
        render(&case),
        Err(SepaError::SchemaIncompatibility {
            rule: "local_instrument_not_supported",
            payment_index: Some(0),
            transaction_index: None,
        })
    );
}

#[test]
fn payment_info_sequence_type() {
    check(DEBIT, "sdd-sequence-types-and-b2b");
    assert_eq!(SequenceType::parse("RPRE"), Err(SepaError::InvalidSequenceType));
    let (_, fixture) = entry(DEBIT, "sdd-default-pain00800109-core-frst");
    let xml = required(&fixture, "xml").replace("<SeqTp>FRST</SeqTp>", "<SeqTp>RPRE</SeqTp>");
    assert!(
        validate_xml(&xml, ValidationMode::Iso20022)
            .expect("base rules")
            .valid
    );
    assert!(
        !validate_xml(&xml, ValidationMode::StrictEpc)
            .expect("strict rules")
            .valid
    );
}

#[test]
fn agent_bic_optional() {
    check(CREDIT, "sct-iban-only-notprovided");
    check(CREDIT, "sct-iban-only-omit-agents-dk-profile");
    check(CREDIT, "sct-empty-bic-string-php-quirk");
    check(DEBIT, "sdd-iban-only-notprovided");
    check(DEBIT, "sdd-bank-profile-omit-ctrl-sum-and-agents");
    let (mut case, _) = entry(CREDIT, "sct-pain00100303-variant3");
    case["payments"][0]["transfers"][0]["bic"] = Value::Null;
    let xml = render(&case).expect("optional creditor agent");
    assert!(!xml.contains("<CdtrAgt>"));
    case["pain_format"] = json!("pain.001.002.03");
    assert_eq!(
        render(&case),
        Err(SepaError::SchemaIncompatibility {
            rule: "agent_requires_bic",
            payment_index: Some(0),
            transaction_index: None,
        })
    );
}

#[test]
fn credit_transfer_tx_payment_type() {
    check(CREDIT, "sct-payment-type-priority-local-category-origin-id");
    let (mut case, _) = entry(CREDIT, "sct-pain00100203-variant2");
    case["payments"][0]["transfers"][0]["local_instrument_code"] = json!("CORE");
    assert_eq!(
        render(&case),
        Err(SepaError::SchemaIncompatibility {
            rule: "local_instrument_not_supported",
            payment_index: Some(0),
            transaction_index: Some(0),
        })
    );
}

#[test]
fn value_amount() {
    let (case, fixture) = entry(UTILITIES, "amount-format-boundaries");
    let amounts = case["amounts"].as_array().expect("fixture amounts");
    for amount in amounts {
        let cents = amount.as_u64().expect("minor units");
        assert_eq!(format_cents(cents), fixture["result"][cents.to_string()]);
    }
    assert_eq!(Amount::from_cents(0), Err(SepaError::InvalidAmount));
    assert_eq!(Amount::from_cents(MAX_CENTS + 1), Err(SepaError::InvalidAmount));
    check(CREDIT, "sct-multi-payment-blocks-and-batch-booking");
}

#[test]
fn sanitization_default() {
    for (case, fixture) in data(UTILITIES)
        .into_iter()
        .filter(|(case, _)| case["fn"] == "sanitize")
    {
        assert_eq!(
            default_sanitize(required(&case, "input")),
            fixture["result"],
            "{}",
            case["id"]
        );
    }
}

#[test]
fn sanitization_custom() {
    let (case, fixture) = entry(UTILITIES, "sanitize-custom-and-disabled-and-reset");
    for (mode, strategy) in [
        ("default", Sanitizer::default()),
        ("custom", Sanitizer::custom(|value| value.to_ascii_uppercase())),
        ("disabled", Sanitizer::disabled()),
        ("reset", Sanitizer::default_sepa()),
    ] {
        assert_eq!(
            strategy
                .apply_checked(required(&case, "input"), "Nm", 1024)
                .expect("legal text"),
            fixture["result"][mode]
        );
    }
    check(CREDIT, "sct-xml-escaping-with-sanitizer-disabled");
}

#[test]
fn validation_transfer_file() {
    check(DEBIT, "sdd-empty-payment-block-php-bug");
    check(DEBIT, "sdd-missing-mandate-id-php-bug");
    for (case, fixture) in data(ERRORS) {
        assert_eq!(fixture["ok"], false, "{}", case["id"]);
        let scenario = required(&case, "scenario");
        let input = case["input"].as_str().unwrap_or_default();
        let mut credit = CreditTransferBuilder::new("MSG-001", "Example Corp");
        let empty_payment = || CreditTransferPaymentInfo::new("PMT-001", "Example Corp", "BE00000000000000");
        let transfer = || {
            CreditTransferTransaction::new(
                Amount::from_cents(500).expect("positive"),
                "Jane Van Placeholder",
                "BE00000000000001",
            )
        };
        match scenario {
            "invalid_message_format" => {
                assert_eq!(MessageFormat::parse(input), Err(SepaError::InvalidMessageFormat))
            }
            "invalid_payment_method" => {
                assert_eq!(PaymentMethod::parse(input), Err(SepaError::InvalidPaymentMethod));
                assert_eq!(
                    empty_payment().set_payment_method(PaymentMethod::Dd),
                    Err(SepaError::InvalidPaymentMethod)
                );
            }
            "invalid_local_instrument_code" => assert_eq!(
                LocalInstrumentCode::parse(input),
                Err(SepaError::InvalidLocalInstrument)
            ),
            "invalid_instruction_priority" => assert_eq!(
                InstructionPriority::parse(input),
                Err(SepaError::InvalidInstructionPriority)
            ),
            "invalid_tx_service_level" => {
                assert_eq!(ServiceLevel::parse(input), Err(SepaError::InvalidServiceLevel))
            }
            "empty_transfer_file" => assert_eq!(credit.validate(), Err(SepaError::EmptyTransferFile)),
            "sct_empty_payment_block" => {
                credit
                    .add_payment_info("batch", empty_payment())
                    .expect("add payment");
                assert_eq!(
                    credit.validate(),
                    Err(SepaError::EmptyPaymentBlock { payment_index: 0 })
                );
            }
            // The incompatible transfer is rejected by the Rust compiler. See CreditTransferPaymentInfo's compile-fail doctest.
            "sct_wrong_transfer_type" => {
                let _: fn(&mut CreditTransferPaymentInfo, CreditTransferTransaction) =
                    CreditTransferPaymentInfo::add_transfer;
            }
            "sdd_missing_sequence_type" | "sdd_missing_creditor_id" | "sdd_missing_mandate_sign_date" => {
                let (mut case, _) = entry(DEBIT, "sdd-default-pain00800109-core-frst");
                let p = &mut case["payments"][0];
                let expected = match scenario {
                    "sdd_missing_sequence_type" => {
                        p["sequence_type"] = Value::Null;
                        expected_missing("SeqTp", None)
                    }
                    "sdd_missing_creditor_id" => {
                        p["creditor_id"] = Value::Null;
                        expected_missing("CdtrSchmeId", None)
                    }
                    _ => {
                        p["transfers"][0]["mandate_sign_date"] = Value::Null;
                        expected_missing("DtOfSgntr", Some(0))
                    }
                };
                assert_eq!(render(&case), Err(expected));
            }
            "facade_duplicate_payment" => {
                credit
                    .add_payment_info("batch1", empty_payment())
                    .expect("add payment");
                assert_eq!(
                    credit.add_payment_info("batch1", empty_payment()),
                    Err(SepaError::DuplicatePaymentBlock)
                );
            }
            "facade_unknown_payment" => assert_eq!(
                credit.add_transfer("missing", transfer()),
                Err(SepaError::UnknownPaymentBlock)
            ),
            "facade_mutate_after_finalize" => {
                credit
                    .add_payment_info("batch", empty_payment())
                    .expect("add payment");
                credit.add_transfer("batch", transfer()).expect("add transfer");
                credit.as_xml().expect("finalize");
                assert_eq!(
                    credit.add_transfer("batch", transfer()),
                    Err(SepaError::AlreadyFinalized)
                );
            }
            "facade_invalid_due_date" => assert_eq!(
                SepaDate::parse_flexible("2026-02-31"),
                Err(SepaError::InvalidDate)
            ),
            "xsd_missing_file" => assert_eq!(
                validate_xml(
                    r#"<Document xmlns="urn:iso:std:iso:20022:tech:xsd:pain.001.001.99" />"#,
                    ValidationMode::Iso20022,
                ),
                Err(SepaError::UnsupportedMessageFormat)
            ),
            _ => panic!("Untested error scenario {scenario}"),
        }
    }
}

#[test]
fn validation_xsd() {
    for (case, fixture) in data(CREDIT).into_iter().chain(data(DEBIT)) {
        let id = required(&case, "id");
        let result =
            validate_xml(required(&fixture, "xml"), ValidationMode::Iso20022).expect("fixture XML parses");
        if id == "sct-facade-failed-render-retry-php-bug" {
            // XSD validates each block independently. This fixture has two transactions and declares one.
            assert_eq!(fixture["xsd_valid"], true);
            assert!(!result.valid);
            assert_eq!(result.errors.len(), 1);
            assert_eq!(result.errors[0].rule, "totals");
        } else {
            assert_eq!(
                json!(result.valid),
                fixture["xsd_valid"],
                "{id}: {:?}",
                result.errors
            );
        }
    }
}
