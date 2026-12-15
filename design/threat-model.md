# Threat model: `laravel-rust-sepa-xml`

## 1. Assets and trust boundary

`laravel-rust-sepa-xml` (and its Go twin `laravel-go-sepa-xml`) generates ISO 20022 SEPA XML payment initiation files (`pain.001` credit transfers and `pain.008` direct debits) that applications submit directly to banks and clearing houses to move money. Every caller-supplied string, identifier, date, and amount—often originating from end-user billing forms, CRM records, or external webhooks—crosses an untrusted boundary into a financial instruction file.

Assets to protect:
- **Financial instruction integrity** — Untrusted text fields (such as a customer's name, address, or invoice reference) must never inject XML elements, close tags, alter payment amounts, redirect IBANs, or silently corrupt control sums or transaction counts.
- **Process availability** — No panics, out-of-bounds slices, integer overflows, or unbounded memory allocation when generating large batches or handling malformed inputs.
- **Banking data privacy** — Validation errors and debug output must never echo raw IBANs, BICs, creditor identifiers, amounts, or counterparty names into application logs or error trackers.

## 2. Testable input contract and resource limits

All builders and serializers must enforce bounded resource limits, configurable via builder options:

- **Default maximum payment blocks per file:** `10_000` `<PmtInf>` blocks per document. Exceeding the limit fails with a typed `LimitExceeded` error.
- **Default maximum transactions per file:** `100_000` total transactions across all payment blocks. Exceeding the limit fails with a typed `LimitExceeded` error.
- **Default maximum serialized XML size:** `64 MiB` (`64 * 1024 * 1024` bytes) or a configurable ceiling. Exceeding the limit fails before unbounded buffer growth.
- **Default maximum single input string length:** `4096` bytes before sanitisation (well above the largest ISO 20022 SEPA field of 140 characters). Rejecting oversized raw strings prevents CPU/memory exhaustion in sanitisation or escaping.
- **Linear time complexity:** Single $O(n)$ serialization pass over payment blocks and transactions, with no backtracking regular expressions.

## 3. Threats and mitigations

### 3.1 XML injection and malformed XML output

- **Threat:** Untrusted text in fields such as counterparty name, remittance information, postal address lines, or identifiers contains `<`, `>`, `&`, `"`, `'`, `]]>`, or XML 1.0 illegal control characters (such as `U+0000`, `U+0001`–`U+0008`, `U+000B`, `U+000C`, `U+000E`–`U+001F`). If a caller disables or overrides the SEPA text sanitiser, unescaped text could break out of an element and inject forged `<CdtTrfTxInf>` or `<InstdAmt>` nodes.
- **Mitigation:**
  - Never concatenate raw strings into XML templates. Write every element text node and attribute through a dedicated XML writer that unconditionally escapes `&` (`&amp;`), `<` (`&lt;`), `>` (`&gt;`), and in attribute values `"` (`&quot;`) and `'` (`&apos;`).
  - XML escaping applies unconditionally even when text sanitisation is disabled or customized.
  - Reject (with a typed validation error) any raw input containing XML 1.0 forbidden control characters (`U+0000`–`U+0008`, `U+000B`, `U+000C`, `U+000E`–`U+001F`, `U+FFFE`, `U+FFFF`) when sanitisation is disabled, or replace them with ASCII space when the default SEPA sanitiser is active.
  - Validate element/attribute names statically (only fixed ISO 20022 tag names from compile-time constants).
  - Never emit DTDs, `<!DOCTYPE`, entity declarations, or external entity references.

### 3.2 Character-set sanitisation bypass and encoding confusion

- **Threat:** Non-SEPA Unicode characters (control characters, bidirectional override characters such as `U+202E`, homoglyphs, emojis, or invalid UTF-8 bytes in Go strings) enter payment descriptions or names, causing bank rejection or deceptive display in banking portals.
- **Mitigation:**
  - Default sanitisation strictly restricts output to the EPC217-08 SEPA Basic Latin character set (`[A-Za-z0-9/\-?:().,'+ ]`), replacing every unmapped code point (including bidi control characters, newlines, and tabs) with a single ASCII space.
  - Operate on Unicode scalar values (`char` in Rust, `rune` in Go), never raw byte indices. In Go, validate `utf8.ValidString` on string inputs and reject invalid UTF-8 with a typed error.
  - Document clearly that disabling the default sanitiser shifts SEPA character-set responsibility to the caller (while XML escaping remains enforced).

### 3.3 Monetary precision loss, negative amounts, and integer overflow

- **Threat:** Floating-point arithmetic introduces rounding errors (e.g. `19.99 * 100` -> `1998.9999999999998`), negative or zero amounts create invalid or inverted payment instructions, or summing many large transactions overflows a 32-bit/64-bit integer and produces a wrong `<CtrlSum>` (causing bank rejection or mismatched reconciliation).
- **Mitigation:**
  - Accept amounts strictly as integer minor units (cents), never floats.
  - Enforce `1 <= amount <= 99_999_999_999` (`0.01` to `999999999.99`) per transaction, rejecting zero, negative, or out-of-range amounts with a typed `InvalidAmount` error.
  - Accumulate `<CtrlSum>` with checked integer arithmetic (`checked_add` in Rust; explicit overflow check in Go) and reject totals exceeding ISO 20022 `DecimalNumber`'s 18 total digits (`9_999_999_999_999_999.99`).
  - Format amounts directly from integer quotient and remainder (`cents / 100`, `cents % 100`), never via floating-point division or locale-sensitive formatting.

### 3.4 Double-finalization and stale totals

- **Threat:** Reusing a convenience builder after rendering XML could re-append `<PmtInf>` blocks or double-count `<NbOfTxs>` and `<CtrlSum>`, producing duplicate payments or mismatched control sums.
- **Mitigation:**
  - Convenience builders freeze state upon first render (`as_xml` / `validate_schema`), returning cached output on subsequent renders and rejecting further mutations with a typed `AlreadyFinalized` error.
  - Recompute `<NbOfTxs>` and `<CtrlSum>` deterministically from the attached payment blocks and transactions rather than trusting manually mutated counters.

### 3.5 Schema-invalid identifiers and field truncation

- **Threat:** Overlong strings, invalid IBAN/BIC/UETR formats, malformed dates, or wrong XSD element ordering cause banks to reject an entire payroll or direct-debit batch.
- **Mitigation:**
  - Validate dates strictly as real calendar dates (no silent rollover of impossible dates such as `2026-02-31`).
  - Provide built-in schema validation covering all 23 supported ISO 20022 `pain.001` and `pain.008` schemas, verifying element order, required fields, length limits, and datatype patterns.
  - Never silently truncate financial identifiers (`MsgId`, `PmtInfId`, `EndToEndId`, `IBAN`, `BIC`, `MndtId`, `CdtrSchmeId`). Report violations through typed errors.

### 3.6 Privacy in error messages and process safety

- **Threat:** Error messages returned by validation or serialization log sensitive account numbers, counterparty names, or payment amounts. Panics on unexpected input crash payment workers.
- **Mitigation:**
  - Typed, `#[non_exhaustive]` errors report only the field name, payment-block index, transaction index, and violated rule (for example `FieldTooLong { field: "EndToEndId", max: 35 }`) — never raw field values, IBANs, BICs, names, or amounts.
  - Enforce `#![forbid(unsafe_code)]`, `clippy::unwrap_used = "deny"`, and `clippy::expect_used = "deny"` in Rust; check all errors explicitly in Go.
  - **Fuzzing requirement for implementation:** Provide fuzz targets exercising the text sanitiser, message format parser, amount formatter, and full credit-transfer / direct-debit XML serializers + built-in schema validator on arbitrary inputs, asserting no panics, valid well-formed UTF-8 XML when generation succeeds, and bounded allocations.
