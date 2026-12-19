+++
title = "SEPA direct debits (pain.008)"
description = "Build SEPA Direct Debit files (pain.008) in Rust: CORE and B2B, FRST and RCUR in one file, TARGET business days, mandate amendments and SMNDA."
weight = 4
+++

A direct debit is money you collect. The message is `pain.008`, defaulting to
`pain.008.001.08`. Every collection needs a **mandate** (the debtor's
authorisation) and a **Creditor Identifier**, which `DirectDebitGroup::new`
takes as an argument.

## A realistic collection run

`SeqTp` sits at payment-group level, so first and recurring collections go in
separate groups of the same file.

```rust
use sepa::{
    DirectDebitEntry, DirectDebitGroup, IsoDate, Pain008Builder, SequenceType,
    validate_creditor_id, validate_iban,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let creditor = validate_iban("DE89370400440532013000")?;
    let debtor = validate_iban("NL91ABNA0417164300")?;
    let ci = validate_creditor_id("DE98ZZZ09999999999")?;

    let run = Pain008Builder::new(
        "Stadtwerke GmbH",
        "DD-2026-07-001",
        "2026-07-15T09:00:00".parse()?,
    )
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
        );

    let xml = run.build()?;
    assert!(xml.contains("<SeqTp>FRST</SeqTp>"));
    assert!(xml.contains("<SeqTp>RCUR</SeqTp>"));
    Ok(())
}
```

| Sequence type | Meaning |
|---|---|
| `FRST` | First collection under a newly activated mandate |
| `RCUR` | Every subsequent collection |
| `FNAL` | Final collection; the mandate ends after it |
| `OOFF` | One-off — no `FRST`/`RCUR` lifecycle at all |

## Checking a run before it is sent

Every builder reads back what it will emit: `with_*` sets a value, the bare
name reads it. Assert on the plan, not on XML text:

```rust
use sepa::{
    DirectDebitEntry, DirectDebitGroup, IsoDate, Pain008Builder, SequenceType,
    validate_creditor_id, validate_iban,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let creditor = validate_iban("DE89370400440532013000")?;
    let debtor = validate_iban("NL91ABNA0417164300")?;
    let ci = validate_creditor_id("DE98ZZZ09999999999")?;
    let signed = IsoDate::new(2026, 6, 1)?;

    // One mandate, collected twice in one week.
    let run = Pain008Builder::new("Stadtwerke GmbH", "DD-W1", "2027-01-04T08:00:00".parse()?)
        .add_group(
            DirectDebitGroup::new("Stadtwerke GmbH", &creditor, &ci, IsoDate::new(2027, 1, 5)?)
                .with_sequence_type(SequenceType::Frst)
                .add_entry(DirectDebitEntry::new("MND-7", signed, "Max Mustermann", debtor.clone(), 4_200, "E2E-1")),
        )
        .add_group(
            DirectDebitGroup::new("Stadtwerke GmbH", &creditor, &ci, IsoDate::new(2027, 1, 8)?)
                .with_sequence_type(SequenceType::Rcur)
                .add_entry(DirectDebitEntry::new("MND-7", signed, "Max Mustermann", debtor, 1_000, "E2E-2")),
        );

    let [first, second] = run.groups() else { panic!("two groups") };
    assert_eq!(first.sequence_type(), SequenceType::Frst);
    assert_eq!(second.collection_date(), IsoDate::new(2027, 1, 8)?);
    assert_eq!(second.entries()[0].mandate_ref, "MND-7");

    // The PmtInfId each group will carry, as status reports quote it back.
    assert_eq!(run.effective_payment_info_id(1).as_deref(), Some("DD-W1-2"));
    Ok(())
}
```

Groups are emitted in insertion order with the values as set (text after the
[character-set policy](@/docs/validation.md)). `build()` enforces the EPC
rules; CI validates the output against the ISO and DK schemas.

## Choosing the collection date

The collection date (`ReqdColltnDt`) must be a TARGET business day: TARGET is
closed on weekends, 1 January, Good Friday, Easter Monday, 1 May and 25–26
December (Guideline (EU) 2022/912). The file must reach your bank before its
cut-off, which the bank sets.

```rust
use sepa::IsoDate;

fn main() -> Result<(), sepa::DateError> {
    let wanted = IsoDate::new(2026, 4, 3)?;                 // Good Friday
    let due = if wanted.is_target_day() { wanted } else { wanted.next_target_day()? };
    assert_eq!(due.to_string(), "2026-04-07");               // after Easter Monday

    // The last inter-bank day before the due date.
    assert_eq!(due.previous_target_day()?.to_string(), "2026-04-02");
    Ok(())
}
```

## CORE and B2B

| Scheme | Debtor | Notes |
|---|---|---|
| `Core` | Consumers and businesses | Default. Eight-week no-reason refund for authorised collections |
| `B2b` | Businesses only | No no-reason refund for authorised collections; the debtor's bank verifies the mandate |

Both can appear in one file, as separate groups:

```rust
use sepa::pain008::DirectDebitScheme;
use sepa::{DirectDebitGroup, IsoDate, validate_creditor_id, validate_iban};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let iban = validate_iban("DE89370400440532013000")?;
    let ci = validate_creditor_id("DE98ZZZ09999999999")?;

    let b2b = DirectDebitGroup::new("Stadtwerke GmbH", &iban, &ci, IsoDate::new(2026, 7, 20)?)
        .with_scheme(DirectDebitScheme::B2b);

    assert_eq!(b2b.entry_count(), 0);
    Ok(())
}
```

## Mandate amendments

Report applicable mandate changes on the next collection. Missing or invalid
mandate information can result in an `MD02` rejection.

```rust
use sepa::{DirectDebitEntry, MandateAmendment, validate_iban};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let debtor = validate_iban("NL91ABNA0417164300")?;

    let entry = DirectDebitEntry::new(
        "MND-1",
        "2024-06-01".parse()?,
        "Max Mustermann",
        debtor,
        7_500,
        "E2E-1",
    )
    // The debtor moved to a different account or bank.
    .with_amendment(MandateAmendment::debtor_account_changed());

    assert!(entry.amendment.is_some());
    Ok(())
}
```

The other cases are `creditor_id_changed`, `creditor_name_changed`,
`mandate_id_changed` and `debtor_iban_changed`. The crate rejects an amendment
carrying no actual change.

> **`SMNDA` placement.** *Same mandate, new debtor account* goes in
> `OrgnlDbtrAcct` (EPC placement); the legacy German schema
> only allows `OrgnlDbtrAgt`, which the crate uses when that schema is
> selected. Stating the previous IBAN and marking `SMNDA` fill the same
> element, so setting both is an error.

An amendment does **not** reset the sequence type to `FRST`. Carry on with
`RCUR` if that is where the mandate was.

## See also

- [Recalls](@/docs/recalls.md) — stopping this file *before* it settles
- [Reversals](@/docs/reversals.md) — sending a settled collection back
- [Bank statements](@/docs/bank-statements.md) — matching a batch booking to this file
