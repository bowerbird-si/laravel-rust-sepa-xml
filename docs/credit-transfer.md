# Credit transfers

Generate ISO 20022 SEPA Credit Transfer (`pain.001`) files across all 11 supported versions, with atomic convenience builders or direct document models.

## Supported `pain.001` versions

The default credit transfer format is `pain.001.001.09`. All 11 supported formats are:

| Format | BIC tag | `<ReqdExctnDt>` shape | `<UETR>` & `<Flr>` | Structured `<PstlAdr>` | `<LclInstrm>` |
| --- | --- | --- | --- | --- | --- |
| `pain.001.001.03` | `<BIC>` | Plain `YYYY-MM-DD` | No | Yes | Yes |
| `pain.001.001.04` – `pain.001.001.07` | `<BICFI>` | Plain `YYYY-MM-DD` | No | Yes | Yes |
| `pain.001.001.08` | `<BICFI>` | `<Dt>YYYY-MM-DD</Dt>` | No | Yes | Yes |
| `pain.001.001.09` (default), `001.10`, `001.12` | `<BICFI>` | `<Dt>YYYY-MM-DD</Dt>` | Yes | Yes | Yes |
| `pain.001.002.03` (variant 2) | `<BIC>` (required) | Plain `YYYY-MM-DD` | No | `<Ctry>` and `<AdrLine>` only | Rejected |
| `pain.001.003.03` (variant 3) | `<BIC>` | Plain `YYYY-MM-DD` | No | `<Ctry>` and `<AdrLine>` only | Rejected |

Setting `<LclInstrm>` at payment-block or transaction level on `pain.001.002.03` or `pain.001.003.03` returns `SepaError::SchemaIncompatibility` because those legacy XSDs forbid `<LclInstrm>`.

## Convenience builder vs direct file model

Use `CreditTransferBuilder` when you want named payment blocks, automatic defaults, and single-shot cached rendering:

- **Default due date:** today (UTC) when `due_date` is unset. Call `set_today(date)` in tests for deterministic dates.
- **Default batch booking:** `Some(false)` when `batch_booking` is unset.
- **Default end-to-end ID:** `{payment_block_id}{zero_based_tx_index}` when unset on a transaction.
- **Atomic finalization:** calling `as_xml()` validates and serializes without mutating state on error. If validation fails (for example `SepaError::EmptyPaymentBlock`), you can add the missing transaction and call `as_xml()` again with no duplicate `<PmtInf>` blocks. After a successful `as_xml()`, repeated calls return the cached `&str`, and further mutations return `SepaError::AlreadyFinalized`.

Use `CreditTransferFile` when you want direct control over `GroupHeader`, `CreditTransferPaymentInfo`, and `CreditTransferTransaction`:

- `batch_booking` remains omitted unless explicitly set via `with_batch_booking(...)`.
- `EndToEndId` falls back to the creditor name when unset.
- `as_xml(&self)` renders a fresh UTF-8 `String` on each call without locking the struct.

## Payment-block options

`CreditTransferPaymentInfo` supports:

- `with_bic(...)` — debtor financial institution BIC. Omit for IBAN-only transfers.
- `with_due_date(SepaDate)` and `with_due_date_format(&str)` — requested execution date.
- `with_batch_booking(bool)` — emits `<BtchBookg>true|false</BtchBookg>`.
- `with_instruction_priority(InstructionPriority)` — `Norm` or `High` (emitted on variant 1 only).
- `with_local_instrument(LocalInstrument)` — `Code(Core | B2b | Cor1)` or `Proprietary(String)` (variant 1 only).
- `with_category_purpose(&str)` — `<CtgyPurp><Cd>...</Cd></CtgyPurp>` (for example `"SALA"`).
- `with_origin_party_id(&str)` and `with_origin_party_scheme(&str)` — `<Dbtr><Id><OrgId><Othr>`.
- `with_origin_currency(&str)` — `<DbtrAcct><Ccy>` (defaults to `"EUR"`; empty string omits `<Ccy>`).

## Transaction options and remittance

`CreditTransferTransaction` supports:

- `with_bic(...)` — creditor financial institution BIC.
- `with_instruction_id(&str)` — `<PmtId><InstrId>`.
- `with_end_to_end_id(&str)` — `<PmtId><EndToEndId>`.
- `with_uetr(&str)` — `<PmtId><UETR>` (emitted on variant 1 v9+).
- `with_currency(&str)` — `<InstdAmt Ccy="...">` (defaults to `"EUR"`; base ISO 20022 variant 1 allows other ISO 4217 codes such as `"CHF"`, while strict EPC and variants 2/3 require `"EUR"`).
- `with_service_level(ServiceLevel::Sepa)`, `with_local_instrument(...)`, `with_category_purpose(&str)` — transaction-level `<PmtTpInf>`.
- `with_purpose(&str)` — `<Purp><Cd>...</Cd></Purp>`.
- `with_postal_address(PostalAddress)` — emits `<Cdtr><PstlAdr>` whenever any supported field is non-empty, preserving literal `"0"` values (such as ground floor `"0"` or building number `"0"`).
- `with_remittance(Remittance)` — structured `<Strd><CdtrRefInf>` (`SCOR`, optional `<Issr>`, `<Ref>`) takes precedence over unstructured `<Ustrd>` when both are supplied.

## IBAN-only flows and bank profiles

When a BIC is omitted (`None`):

- **Default (`omit_agent_if_bic_missing = false`):**
  - Variant 1 (`pain.001.001.xx`): emits `<FinInstnId><Othr><Id>NOTPROVIDED</Id></Othr></FinInstnId>` for both `<DbtrAgt>` and `<CdtrAgt>`.
  - Variant 3 (`pain.001.003.03`): emits `NOTPROVIDED` for `<DbtrAgt>` and omits optional `<CdtrAgt>` cleanly.
  - Variant 2 (`pain.001.002.03`): returns `SepaError::SchemaIncompatibility` because variant 2 requires a `<BIC>`.
- **German DK profile (`BankProfileOptions::default().with_omit_agent_if_bic_missing(true)`):** omits `<DbtrAgt>` and `<CdtrAgt>` whenever BIC is `None`. Pair with `with_omit_group_header_control_sum(true)` to suppress `<GrpHdr><CtrlSum>` while keeping `<PmtInf><CtrlSum>`.
- **Empty string `""` BIC:** always rejected with `SepaError::InvalidBic`.
- **Schema location toggle:** call `with_schema_location(false)` or `set_schema_location(false)` to omit `xsi:schemaLocation` on `<Document>`.
