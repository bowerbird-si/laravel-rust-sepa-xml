# Threat model: `laravel-rust-sepa-xml`

## 1. Assets and trust boundary

`laravel-rust-sepa-xml` (and its Go twin `laravel-go-sepa-xml`) generates ISO 20022 SEPA XML payment initiation files (`pain.001` credit transfers and `pain.008` direct debits) that applications submit directly to banks and clearing houses to move money. Every caller-supplied string, identifier, date, amount, and custom sanitiser callback output—often originating from end-user billing forms, CRM records, external webhooks, or application plug-ins—crosses an untrusted boundary into a financial instruction file.

Assets to protect:
- **Financial instruction integrity** — Untrusted text fields (such as a customer's name, address, or invoice reference) or buggy custom sanitiser callbacks must never inject XML elements, close tags, alter payment amounts, redirect IBANs, duplicate payment blocks, or silently corrupt control sums or transaction counts.
- **Process availability** — No panics, out-of-bounds slices, integer overflows, or unbounded memory allocation when generating large batches, running custom callbacks, or handling malformed inputs.
- **Banking data privacy** — Validation errors and debug output must never echo raw IBANs, BICs, creditor identifiers, amounts, or counterparty names into application logs or error trackers.

## 2. Testable input contract and resource limits

All builders and serializers must enforce bounded resource limits, configurable via builder options:

- **Default maximum payment blocks per file:** `10_000` `<PmtInf>` blocks per document. Exceeding the limit fails with a typed `LimitExceeded` error.
- **Default maximum transactions per file:** `100_000` total transactions across all payment blocks. Exceeding the limit fails with a typed `LimitExceeded` error.
- **Default maximum serialized XML size:** `64 MiB` (`64 * 1024 * 1024` bytes) or a configurable ceiling. Exceeding the limit fails before unbounded buffer growth.
- **Default maximum single input string length:** `4096` bytes before sanitisation **and** `4096` bytes after any custom sanitiser callback returns (well above the largest ISO 20022 SEPA field of 140 characters). Enforcing the cap both before and after sanitisation prevents CPU/memory exhaustion from both oversized inputs and callback expansion bombs.
- **Linear time complexity:** Single $O(n)$ serialization pass over payment blocks and transactions, with no backtracking regular expressions.

## 3. Threats and mitigations

### 3.1 XML injection and malformed XML output

- **Threat:** Untrusted text in fields such as counterparty name, remittance information, postal address lines, identifiers, or the output of a custom/disabled sanitiser contains `<`, `>`, `&`, `"`, `'`, `]]>`, or XML 1.0 illegal control characters (`U+0000`–`U+0008`, `U+000B`, `U+000C`, `U+000E`–`U+001F`, `U+FFFE`, `U+FFFF`). Unescaped text could break out of an element and inject forged `<CdtTrfTxInf>` or `<InstdAmt>` nodes, or produce malformed XML rejected by downstream bank parsers.
- **Mitigation:**
  - Never concatenate raw strings into XML templates. Write every element text node and attribute through a dedicated XML writer that unconditionally escapes `&` (`&amp;`), `<` (`&lt;`), `>` (`&gt;`), and in attribute values `"` (`&quot;`) and `'` (`&apos;`).
  - XML escaping applies unconditionally to every emitted value, regardless of whether default, custom, or disabled text sanitisation is active.
  - Reject (with a typed validation error) any string destined for XML output—whether from raw unsanitised fields, disabled sanitisation, or the **output of a custom sanitiser callback**—if it contains XML 1.0 forbidden control characters (`U+0000`–`U+0008`, `U+000B`, `U+000C`, `U+000E`–`U+001F`, `U+FFFE`, `U+FFFF`). When the default SEPA sanitiser is active, such characters are replaced with ASCII space (`0x20`).
  - Validate element/attribute names statically (only fixed ISO 20022 tag names from compile-time constants).
  - Never emit DTDs, `<!DOCTYPE`, entity declarations, or external entity references.

### 3.2 Character-set sanitisation bypass, custom callback trust boundary, and encoding confusion

- **Threat:** Non-SEPA Unicode characters (control characters, bidirectional override characters such as `U+202E`, homoglyphs, emojis, or invalid UTF-8 bytes in Go strings) enter payment descriptions or names, or a caller-supplied custom sanitiser callback returns invalid UTF-8 (in Go), XML 1.0 illegal control characters, XML markup, or an unboundedly expanded string.
- **Mitigation:**
  - Default sanitisation strictly restricts output to the EPC217-08 SEPA Basic Latin character set (`[A-Za-z0-9/\-?:().,'+ ]`), replacing every unmapped code point (including bidi control characters, newlines, and tabs) with a single ASCII space.
  - **Custom callback trust boundary:** Treat every custom sanitiser callback's return value as untrusted. Immediately after the callback returns (before storing or serializing):
    1. Validate valid UTF-8 (in Go, check `utf8.ValidString` and return a typed `InvalidEncoding` error on invalid bytes).
    2. Enforce the post-sanitisation maximum string byte length (`4096` bytes default), returning `LimitExceeded` if the callback expanded the string beyond the cap.
    3. Reject any XML 1.0 forbidden control character (`U+0000`–`U+0008`, `U+000B`, `U+000C`, `U+000E`–`U+001F`, `U+FFFE`, `U+FFFF`) with a typed `InvalidXmlCharacter` error.
    4. Still pass the validated string through unconditional XML escaping when writing XML.
  - Operate on Unicode scalar values (`char` in Rust, `rune` in Go), never raw byte indices.
  - Document clearly that disabling or replacing the default sanitiser shifts SEPA character-set compliance to the caller while UTF-8 validity, XML 1.0 legality, size bounds, and XML escaping remain enforced by the library.

### 3.3 Monetary precision loss, negative amounts, and integer overflow

- **Threat:** Floating-point arithmetic introduces rounding errors (for example `19.99 * 100` -> `1998.9999999999998`), negative or zero amounts create invalid or inverted payment instructions, or summing many large transactions overflows a 32-bit/64-bit integer and produces a wrong `<CtrlSum>` (causing bank rejection or mismatched reconciliation).
- **Mitigation:**
  - Accept amounts strictly as integer minor units (cents), never floats.
  - Enforce `1 <= amount <= 99_999_999_999` (`0.01` to `999999999.99`) per transaction, rejecting zero, negative, or out-of-range amounts with a typed `InvalidAmount` error.
  - Accumulate `<CtrlSum>` with checked integer arithmetic (`checked_add` in Rust; explicit overflow check in Go) and reject overflow or totals exceeding ISO 20022 `DecimalNumber`'s 18 total digits (`9_999_999_999_999_999.99`).
  - Format amounts directly from integer quotient and remainder (`cents / 100`, `cents % 100`), never via floating-point division or locale-sensitive formatting.

### 3.4 Failed-render retry duplication and double-finalization

- **Threat:** Calling render on a convenience builder before all payment blocks are populated (so validation fails), then adding the missing transactions and calling render again, can re-flush queued payment blocks and emit duplicate `<PmtInf>` elements or doubled `<NbOfTxs>` / `<CtrlSum>` totals—causing double-billing or rejected batches. Likewise, mutating a builder after a successful render could leave cached XML out of sync with mutated state.
- **Mitigation:**
  - Make finalization strictly atomic: validate the complete payment graph and serialize from immutable/read-only views without mutating shared payment lists or counters on error.
  - Only transition the builder to the finalized state and cache the rendered XML after validation and serialization succeed completely.
  - Subsequent render calls on a finalized builder return the cached UTF-8 XML string; subsequent mutation calls return a typed `AlreadyFinalized` error.
  - Compute `<NbOfTxs>` and `<CtrlSum>` deterministically from the attached payment blocks and transactions rather than trusting manually mutated counters.

### 3.5 Schema-invalid identifiers and field truncation

- **Threat:** Overlong strings, invalid IBAN/BIC/UETR formats, empty-string BICs, unsupported `pain` format identifiers, legacy-variant incompatible combinations (such as `NOTPROVIDED` on variant 2 or `<LclInstrm>` on SCT variants 2/3), malformed dates, or wrong XSD element ordering cause banks to reject an entire payroll or direct-debit batch.
- **Mitigation:**
  - Validate dates strictly as real calendar dates (no silent rollover of impossible dates such as `2026-02-31`).
  - Reject empty-string BICs, unsupported `pain` formats, and legacy-variant incompatible combinations cleanly with typed errors.
  - Provide built-in schema validation covering all 23 supported ISO 20022 `pain.001` and `pain.008` schemas, clearly distinguishing base ISO 20022 XSD rules from stricter EPC scheme guidelines.
  - Never silently truncate financial identifiers (`MsgId`, `PmtInfId`, `EndToEndId`, `IBAN`, `BIC`, `MndtId`, `CdtrSchmeId`). Report violations through typed errors.

### 3.6 Privacy in error messages and process safety

- **Threat:** Error messages returned by validation or serialization log sensitive account numbers, counterparty names, or payment amounts. Panics on unexpected input crash payment workers.
- **Mitigation:**
  - Typed, `#[non_exhaustive]` errors report only the field name, payment-block index, transaction index, and violated rule (for example `FieldTooLong { field: "EndToEndId", max: 35 }`) — never raw field values, IBANs, BICs, names, or amounts.
  - Enforce `#![forbid(unsafe_code)]`, `clippy::unwrap_used = "deny"`, and `clippy::expect_used = "deny"` in Rust; check all errors explicitly in Go.
  - **Fuzzing requirement for implementation:** Provide fuzz targets exercising:
    1. the default text sanitiser on arbitrary byte/string inputs,
    2. the custom-callback post-validation and XML escaping boundary on arbitrary malformed callback outputs (including XML 1.0 control characters, tag-injection strings, invalid UTF-8 in Go, and oversized expansion strings),
    3. the message format parser and amount formatter, and
    4. full credit-transfer and direct-debit XML serializers + built-in schema validator on arbitrary inputs,
    asserting no panics, valid well-formed UTF-8 XML whenever generation succeeds, and bounded allocations.
