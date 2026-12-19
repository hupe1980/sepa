+++
title = "sepa — SEPA XML payment files for Rust (pain.001, pain.008, camt.053)"
description = "SEPA payment files for Rust: validate IBAN and BIC, build pain.001 and pain.008, parse pain.002 and camt.053 bank reports, and match them to your payments."
template = "index.html"

[extra]

[[extra.faq]]
q = "Does it send payments to my bank?"
a = "No. It builds and parses the XML files; uploading them (EBICS, an online-banking portal, an API) stays with you."

[[extra.faq]]
q = "Which ISO 20022 versions does it write?"
a = "`pain.001.001.09` and `pain.008.001.08` by default, the versions the EPC rulebooks mandate; older ones are selectable."
link = "@/docs/schema-versions.md"
link_text = "Schema versions"

[[extra.faq]]
q = "How do I match a bank's status report or statement to my payment?"
a = "Every reader exposes the original references as `refs`, and `TransactionRefs::matches` tells you whether a record is yours, unrelated, or contradicts yours."
link = "@/docs/reconciliation.md"
link_text = "Matching reports to payments"

[[extra.faq]]
q = "Which day can I collect a direct debit on?"
a = "A TARGET business day: `IsoDate::is_target_day()`, `next_target_day()` and `plus_target_days()` apply the legal closing days, Easter included. Your bank's cut-off is yours to add."
link = "@/docs/direct-debits.md"
link_text = "Direct debits"

[[extra.faq]]
q = "What does reason code AM04 or MD06 mean?"
a = "`ReasonCode::name()` gives the ISO name of every code in the EPC's reason-code guidance (\"Insufficient Funds\", \"Refund Request By End Customer\"), and `is_customer_decision()` flags refunds and refusals you should not collect again."
link = "@/docs/status-reports.md"
link_text = "Status reports"

[[extra.faq]]
q = "Is a schema-valid file accepted by the bank?"
a = "Not necessarily. The XSD allows values that SEPA rules reject, such as a 140-character name or a zero amount. `build()` enforces those rules before any XML exists."
link = "@/docs/validation.md"
link_text = "Validation"

[[extra.faq]]
q = "How do I test a payment file before sending it?"
a = "Every builder reads back what it will emit: `groups()`, each group's sequence type and dates, and the `PmtInfId` each group will carry. Assert on those instead of searching the XML text."
link = "@/docs/direct-debits.md#checking-a-run-before-it-is-sent"
link_text = "Checking a run"
+++

## What it does

`sepa` builds and reads SEPA ISO 20022 XML in Rust. Out: pain.001 credit
transfers, pain.008 direct debits, pain.007 reversals, camt.055 recalls. In:
pain.002 status reports, camt.052/053/054 statements and camt.029 recall
answers. `build()` enforces the EPC rules the XSD misses (the XSD allows a
140-character name; SEPA allows 70). It does not send payments or certify bank
acceptance.

<ul class="feature-grid">
<li><strong>Checked value types</strong><p>An <code>Iban</code> has passed mod-97 <em>and</em> the recorded national BBAN structure. An <code>IsoDate</code> is a real calendar day. Structured/hybrid addresses require town and country; optional content is validated when building.</p></li>
<li><strong>Log-safe accounts</strong><p><code>Debug</code> prints <code>Iban(DE…3000)</code>, never the full account — in builder inputs and parsed bank reports alike. Errors carry no input values.</p></li>
<li><strong>Integer money</strong><p>Monetary values use integer hundredths. Currency and direction remain explicit; no floating-point rounding.</p></li>
<li><strong>Faithful observations</strong><p>Unreadable amounts and directions remain visible. Signing returns <code>None</code> when the reported facts do not support a figure.</p></li>
<li><strong>Match reports to payments</strong><p>Status reports, statement lines and recall answers expose the same references: end-to-end id, UETR, mandate, remittance. One matcher compares only the keys both sides carry and reports a contradiction instead of guessing.</p></li>
<li><strong>Errors name the row</strong><p>A failure reports the ISO element <em>and</em> the group and transaction index — actionable in a collection run of ten thousand.</p></li>
<li><strong>Independent schema fixtures</strong><p>The generated fixture matrix is checked in CI against pinned ISO schemas and German GBIC 5 subsets. This is test evidence, not certification of every possible document.</p></li>
<li><strong>No transport or runtime</strong><p>Build strings or stream to your own writer. Storage and transport stay yours. Supply message IDs, creation timestamps and payment dates: the crate never reads the clock, so the same inputs rebuild the same file.</p></li>
<li><strong>Two required dependencies</strong><p><code>thiserror</code> and <code>quick-xml</code>. Serde and <code>time</code> are opt-in features.</p></li>
</ul>

## A collection run in one file

Sequence type lives on the payment group, so first and recurring collections
go in one file.

```rust
use sepa::{
    DirectDebitEntry, DirectDebitGroup, IsoDate, Pain008Builder, SequenceType,
    validate_creditor_id, validate_iban,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let creditor = validate_iban("DE89 3704 0044 0532 0130 00")?;
    let debtor = validate_iban("NL91ABNA0417164300")?;
    let ci = validate_creditor_id("DE98ZZZ09999999999")?;

    let created_at = "2026-07-15T09:00:00".parse()?; // recorded with the run

    let xml = Pain008Builder::new("Stadtwerke GmbH", "DD-2026-07-001", created_at)
        .add_group(
            DirectDebitGroup::new("Stadtwerke GmbH", &creditor, &ci, IsoDate::new(2026, 7, 20)?)
                .with_sequence_type(SequenceType::Frst)
                .add_entry(DirectDebitEntry::new(
                    "MND-1",
                    "2026-06-01".parse()?,
                    "Neu Kunde",
                    debtor.clone(),
                    5_000,
                    "E2E-1",
                )),
        )
        .add_group(
            DirectDebitGroup::new("Stadtwerke GmbH", &creditor, &ci, IsoDate::new(2026, 7, 18)?)
                .with_sequence_type(SequenceType::Rcur)
                .add_entry(DirectDebitEntry::new(
                    "MND-2",
                    "2024-06-01".parse()?,
                    "Alt Kunde",
                    debtor,
                    7_500,
                    "E2E-2",
                )),
        )
        .build()?;

    assert!(xml.contains("<SeqTp>FRST</SeqTp>"));
    assert!(xml.contains("<SeqTp>RCUR</SeqTp>"));
    Ok(())
}
```

`build()` returns a `Result`. The batch is checked against the EPC field rules
before any XML exists, so a rejected run never reaches your bank.

## Schemes covered

The scheme — not the message — carries the rules that decide whether a bank
accepts a file. Two schemes can share a message and share none of its rules.

| Scheme | | |
|---|---|---|
| **SCT** — Credit Transfer | `pain.001` · `pain.002` · `camt.05x` | ✅ |
| **SCT Inst** — Instant Credit Transfer | as SCT, `LclInstrm=INST` | ✅ |
| **SDD Core** | `pain.008` · `pain.007` · `pain.002` · `camt.05x` | ✅ |
| **SDD B2B** | as SDD Core, `LclInstrm=B2B` | ✅ |
| **OCT Inst** — One-Leg Out Instant | as SCT Inst, `SvcLvl=EOLO` | ✅ |

Verification of Payee *results* are read from `pain.002`. VoP, SEPA
Request-To-Pay and SPAA *requests* are REST APIs — SRTP's `pain.013`/`pain.014`
travel as JSON — so they are out of scope for a library that builds XML.

## Messages covered

| Direction | Message | What it is |
|---|---|---|
| 📤 Send | `pain.001` | Credit transfer — SCT, SCT Instant, **OCT Inst**, scheduled instant |
| 📤 Send | `pain.008` | Direct debit — CORE and B2B |
| 📤 Send | `pain.007` | Direct debit reversal — after settlement |
| 📤 Send | `camt.055` | Payment cancellation request; not proof of cancellation or return |
| 📥 Receive | `pain.002` | Status report, including Verification of Payee |
| 📥 Receive | `camt.029` | Resolution of investigation — the answer to a recall |
| 📥 Receive | `camt.052` | Intraday account report |
| 📥 Receive | `camt.053` | End-of-day statement |
| 📥 Receive | `camt.054` | Debit/credit notification and returns |

Plus IBAN and BIC validation, SEPA Creditor Identifiers, ISO 11649 RF
references, structured postal addresses, and the real EPC217-08 character
conversion table.
