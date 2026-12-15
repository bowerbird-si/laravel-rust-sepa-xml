# Specification: SEPA XML payment file generation

This document specifies the observable behaviour of `laravel-rust-sepa-xml` (and its Go twin `laravel-go-sepa-xml`), an independent MIT-licensed implementation of ISO 20022 SEPA XML payment file generation reproducing the public behaviour of `digitick/sepa-xml` `3.2.0` (commit `1b876013bee9c49d9d9e61e6d17e195898a12037`, licensed under `LGPL-3.0-or-later`).

Implementers must work only from this specification, the public standards listed in §1, the upstream package's published documentation, and the generated conformance fixtures under `conformance/fixtures/`. Implementers must never read the upstream PHP source code or upstream PHP test suite.

## 1. Public specifications and references

1. **ISO 20022 Payments Initiation (`pain`) XML Schemas** — Published in the ISO 20022 Message Catalogue (`https://www.iso20022.org/iso-20022-message-definitions`):
   - **Customer Credit Transfer Initiation (`pain.001`)**: `pain.001.001.03` through `pain.001.001.10`, `pain.001.001.12`, plus European/STP variants `pain.001.002.03` and `pain.001.003.03`.
   - **Customer Direct Debit Initiation (`pain.008`)**: `pain.008.001.02` through `pain.008.001.11`, plus European/SDD variants `pain.008.002.02` and `pain.008.003.02`.
2. **EPC132-08** — *SEPA Credit Transfer Scheme Customer-to-PSP Implementation Guidelines* (European Payments Council). Defines SEPA constraints on `pain.001.001.09` (and historically `pain.001.001.03`): payment method `TRF`, service level `SEPA`, charge bearer `SLEV`, currency `EUR`, structured vs unstructured remittance, postal address rules, and field lengths.
3. **EPC130-08 & EPC131-08** — *SEPA Direct Debit Core* and *SEPA Direct Debit Business-to-Business (B2B) Scheme Customer-to-PSP Implementation Guidelines* (European Payments Council). Define SEPA constraints on `pain.008.001.08` (and historically `pain.008.001.02`): payment method `DD`, service level `SEPA`, local instruments `CORE`/`B2B`, sequence types (`FRST`, `RCUR`, `OOFF`, `FNAL`), creditor scheme identification, mandate information, and mandate amendments (`SMNDA`).
4. **EPC217-08** — *SEPA Requirements for an Extended Character Set (UNICODE Subset) Best Practices* and its accompanying *SEPA Conversion Table* (European Payments Council). Defines the SEPA Basic Latin character set and recommended transliteration principles from extended European Latin characters.
5. **EPC262-08** — *Creditor Identifier Overview* (European Payments Council). Defines the structure of the SEPA Creditor Identifier (`2!a` country code + `2!n` ISO/IEC 7064 MOD 97-10 check digits + `3!c` creditor business code + up to 28 national identifier characters).
6. **ISO 13616-1:2020** — International Bank Account Number (IBAN), pattern `[A-Z]{2}[0-9]{2}[A-Za-z0-9]{1,30}` in ISO 20022 `IBAN2007Identifier`.
7. **ISO 9362** — Business Identifier Code (BIC, 8 or 11 characters), `BICIdentifier` / `BICFIDec2014Identifier`.
8. **ISO 4217** — Three-letter currency codes (`ActiveOrHistoricCurrencyCode`, default `EUR`).
9. **ISO 3166-1 alpha-2** — Two-letter country codes (`CountryCode`, `[A-Z]{2}`).
10. **ISO 11649** — Structured Creditor Reference (`RF` creditor reference carried under `<CdtrRefInf>` with code `SCOR`).
11. **RFC 3339 / ISO 8601** — Date (`YYYY-MM-DD`, `ISODate`) and timestamp (`ISODateTime`) representations.
12. **RFC 9562 (formerly RFC 4122)** — Version 4 UUID (`UUIDv4Identifier`, lowercase hex `8-4-4-4-12` with version nibble `4` and variant `[89ab]`) used for SWIFT Unique End-to-End Transaction Reference (`<UETR>`).
13. **German Banking Industry Committee (DK) — *Anlage 3 zum DFÜ-Abkommen*** — Specifies the German bank profile options (omitting `<GrpHdr><CtrlSum>` and omitting `<DbtrAgt>`/`<CdtrAgt>` when no BIC is supplied).

## 2. Document architecture and message formats

A SEPA XML document is a UTF-8 XML 1.0 file with root element `<Document>` containing a single initiation root element:
- `<CstmrCdtTrfInitn>` for SEPA Credit Transfer (`pain.001`), or
- `<CstmrDrctDbtInitn>` for SEPA Direct Debit (`pain.008`).

Each initiation element contains:
1. One **Group Header** (`<GrpHdr>`) with message-level metadata and aggregate totals.
2. One or more **Payment Information** blocks (`<PmtInf>`), each representing a batch of payments from one debtor (credit transfer) or to one creditor (direct debit) with shared execution/collection date and payment parameters.
3. Within each `<PmtInf>`, one or more **Transaction** blocks (`<CdtTrfTxInf>` for credit transfers, `<DrctDbtTxInf>` for direct debits).

### 2.1 Message format parsing and version catalogue

A message format identifier has the syntax `<4 ASCII letters>.<3 ASCII digits>.<3 ASCII digits>.<2 ASCII digits>` (case-insensitive on syntax validation; the four segments represent message type, subtype, variant, and version, with leading zeros stripped on numeric segments). Any string not matching this four-part pattern is rejected with a validation error. The parsed message name and type preserve the input casing; credit-transfer (`type == "pain"` and `sub_type == 1`), direct-debit (`type == "pain"` and `sub_type == 8`), and supported-format checks compare against lowercase `"pain"` and the lowercase supported list (see fixture `format-parse-uppercase-case-insensitive`), whereas schema lookup lowercases the format name.

Supported message formats:
- **Credit Transfer (`pain.001`, 11 formats):**
  - Variant 1: `pain.001.001.03`, `pain.001.001.04`, `pain.001.001.05`, `pain.001.001.06`, `pain.001.001.07`, `pain.001.001.08`, `pain.001.001.09` (**default**), `pain.001.001.10`, `pain.001.001.12`.
  - Variants 2 and 3 (SEPA/STP subsets): `pain.001.002.03`, `pain.001.003.03`.
- **Direct Debit (`pain.008`, 12 formats):**
  - Variant 1: `pain.008.001.02`, `pain.008.001.03`, `pain.008.001.04`, `pain.008.001.05`, `pain.008.001.06`, `pain.008.001.07`, `pain.008.001.08`, `pain.008.001.09` (**default**), `pain.008.001.10`, `pain.008.001.11`.
  - Variants 2 and 3 (SEPA subsets): `pain.008.002.02`, `pain.008.003.02`.

The XML root `<Document>` element always carries:
- `xmlns="urn:iso:std:iso:20022:tech:xsd:<format>"` (using the format identifier as supplied, e.g. `urn:iso:std:iso:20022:tech:xsd:pain.001.001.09`),
- `xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"`, and
- when schema location output is enabled (the default): `xsi:schemaLocation="urn:iso:std:iso:20022:tech:xsd:<format> <format>.xsd"`.

Callers may opt out of `xsi:schemaLocation` for both credit transfer and direct debit files (some bank portals reject the attribute).

### 2.2 Version-gated XML differences

ISO 20022 schemas evolve across versions. The serializer gates elements strictly according to the target message format's `(subtype, variant, version)`:

| Feature | Credit Transfer (`pain.001`) | Direct Debit (`pain.008`) |
| --- | --- | --- |
| Financial institution BIC element name | `<BIC>` for variant 1 v3 and variants 2/3; `<BICFI>` for variant 1 v ≥ 4 | `<BIC>` for variant 1 v2 and variants 2/3; `<BICFI>` for variant 1 v ≥ 3 |
| Requested execution date `<ReqdExctnDt>` | Plain `<ReqdExctnDt>YYYY-MM-DD</ReqdExctnDt>` for variant 1 v < 8 and variants 2/3; wrapped `<ReqdExctnDt><Dt>YYYY-MM-DD</Dt></ReqdExctnDt>` for variant 1 v ≥ 8 | Not applicable (`<ReqdColltnDt>YYYY-MM-DD</ReqdColltnDt>` is always plain `ISODate`) |
| `<PmtId><UETR>` | Emitted only for variant 1 v ≥ 9 | Emitted only for variant 1 v ≥ 8 |
| `<PstlAdr><Flr>` (floor) | Emitted only for variant 1 v ≥ 9 | Emitted only for variant 1 v ≥ 8 |
| Structured `<PstlAdr>` (`StrtNm`, `BldgNb`, `PstCd`, `TwnNm`) | Variant 1 only; variants 2/3 permit only `<Ctry>` and `<AdrLine>` | Variant 1 only; variants 2/3 permit only `<Ctry>` and `<AdrLine>` |
| `<PmtTpInf><InstrPrty>` | Variant 1 only | Variant 1 only |

## 3. Group Header (`<GrpHdr>`)

`<GrpHdr>` is the first child of `<CstmrCdtTrfInitn>` or `<CstmrDrctDbtInitn>`. Its children appear in exact ISO 20022 XSD sequence order:

1. **`<MsgId>`** (required, `Max35Text`, 1–35 characters) — Unique message identification supplied by the caller. Not passed through the SEPA text sanitiser by default, but always XML-escaped.
2. **`<CreDtTm>`** (required, `ISODateTime`) — Creation timestamp. Defaults to the current UTC/local timestamp formatted in RFC 3339 (`YYYY-MM-DDTHH:MM:SS+HH:MM` or `Z`). Callers may supply an explicit timestamp and/or a custom ISO 8601 / RFC 3339 format pattern (e.g. without offset `YYYY-MM-DDTHH:MM:SS` for banks that reject timezone offsets).
3. **`<NbOfTxs>`** (required, `Max15NumericText`) — Total number of transactions across all `<PmtInf>` blocks in the document, encoded as an ASCII base-10 integer string.
4. **`<CtrlSum>`** (optional, `DecimalNumber`) — Aggregate sum of all transaction amounts across all `<PmtInf>` blocks, formatted as a locale-independent decimal string with two fractional digits (`0.00`). Emitted by default; suppressed when the bank-profile flag **omit group header control sum** is enabled (required by profiles such as German DK `pain.001.001.03`).
5. **`<InitgPty>`** (required) — Initiating party:
   - **`<Nm>`** (required, `Max70Text`) — Initiating party name, sanitised through the active text sanitiser.
   - **`<Id>`** (optional) — Emitted when an initiating party identifier is configured:
     - Wrapped as `<Id><OrgId><Othr>…</Othr></OrgId></Id>`.
     - Inside `<Othr>`, children appear in ISO 20022 `GenericOrganisationIdentification` XSD order:
       1. `<Id>` (`Max35Text`) — the initiating party identifier.
       2. `<SchmeNm>` (optional):
          - For credit transfers: emitted when an identification scheme code is set, as `<SchmeNm><Cd>{scheme}</Cd></SchmeNm>` (sanitised, 1–4 characters).
          - For direct debits: always emitted as `<SchmeNm><Prtry>SEPA</Prtry></SchmeNm>`.
       3. `<Issr>` (optional, `Max35Text`) — emitted when an issuer string is set.
     - **Documented divergence from PHP (`group-header.initiating-party-id`):** When both identification scheme code and issuer are set on a credit transfer, the PHP oracle emits `<Issr>` before `<SchmeNm>`, which fails ISO 20022 XSD validation. On credit transfer variants `pain.001.002.03` and `pain.001.003.03`, the PHP oracle emits raw text inside `<InitgPty><Id>` without `<OrgId><Othr>`, which also fails XSD validation. This implementation always emits the ISO 20022 XSD order (`<Id>`, `<SchmeNm>`, `<Issr>`) and wraps organisation identification in `<OrgId><Othr>` across all supported variants.

A group header also records an optional boolean **test-message metadata flag** (default `false`), inspectable on the model. No XML element is emitted for this flag, matching the PHP oracle.

## 4. Payment Information (`<PmtInf>`)

One or more `<PmtInf>` elements follow `<GrpHdr>`. Each payment block aggregates its own transaction count (`<NbOfTxs>`) and control sum (`<CtrlSum>`) from the transactions attached to it, and contributes both totals to `<GrpHdr>`.

### 4.1 Common `<PmtInf>` header elements (in XSD order)

1. **`<PmtInfId>`** (required, `Max35Text`) — Unique identifier for this payment block.
2. **`<PmtMtd>`** (required) — Fixed by document type: `TRF` for credit transfers, `DD` for direct debits. Attempting to set an incompatible payment method is rejected with a validation error.
3. **`<BtchBookg>`** (optional, boolean) — Emitted as `true` or `false` when explicitly set, and omitted when unset. (Note: in the high-level credit transfer convenience builder, batch booking defaults to `false` when not specified, whereas in direct debit it remains unset/omitted unless specified.)
4. **`<NbOfTxs>`** (required, `Max15NumericText`) — Number of transactions in this `<PmtInf>` block.
5. **`<CtrlSum>`** (required in SEPA, `DecimalNumber`) — Sum of transaction amounts in this `<PmtInf>` block formatted as `0.00`. Always emitted at payment-block level even when `<GrpHdr><CtrlSum>` is suppressed.
6. **`<PmtTpInf>`** (required) — Payment type information:
   - **`<InstrPrty>`** (optional, variant 1 only) — Instruction priority, case-insensitive input normalized to `NORM` or `HIGH`. Any other value is rejected with an invalid-argument error.
   - **`<SvcLvl><Cd>SEPA</Cd></SvcLvl>`** (always emitted).
   - **`<LclInstrm>`**:
     - For **credit transfers**: optional; emitted if a local instrument code (`CORE`, `B2B`, or `COR1`, case-insensitive normalized, other values rejected) is set as `<Cd>`, else if a local instrument proprietary string is set as `<Prtry>`.
     - For **direct debits**: always emitted; uses `<Cd>` with the configured local instrument code (`CORE`, `B2B`, or `COR1`), defaulting to `CORE` when unset.
   - **`<SeqTp>`** (**direct debits only**, required) — Sequence type: one of `FRST` (first of recurring), `RCUR` (recurring), `OOFF` (one-off), or `FNAL` (final of recurring).
   - **`<CtgyPurp><Cd>`** (**credit transfers only**, optional) — ISO 20022 External Category Purpose code (1–4 characters).

### 4.2 Credit Transfer `<PmtInf>` continuation elements (in XSD order)

7. **`<ReqdExctnDt>`** (required) — Requested execution date formatted as `YYYY-MM-DD` (default date format `Y-m-d`, configurable). For `pain.001` variant 1 version ≥ 8, wrapped as `<ReqdExctnDt><Dt>YYYY-MM-DD</Dt></ReqdExctnDt>`; for all other `pain.001` versions and variants, emitted as plain `<ReqdExctnDt>YYYY-MM-DD</ReqdExctnDt>`. Defaults to today's date when not explicitly supplied.
8. **`<Dbtr>`** (required) — Originating debtor:
   - **`<Nm>`** (required, `Max70Text`) — Debtor name, sanitised.
   - **`<Id>`** (optional, `pain.001` version ≥ 3) — Emitted when an originating organisation party identification is configured: `<Id><OrgId><Othr><Id>{sanitised_id}</Id>[<SchmeNm><Cd>{sanitised_scheme}</Cd></SchmeNm>]</Othr></OrgId></Id>`.
9. **`<DbtrAcct>`** (required) — Originating debtor account:
   - **`<Id><IBAN>{iban}</IBAN></Id>`** (required).
   - **`<Ccy>{currency}</Ccy>`** (optional, default `EUR`) — Emitted when account currency is non-empty.
10. **`<DbtrAgt>`** (conditional, see §4.4) — Originating debtor financial institution agent.
11. **`<ChrgBr>SLEV</ChrgBr>`** (always emitted).
12. **`<CdtTrfTxInf>`** (one or more, see §5.1).

### 4.3 Direct Debit `<PmtInf>` continuation elements (in XSD order)

7. **`<ReqdColltnDt>`** (required) — Requested collection date as plain `ISODate` (`YYYY-MM-DD`, configurable format). In the high-level convenience builder, defaults to 5 calendar days after the current date when omitted.
8. **`<Cdtr>`** (required) — Originating creditor:
   - **`<Nm>`** (required, `Max70Text`) — Creditor name, sanitised.
   - **`<PstlAdr>`** (optional, `pain.008` version ≥ 2) — Emitted when at least one supported postal address child is non-empty:
     - Variant 1: `<StrtNm>` (max 70, sanitised), `<BldgNb>` (max 16, sanitised), `<PstCd>` (max 16, sanitised), `<TwnNm>` (max 35, sanitised), `<Ctry>` (ISO 3166-1 alpha-2, uppercased).
     - Variants 2 and 3: `<Ctry>` only.
9. **`<CdtrAcct>`** (required) — Originating creditor account: `<Id><IBAN>{iban}</IBAN></Id>`. (No `<Ccy>` element is emitted on `<CdtrAcct>`.)
10. **`<CdtrAgt>`** (conditional, see §4.4) — Originating creditor financial institution agent.
11. **`<ChrgBr>SLEV</ChrgBr>`** (always emitted).
12. **`<CdtrSchmeId>`** (required) — SEPA Creditor Identifier:
    `<CdtrSchmeId><Id><PrvtId><Othr><Id>{sanitised_creditor_id}</Id><SchmeNm><Prtry>SEPA</Prtry></SchmeNm></Othr></PrvtId></Id></CdtrSchmeId>`.
13. **`<DrctDbtTxInf>`** (one or more, see §5.2).

### 4.4 Financial institution agent and IBAN-only flows (`<DbtrAgt>` / `<CdtrAgt>`)

Financial institution agent elements appear in four positions:
- Credit transfer payment block (`<PmtInf><DbtrAgt>`) and transaction (`<CdtTrfTxInf><CdtrAgt>`).
- Direct debit payment block (`<PmtInf><CdtrAgt>`) and transaction (`<DrctDbtTxInf><DbtrAgt>`).

Behaviour based on whether a BIC is supplied and whether the bank-profile flag **omit agent element if BIC missing** (default `false`) is set:
- **BIC present:** Emit `<Agent><FinInstnId><BIC>{bic}</BIC></FinInstnId></Agent>` or `<Agent><FinInstnId><BICFI>{bic}</BICFI></FinInstnId></Agent>` according to the version matrix in §2.2.
- **BIC absent, omit flag `false` (default):** Emit `<Agent><FinInstnId><Othr><Id>NOTPROVIDED</Id></Othr></FinInstnId></Agent>`.
- **BIC absent, omit flag `true`:** Omit the entire `<DbtrAgt>` / `<CdtrAgt>` wrapper element. (Note: base ISO 20022 XSDs require `<DbtrAgt>` and `<CdtrAgt>` at payment-block level and `<DbtrAgt>` at direct-debit transaction level; this flag is specifically for bank profiles such as German DK that use a relaxed profile schema. In `pain.001.003.03`, `<DbtrAgt>` allows `<BIC>` or `<Othr><Id>NOTPROVIDED</Id></Othr>`, while `<CdtrAgt>` is optional and only accepts `<BIC>` when present.)

## 5. Transactions

### 5.1 Credit Transfer Transaction (`<CdtTrfTxInf>`)

Children appear in exact ISO 20022 XSD sequence order:

1. **`<PmtId>`** (required):
   - **`<InstrId>`** (optional, `Max35Text`) — Instruction identifier, emitted when non-empty.
   - **`<EndToEndId>`** (required, `Max35Text`) — End-to-end identifier, sanitised. Defaults to the counterparty name when constructed directly without an explicit end-to-end identifier, or to `{payment_block_id}{zero_based_tx_index}` when added via the convenience builder without an explicit end-to-end identifier.
   - **`<UETR>`** (optional, `UUIDv4Identifier`, variant 1 v ≥ 9 only) — Emitted when a UUID/UETR is set on the transaction and the format is `pain.001` variant 1 version ≥ 9.
2. **`<PmtTpInf>`** (optional) — Emitted only if at least one transaction-level payment type field is set:
   - **`<SvcLvl><Cd>`** — Only `SEPA` is accepted (case-insensitive normalized; any other value is rejected with an invalid-argument error).
   - **`<LclInstrm>`** — `<Cd>` (`CORE`, `B2B`, or `COR1`, case-insensitive normalized; other values rejected) takes precedence over `<Prtry>`.
   - **`<CtgyPurp><Cd>`** — External category purpose code.
3. **`<Amt>`** (required) — `<Amt><InstdAmt Ccy="{currency}">{formatted_amount}</InstdAmt></Amt>`. Currency defaults to `EUR` and may be overridden per transaction.
4. **`<CdtrAgt>`** (conditional, see §4.4) — Creditor financial institution agent.
5. **`<Cdtr>`** (required) — Counterparty creditor:
   - **`<Nm>`** (required, `Max70Text`) — Creditor name, sanitised.
   - **`<PstlAdr>`** (optional) — Emitted when at least one supported postal address child is non-empty:
     - Variant 1 (in ISO 20022 `PostalAddress6`/`24`/`27` XSD order): `<StrtNm>` (max 70, sanitised), `<BldgNb>` (max 16, sanitised), `<Flr>` (max 70, sanitised, **variant 1 v ≥ 9 only**), `<PstCd>` (max 16, sanitised), `<TwnNm>` (max 35, sanitised), `<Ctry>` (2-letter country code), `<AdrLine>` (zero or more unstructured address lines, max 70 each, skipping empty entries).
     - Variants 2 and 3 (`PostalAddressSEPA`): `<Ctry>` and `<AdrLine>` only (up to 2 lines under SEPA variant schemas).
     - **Documented divergence from PHP (`credit-transfer.postal-address`):** In the PHP oracle, credit transfer `<PstlAdr>` is skipped entirely unless `<Ctry>` or `<AdrLine>` is also set, silently dropping structured fields (`StrtNm`, `BldgNb`, `Flr`, `PstCd`, `TwnNm`) supplied alone; additionally, PHP's `!empty()` check drops `"0"` for building or floor numbers. This implementation emits `<PstlAdr>` whenever any supported field is non-empty, and preserves `"0"` as a valid non-empty value.
6. **`<CdtrAcct>`** (required) — `<CdtrAcct><Id><IBAN>{iban}</IBAN></Id></CdtrAcct>`.
7. **`<Purp>`** (optional) — `<Purp><Cd>{purpose_code}</Cd></Purp>` when a non-empty ISO 20022 external purpose code is set.
8. **`<RmtInf>`** (optional, see §5.3) — Structured or unstructured remittance information.

### 5.2 Direct Debit Transaction (`<DrctDbtTxInf>`)

Children appear in exact ISO 20022 XSD sequence order:

1. **`<PmtId>`** (required):
   - **`<InstrId>`** (optional, `Max35Text`) — Instruction identifier, emitted when non-empty.
   - **`<EndToEndId>`** (required, `Max35Text`) — End-to-end identifier, sanitised (same fallback rules as §5.1).
   - **`<UETR>`** (optional, `UUIDv4Identifier`, variant 1 v ≥ 8 only) — Emitted when a UUID/UETR is set and the format is `pain.008` variant 1 version ≥ 8.
2. **`<InstdAmt Ccy="{currency}">{formatted_amount}</InstdAmt>`** (required, note: direct child of `<DrctDbtTxInf>`, not wrapped in `<Amt>`). Currency defaults to `EUR` and may be overridden per transaction.
3. **`<DrctDbtTx>`** (required):
   - **`<MndtRltdInf>`** (required):
     - **`<MndtId>`** (required, `Max35Text`) — Unique mandate reference, sanitised.
     - **`<DtOfSgntr>`** (required, `ISODate`) — Mandate signature date formatted as `YYYY-MM-DD`.
     - **Mandate amendments** (optional, emitted when any amendment condition is set: original mandate ID is set, original debtor IBAN is set, or amended-debtor-account flag is `true`):
       - **`<AmdmntInd>true</AmdmntInd>`**
       - **`<AmdmntInfDtls>`**, with children in ISO 20022 `AmendmentInformationDetails` XSD order:
         1. **`<OrgnlMndtId>{sanitised_original_mandate_id}</OrgnlMndtId>`** — emitted when an original mandate ID is set.
         2. **`<OrgnlDbtrAcct><Id><Othr><Id>SMNDA</Id></Othr></Id></OrgnlDbtrAcct>`** — emitted when the amended-debtor-account flag is `true` OR an original debtor IBAN is set (`SMNDA` = Same Mandate New Debtor Account, per EPC SDD Rulebook and `RestrictedSMNDACode`).
       - **Documented divergence from PHP (`direct-debit.amendments`):** When both an original mandate ID and an amended debtor account (or original debtor IBAN) are set on the same transaction, the PHP oracle emits `<OrgnlDbtrAcct>` before `<OrgnlMndtId>`, which fails ISO 20022 XSD validation. This implementation always emits `<OrgnlMndtId>` before `<OrgnlDbtrAcct>` per the ISO 20022 XSD sequence.
4. **`<DbtrAgt>`** (conditional, see §4.4) — Debtor financial institution agent.
5. **`<Dbtr>`** (required) — Counterparty debtor:
   - **`<Nm>`** (required, `Max70Text`) — Debtor name, sanitised.
   - **`<PstlAdr>`** (optional, `pain.008` version ≥ 2) — Emitted when at least one supported postal address child is non-empty:
     - Variant 1 (in ISO 20022 XSD order): `<StrtNm>`, `<BldgNb>`, `<Flr>` (**variant 1 v ≥ 8 only**), `<PstCd>`, `<TwnNm>`, `<Ctry>`, `<AdrLine>` (one or more non-empty lines).
     - Variants 2 and 3 (`PostalAddressSEPA`): `<Ctry>` and `<AdrLine>` only.
     - Note: `"0"` is preserved as a valid non-empty string (never treated as empty).
6. **`<DbtrAcct>`** (required) — `<DbtrAcct><Id><IBAN>{iban}</IBAN></Id></DbtrAcct>`.
7. **`<UltmtDbtr>`** (optional) — `<UltmtDbtr><Nm>{sanitised_name}</Nm></UltmtDbtr>` when an ultimate debtor name is set (`Max70Text`).
8. **`<RmtInf>`** (optional, see §5.3) — Structured or unstructured remittance information.

Note: Direct debit transaction models may carry an optional `final_collection_date` metadata field matching the upstream model, which is not emitted into the XML document in `digitick/sepa-xml` 3.2.0.

### 5.3 Remittance information (`<RmtInf>`)

Each transaction may carry either a structured creditor reference or unstructured remittance text, or neither:
- **Structured creditor reference (takes precedence if non-empty):**
  Emits `<RmtInf><Strd><CdtrRefInf><Tp><CdOrPrtry><Cd>SCOR</Cd></CdOrPrtry>[<Issr>{sanitised_type}</Issr>]</Tp><Ref>{sanitised_ref}</Ref></CdtrRefInf></Strd></RmtInf>`.
  `<Issr>` (for example `"ISO"` or `"ISO-11649"`) is emitted only when a creditor reference issuer/type is supplied.
- **Unstructured remittance text (emitted when no structured creditor reference is set and unstructured text is non-empty):**
  Emits `<RmtInf><Ustrd>{sanitised_text}</Ustrd></RmtInf>` (`Max140Text`).
- When both structured creditor reference and unstructured remittance text are supplied, only `<Strd>` is emitted (matching EPC SCT/SDD guidelines forbidding simultaneous `<Strd>` and `<Ustrd>`).
- When neither is set (or empty), `<RmtInf>` is omitted.

## 6. Values, character set sanitisation, and formatting

### 6.1 Monetary amounts and control sums (`value.amount`)

- All monetary amounts are represented as **exact integers in minor currency units (cents)**: `500` represents `5.00`, `1` represents `0.01`, `12345` represents `123.45`.
- Formatting is strictly locale-independent using ASCII `.` as the decimal separator and exactly two fractional digits, with at least one integer digit and no thousands separator: `0` -> `"0.00"`, `1` -> `"0.01"`, `10` -> `"0.10"`, `100` -> `"1.00"`, `99999999999` -> `"999999999.99"`.
- **Documented divergence from PHP (`value.amount`):** Every transaction amount MUST be strictly positive and within the SEPA range `1..=99_999_999_999` cents (`0.01` to `999999999.99` per EPC SCT/SDD rulebooks and `ActiveOrHistoricCurrencyAndAmount_SimpleTypeSEPA`). Zero, negative, or out-of-range transaction amounts are rejected with a typed validation error. Payment-block and group-header `<CtrlSum>` accumulation uses checked 64-bit integer arithmetic (or wider) and rejects overflow and totals exceeding ISO 20022 `DecimalNumber`'s 18 total digits (`9_999_999_999_999_999.99`), avoiding floating-point precision loss.

### 6.2 Character set sanitisation (`sanitization.default`, `sanitization.custom`)

Per **EPC217-08**, the SEPA Basic Latin character set consists solely of:
- ASCII uppercase and lowercase letters: `A`–`Z`, `a`–`z`
- ASCII digits: `0`–`9`
- Punctuation and space: `/` `-` `?` `:` `(` `)` `.` `,` `'` `+` and ASCII space (`0x20`).

Default text sanitisation transforms input strings into valid SEPA Basic Latin text:
1. Transliterate extended Latin characters to Basic Latin using an **independently authored mapping derived from EPC217-08 and Unicode decomposition** (for example, German umlauts and sharp-s `Ä`/`Ö`/`Ü`/`ä`/`ö`/`ü`/`ß` -> `Ae`/`Oe`/`Ue`/`ae`/`oe`/`ue`/`ss`, accented European vowels and consonants stripped of diacritics to their ASCII base letters, and ligatures/special European letters mapped per EPC217-08).
2. Replace every remaining character outside `[A-Za-z0-9/\-?:().,'+ ]` (including control characters, newlines, tabs, symbols, emojis, and non-Latin scripts) with a single ASCII space (`0x20`).

**Documented divergence from PHP (`sanitization.default`):** Because the upstream PHP package's transliteration table is LGPL-licensed, this implementation uses an independently authored EPC217-08 / Unicode transliteration mapping. Basic Latin filtering and common European characters (including German umlauts and `ß`, French/Spanish/Dutch/Belgian accents) produce the same results; rare non-ASCII characters outside EPC217-08's primary Latin letters may transliterate differently from PHP.

**Custom sanitisation (`sanitization.custom`):**
- Callers may supply a custom text sanitiser callback/strategy, disable sanitisation (pass-through), or reset to the default SEPA sanitiser.
- In Rust and Go, prefer per-builder / per-document sanitiser configuration (thread-safe and race-free) rather than process-global mutable static state.
- **XML escaping is always independent of sanitisation:** even when text sanitisation is disabled or customized, every XML element text node and attribute value MUST be properly XML-escaped (`&`, `<`, `>`, and attribute quotes `"`/`'`), and XML 1.0 illegal control characters MUST be rejected or stripped (see `design/threat-model.md`).

**Fields sanitised by default:**
- Group header: initiating party name (`<InitgPty><Nm>`), initiating party identification scheme (`<SchmeNm><Cd>`).
- Payment information: originating party name (`<Dbtr><Nm>` / `<Cdtr><Nm>`), originating party bank identification and scheme, creditor scheme ID (`<CdtrSchmeId>`), structured creditor postal address fields (`<StrtNm>`, `<BldgNb>`, `<PstCd>`, `<TwnNm>`).
- Transaction: counterparty name (`<Cdtr><Nm>` / `<Dbtr><Nm>`), end-to-end ID (`<EndToEndId>`), structured creditor reference and type (`<Ref>`, `<Issr>`), unstructured remittance (`<Ustrd>`), structured postal address fields (`<StrtNm>`, `<BldgNb>`, `<Flr>`, `<PstCd>`, `<TwnNm>`), ultimate debtor name (`<UltmtDbtr><Nm>`), mandate ID (`<MndtId>`), original mandate ID (`<OrgnlMndtId>`).
- Identifier and code fields (`<MsgId>`, `<PmtInfId>`, `<InstrId>`, `<IBAN>`, `<BIC>`/`<BICFI>`, `<Ccy>`, `<Ctry>`, `<UETR>`, `<Purp><Cd>`, `<CtgyPurp><Cd>`, `<LclInstrm>`, `<SvcLvl>`, `<SeqTp>`, `<InitgPty><Id>`, `<Issr>`) and unstructured `<AdrLine>` are not transformed by the default sanitiser (except `<Cdtr><PstlAdr><Ctry>` uppercasing on payment-block level), but are always XML-escaped and validated.

### 6.3 ISO 20022 / EPC field length limits and patterns

The public ISO 20022 XSDs define the following maximum character lengths and datatype patterns (validated by schema validation and enforceable on inputs):

| Element(s) | ISO 20022 type | Constraint |
| --- | --- | --- |
| `<MsgId>`, `<PmtInfId>`, `<InstrId>`, `<EndToEndId>`, `<MndtId>`, `<OrgnlMndtId>`, `<Ref>`, `<Issr>`, `<Othr><Id>`, `<TwnNm>` | `Max35Text` / `RestrictedIdentificationSEPA1` | 1–35 characters |
| `<Nm>`, `<StrtNm>`, `<Flr>`, `<AdrLine>` | `Max70Text` | 1–70 characters (`AdrLine`: max 2 lines in variants 2/3, max 7 in variant 1) |
| `<BldgNb>`, `<PstCd>` | `Max16Text` | 1–16 characters |
| `<Ustrd>` | `Max140Text` | 1–140 characters |
| `<SchmeNm><Cd>`, `<CtgyPurp><Cd>`, `<Purp><Cd>` | `Max4Text` / External Code | 1–4 characters |
| `<IBAN>` | `IBAN2007Identifier` | `[A-Z]{2}[0-9]{2}[A-Za-z0-9]{1,30}` |
| `<BIC>` / `<BICFI>` | `BICIdentifier` / `BICFIDec2014Identifier` | 8 or 11 chars (`[A-Z]{6}[A-Z2-9][A-NP-Z0-9]([A-Z0-9]{3})?` for `<BIC>`, `[A-Z0-9]{4}[A-Z]{2}[A-Z0-9]{2}([A-Z0-9]{3})?` for `<BICFI>`) |
| `<Ccy>` | `ActiveOrHistoricCurrencyCode` | `[A-Z]{3}` (`EUR` in SEPA variants 2/3) |
| `<Ctry>` | `CountryCode` | `[A-Z]{2}` |
| `<UETR>` | `UUIDv4Identifier` | `[a-f0-9]{8}-[a-f0-9]{4}-4[a-f0-9]{3}-[89ab][a-f0-9]{3}-[a-f0-9]{12}` |
| `<CdtrSchmeId>` `<Othr><Id>` | `RestrictedPersonIdentifierSEPA` | `[A-Za-z]{2}[0-9]{2}[A-Za-z0-9+?\-/:().,']{3}[A-Za-z0-9+?\-/:().,']{1,28}` (8–35 chars) |
| `<ReqdExctnDt>`, `<ReqdColltnDt>`, `<DtOfSgntr>` | `ISODate` | Valid calendar date `YYYY-MM-DD` |
| `<CreDtTm>` | `ISODateTime` | Valid ISO 8601 date-time |
| `<InstdAmt>` | `ActiveOrHistoricCurrencyAndAmount` | `0.01` to `999999999.99` (2 decimal places) |

## 7. High-level builder workflow and validation rules

### 7.1 High-level convenience builder (`builder.convenience-api`)

In addition to direct construction of Group Header, Payment Information, and Transaction objects, the package provides a high-level payment-file builder (facade) for both Credit Transfer and Direct Debit:
- Creates the group header and target `pain` format (defaulting to `pain.001.001.09` for credit transfer and `pain.008.001.09` for direct debit, with optional schema-location toggle and bank-profile flags).
- Manages named payment blocks:
  - Adding a payment block with an already-used name fails with a duplicate-payment error.
  - Adding a transaction to an unknown payment block name fails with an unknown-payment error.
  - Looking up a payment block by name returns it if present, or none.
  - For credit transfers: `due_date` defaults to today (`now`), `batch_booking` defaults to `false`.
  - For direct debits: `due_date` defaults to today + 5 calendar days (`+5 day`), `batch_booking` defaults to unset (`None`).
  - When a transaction omits `end_to_end_id`, it defaults to `{payment_block_id}{zero_based_tx_count_before_insert}`.
- **Single-shot finalization:** Rendering XML (or running schema validation) validates the file, builds and caches the XML output, and marks the builder finalized. Repeated XML output calls return the exact same output without duplicating `<PmtInf>` elements or doubling `<NbOfTxs>` / `<CtrlSum>`. Attempting to add another payment block or transaction after finalization fails with a finalized-state error.

### 7.2 Structural validation (`validation.transfer-file`)

Validation runs automatically before rendering (and may be invoked explicitly):
1. The transfer file MUST contain at least one payment block (`<PmtInf>`). Otherwise fail with a configuration error.
2. Every payment block MUST contain at least one transaction (`<CdtTrfTxInf>` or `<DrctDbtTxInf>`). Otherwise fail with a configuration error.
3. Every transaction in a credit transfer file MUST be a credit transfer transaction; every transaction in a direct debit file MUST be a direct debit transaction. (In Rust/Go this is enforced statically by distinct types, and checked if any dynamic builder accepts inputs.)
4. Every direct debit payment block MUST have a valid `<SeqTp>` (`FRST`, `RCUR`, `OOFF`, `FNAL`) and a non-empty `<CdtrSchmeId>`. Otherwise fail with a configuration error.
5. Every direct debit transaction MUST have a non-empty `<MndtId>` and a valid `<DtOfSgntr>`. Otherwise fail with a configuration error.
6. All enum codes (`PmtMtd`, `InstrPrty`, `SvcLvl`, `LclInstrm`, `SeqTp`), dates, amounts, and format identifiers MUST be valid.

**Documented divergence from PHP (`validation.transfer-file`):** The PHP oracle does not reject empty direct debit payment blocks or direct debit transactions missing `<MndtId>` / `<DtOfSgntr>`, emitting XSD-invalid XML or raising an unhandled null-method error at render time. This implementation rejects all of these cleanly with typed validation errors.

### 7.3 Built-in ISO 20022 schema validation (`validation.xsd`)

The package provides a schema-validation API (`validate_schema` returning `bool`, and `schema_validation_errors` returning a structured list of errors) for rendered documents.

**Documented divergence from PHP (`validation.xsd`):** The PHP oracle ships 23 third-party ISO 20022 XSD files and validates rendered XML through C `libxml2` (`DOMDocument::schemaValidate()`), optionally accepting an arbitrary external XSD file path. This implementation performs pure, dependency-light built-in validation of all 23 supported ISO 20022 `pain.001` and `pain.008` schema rules (element presence, version-gated rules, required agent elements, field length bounds, datatype patterns in §6.3, and control-sum/transaction-count consistency) without bundling third-party XSD files or linking C `libxml2`. For custom bank-variant external XSD files, callers should validate the rendered XML string with an external XSD validator.

Note: PHP's deprecated dynamic-property compatibility shim (`__get`/`__set` deprecation notices) is a PHP-only backwards-compatibility artefact and is not part of the Rust or Go API.

## 8. Conformance fixture contract

Conformance cases live under `conformance/cases/`:
- `conformance/cases/credit_transfer.json` — Synthetic SEPA Credit Transfer (`pain.001`) generation scenarios across versions, bank profiles, addresses, remittance modes, and optional fields.
- `conformance/cases/direct_debit.json` — Synthetic SEPA Direct Debit (`pain.008`) generation scenarios across versions, sequence types, local instruments, creditor/debtor addresses, ultimate debtor, amendments, and bank profiles.
- `conformance/cases/utilities.json` — Message format parsing, monetary amount formatting, and text sanitisation cases.
- `conformance/cases/errors.json` — Validation and error cases (malformed pain formats, invalid enums, duplicate/missing payment blocks, empty payment blocks, finalized-builder mutation, invalid due date).

Running `conformance/generate.sh` invokes the pinned PHP package (`digitick/sepa-xml` `3.2.0`) and writes deterministic JSON fixtures to `conformance/fixtures/credit_transfer.json`, `direct_debit.json`, `utilities.json`, and `errors.json`.

### 8.1 Synthetic data and XSD validation rules

- **Provably unassignable identifiers only:** All IBANs use invalid ISO 13616 check digits `00` (for example `BE00000000000000`, `DE00000000000000000000`, `CH0000000000000000000`, `NL00TEST0000000000`), all BICs use ISO 9362 test-BIC indicator `0` in position 8 (for example `TESTBEB0`, `TESTBEB0XXX`, `TESTDEB0`, `TESTCHB0XXX`), all Creditor Scheme IDs use invalid ISO 7064 check digits `00` (for example `BE00ZZZ0000000001`, `DE00ZZZ00000000001`), and all party names/addresses are synthetic placeholders (`Example Corp`, `Jane Van Placeholder`, `Placeholder Holdings`, `Example Street`, `Exampletown`). No real personal data, real accounts, or upstream test samples are used.
- **Frozen timestamps:** Every case fixes `<CreDtTm>` (and `due_date` / `mandate_sign_date`) deterministically so regenerated fixtures are byte-identical across runs. Because `digitick/sepa-xml`'s `GroupHeader` sets `creationDateTime` to `new DateTimeImmutable()`, the PHP generator normalises `<CreDtTm>` to the fixed timestamp specified by each case (verifying its format against the configured `creation_date_time_format` first) and normalises XML indentation consistently (2-space indent, LF line endings, trailing newline).
- **Official XSD verification:** For every generated XML document in `credit_transfer.json` and `direct_debit.json`, the PHP generator validates the XML against the official ISO 20022 XSD for that `pain` format and records `xsd_valid` (`bool`) and `xsd_errors` (`string[]`). Every non-divergent standard fixture MUST have `xsd_valid: true` and `xsd_errors: []`. Cases specifically exercising a bank profile that intentionally omits a base-ISO-required element (e.g. German DK `omit_agent_if_bic_missing`) or demonstrating a known PHP XSD bug (e.g. `InitgPty` `Issr`/`SchmeNm` order or `AmdmntInfDtls` order) record `xsd_valid: false` with the exact libxml XSD errors so implementers can verify our fix produces XSD-valid XML.

### 8.2 Fixture JSON schema

Each file in `conformance/fixtures/` has top-level keys:
- `generated_by`: `{ generator, php, packages }` (recording `digitick/sepa-xml` version).
- `group`: manifest basename (`"credit_transfer"`, `"direct_debit"`, `"utilities"`, or `"errors"`).
- `cases`: array of `{ id, out }`:
  - For XML generation cases (`credit_transfer`, `direct_debit`): `{ ok: true, pain_format, xml, xsd_valid, xsd_errors }`.
  - For utility cases (`utilities`): `{ ok: true, result }`.
  - For error cases (`errors`): `{ ok: false, error_class, error_message }`.

## 9. Provenance log

| Date | Role | Actor / Session | Notes |
| --- | --- | --- | --- |
| 2026-12-15 | Spec writer | Gemini 4 Neon spec-writer session | Read `digitick/sepa-xml@3.2.0` (`1b876013bee9c49d9d9e61e6d17e195898a12037`, LGPL-3.0-or-later) to author this prose specification, `design/threat-model.md`, `parity.toml`, and `conformance/` synthetic cases + PHP-generated XSD-validated fixtures. Wrote no Rust or Go implementation code. Deleted upstream checkout after writing the spec. |
| — | Spec reviewer | — | Pending read-only Codex `gpt-6.2-sol` (`high`) review. |
| — | Rust implementer | — | Pending independent implementation from this spec, public standards, and fixtures. |
| — | Go implementer | — | Pending independent implementation from this spec, public standards, and synced fixtures. |
