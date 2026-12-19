+++
title = "Recalls & cancellations (camt.055, camt.029)"
description = "Stop a SEPA payment before it settles with camt.055 in Rust and read the camt.029 answer: cancellation scopes, mandatory reasons, and why PDCR is no outcome."
weight = 6
+++

A **recall** is you asking your bank to stop a file you have already sent, before
it settles. It is a `camt.055` Customer Payment Cancellation Request, and the
answer comes back as a `camt.029` Resolution of Investigation.

"Cancel" covers three different SEPA messages:

| You want to | Message | Kind |
|---|---|---|
| Stop a file you just submitted | `camt.055` | a **request** — the bank may refuse |
| Give back a direct debit that settled | [`pain.007`](@/docs/reversals.md) | an **instruction** — the money moves |
| Learn a payment came back | [`camt.054`](@/docs/bank-statements.md) | a **report** — after the fact |

Whether a cancellation is possible depends on the payment's processing state
and the bank. The DFÜ-Abkommen names only `camt.055.001.05` and
`camt.029.001.06`, so there is no version to choose.

## Three scopes, and they are alternatives

A recall names the whole file, a whole `PmtInf` group, or individual
transactions. The XSD allows mixing them; the builder treats them as
alternatives and rejects a mix.

### Named transactions

The usual case: one row in a run was wrong.

```rust
use sepa::{
    Camt055Builder, CancellationEntry, CancellationGroup, CancellationReason,
    DirectDebitEntry, DirectDebitGroup, IsoDate, OriginalMessage, Pain008Builder,
    validate_bic, validate_creditor_id, validate_iban,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let iban = validate_iban("DE89370400440532013000")?;
    let ci   = validate_creditor_id("DE98ZZZ09999999999")?;

    // The run that went out this morning.
    let submitted = Pain008Builder::new(
        "Stadtwerke GmbH",
        "DD-2026-07-001",
        "2026-07-15T09:00:00".parse()?,
    )
        .add_group(
            DirectDebitGroup::new("Stadtwerke GmbH", &iban, &ci, IsoDate::new(2026, 7, 20)?)
                .with_payment_info_id("PMT-2026-07-A")
                .add_entry(DirectDebitEntry::new(
                    "MND-1", "2024-06-01".parse()?, "Max Mustermann", iban.clone(), 7_500, "E2E-1",
                )),
        );

    let recall = Camt055Builder::new(
        "CXL-2026-07-001",                              // Assgnmt/Id — the case key
        "2026-07-16T08:00:00".parse()?,                 // Assgnmt/CreDtTm — yours to record
        "Stadtwerke GmbH",                              // Assgnr — you
        validate_bic("COBADEFFXXX")?,                   // Assgne — your bank
        OriginalMessage::from_direct_debit(&submitted), // MsgId, CreDtTm and totals
    )
    .add_group(
        CancellationGroup::new("PMT-2026-07-A")
            .add_entry(CancellationEntry::new("E2E-1", CancellationReason::Dupl)),
    )
    .build()?;

    assert!(recall.contains("<OrgnlEndToEndId>E2E-1</OrgnlEndToEndId>"));
    assert!(recall.contains("<Cd>DUPL</Cd>"));
    Ok(())
}
```

`OriginalMessage::from_direct_debit` (and `from_credit_transfer` for pain.001)
takes the original **builder**, so `OrgnlMsgId`, `OrgnlCreDtTm` and the totals
match what was submitted. `OriginalMessage::new` describes an original by hand;
without a known creation time, `OrgnlCreDtTm` is omitted.

### A whole group

```rust
use sepa::{Camt055Builder, CancellationGroup, CancellationReason, OriginalMessage, validate_bic};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let at: sepa::IsoDateTime = "2026-07-16T08:00:00".parse()?;
    let base = || Camt055Builder::new(
        "CXL-1",
        at,
        "Stadtwerke GmbH",
        validate_bic("COBADEFFXXX").unwrap(),
        OriginalMessage::new("DD-2026-07-001", "pain.008.001.08"),
    );
    let xml = base()
        .add_group(
            CancellationGroup::new("PMT-2026-07-A")
                .cancel_whole_group(CancellationReason::Upay)
                .with_additional_info("Lauf zurueckgezogen"),
        )
        .build()?;

    assert!(xml.contains("<PmtInfCxl>true</PmtInfCxl>"));
    Ok(())
}
```

### The whole file

```rust
use sepa::{Camt055Builder, CancellationReason, OriginalMessage, validate_bic};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let at: sepa::IsoDateTime = "2026-07-16T08:00:00".parse()?;
    let base = || Camt055Builder::new(
        "CXL-1",
        at,
        "Stadtwerke GmbH",
        validate_bic("COBADEFFXXX").unwrap(),
        OriginalMessage::new("DD-2026-07-001", "pain.008.001.08"),
    );
    let xml = base()
        .cancel_whole_message(CancellationReason::Tech)
        .with_additional_info("Fehlerhafter Lauf")
        .build()?;

    assert!(xml.contains("<GrpCxl>true</GrpCxl>"));
    Ok(())
}
```

Combining scopes is refused:

```rust
use sepa::{Camt055Builder, CancellationEntry, CancellationGroup, CancellationReason,
           OriginalMessage, ValidationError, validate_bic};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let err = Camt055Builder::new(
        "CXL-1",
        "2026-07-15T09:00:00".parse()?,
        "Stadtwerke GmbH",
        validate_bic("COBADEFFXXX")?,
        OriginalMessage::new("DD-1", "pain.008.001.08"),
    )
    .cancel_whole_message(CancellationReason::Tech)
    .add_group(
        CancellationGroup::new("PMT-A")
            .add_entry(CancellationEntry::new("E2E-1", CancellationReason::Tech)),
    )
    .build()
    .unwrap_err();

    assert!(matches!(err.kind, ValidationError::MutuallyExclusive { .. }));
    Ok(())
}
```

## A reason is mandatory

ISO types `CxlRsnInf` as optional, but no bank can act on a recall without a
reason, so it is a constructor argument on all three scopes.

| Code | Means |
|---|---|
| `DUPL` | Sent twice |
| `TECH` | A technical problem produced the instruction |
| `FRAD` | The instruction is fraudulent |
| `UPAY` | The payment was not due |
| `CUST` | The customer asked, no further reason given |
| `AGNT` · `CURR` · `CUTA` | Wrong agent, wrong currency, replaced by a technical transfer |

`CancellationReason5Code` is a **closed** enumeration, so an unrecognised code
is written to the `Prtry` branch instead of `Cd`:

```rust
use sepa::CancellationReason;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let local: CancellationReason = "XY99".parse()?;
    assert!(!local.is_iso_code());          // → <Rsn><Prtry>XY99</Prtry></Rsn>
    assert!(CancellationReason::Dupl.is_iso_code()); // → <Rsn><Cd>DUPL</Cd></Rsn>
    Ok(())
}
```

## Reading the answer

Nothing has been cancelled until the `camt.029` says so. Match it to your
request by `RslvdCase/Id`, which echoes the `Assgnmt/Id` you sent.

```rust
use sepa::{parse_camt029, CancellationStatus};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
    <Document xmlns="urn:iso:std:iso:20022:tech:xsd:camt.029.001.06">
      <RsltnOfInvstgtn>
        <Assgnmt><Id>RES-1</Id>
          <Assgnr><Agt><FinInstnId><BICFI>COBADEFFXXX</BICFI></FinInstnId></Agt></Assgnr>
          <Assgne><Pty><Nm>Stadtwerke GmbH</Nm></Pty></Assgne>
          <CreDtTm>2026-07-15T14:02:00</CreDtTm></Assgnmt>
        <RslvdCase><Id>CXL-2026-07-001</Id>
          <Cretr><Pty><Nm>Stadtwerke GmbH</Nm></Pty></Cretr></RslvdCase>
        <Sts><Conf>CNCL</Conf></Sts>
        <CxlDtls>
          <OrgnlPmtInfAndSts>
            <OrgnlPmtInfId>PMT-2026-07-A</OrgnlPmtInfId>
            <TxInfAndSts>
              <OrgnlEndToEndId>E2E-1</OrgnlEndToEndId>
              <TxCxlSts>ACCR</TxCxlSts>
            </TxInfAndSts>
          </OrgnlPmtInfAndSts>
        </CxlDtls>
      </RsltnOfInvstgtn>
    </Document>"#;

    let answer = parse_camt029(xml)?;
    assert_eq!(answer.resolved_case_id.as_deref(), Some("CXL-2026-07-001"));
    assert!(answer.is_accepted());

    let tx = answer.transactions().next().unwrap();
    assert_eq!(tx.refs.end_to_end_id.as_deref(), Some("E2E-1"));
    assert_eq!(tx.status, Some(CancellationStatus::Accepted));
    Ok(())
}
```

### `PDCR` is not an answer yet

`ACCR` is accepted, `RJCR` rejected and **`PDCR` pending** — the bank has not
resolved the case yet. Check `is_final()` before posting either way.

```rust,no_run
use sepa::parse_camt029;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let xml = "";
    let answer = parse_camt029(xml)?;
    if !answer.is_final() {
        // Still open. Wait for the next camt.029; do not post it either way.
    } else if answer.is_accepted() {
        // Stopped.
    } else {
        for reason in answer.rejection_reasons() {
            if reason.is_already_returned() {
              println!("bank reports an existing return; reconcile before further action");
            }
        }
    }
    Ok(())
}
```

### Reasons may sit at any level

As with [status reports](@/docs/status-reports.md), a refusal of the *whole*
request carries no transaction blocks. `rejection_reasons()` gathers all three
levels, and `is_accepted()` treats a document with no statuses as *not*
accepted.

```rust
use sepa::{parse_camt029, RejectionReason};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let xml = r#"<Document xmlns="urn:iso:std:iso:20022:tech:xsd:camt.029.001.06">
      <RsltnOfInvstgtn>
        <Assgnmt><Id>RES-2</Id><CreDtTm>2026-07-15T14:02:00</CreDtTm></Assgnmt>
        <RslvdCase><Id>CXL-2026-07-001</Id></RslvdCase>
        <Sts><Conf>RJCR</Conf></Sts>
        <CxlDtls>
          <OrgnlGrpInfAndSts>
            <OrgnlMsgId>DD-2026-07-001</OrgnlMsgId>
            <OrgnlMsgNmId>pain.008.001.08</OrgnlMsgNmId>
            <GrpCxlSts>RJCR</GrpCxlSts>
            <CxlStsRsnInf><Rsn><Cd>ARDT</Cd></Rsn>
              <AddtlInf>Bereits ausgefuehrt</AddtlInf></CxlStsRsnInf>
          </OrgnlGrpInfAndSts>
        </CxlDtls>
      </RsltnOfInvstgtn></Document>"#;

    let answer = parse_camt029(xml)?;
    assert_eq!(answer.transactions().count(), 0, "no transaction blocks at all");
    assert!(!answer.is_accepted());
    assert_eq!(answer.rejection_reasons(), [&RejectionReason::Ardt]);
    Ok(())
}
```

## The refusal codes

| Code | Means | What is left |
|---|---|---|
| `ARDT` | Transaction already returned | Reconcile the existing return; do not infer another reversal |
| `AC04` | The account is closed | Nothing through the schemes |
| `AM04` | Insufficient funds to return | Nothing through the schemes |
| `CUST` | The beneficiary refused | Nothing through the schemes |
| `NOAS` | No answer from the beneficiary | Follow up with the bank; no posting decision is implied |
| `NOOR` | The bank cannot find the original | Check the `MsgId` and `PmtInfId` you sent |
| `LEGL` · `AGNT` | Refused for legal reasons, or by an agent | Nothing through the schemes |

`is_already_returned()` identifies `ARDT`, which reports an existing return —
not permission for another reversal.

## What is checked before anything is written

| Rule | Why |
|---|---|
| At least one scope is named | Every part of `Undrlyg` is optional in the XSD, so a recall that cancels nothing is schema-valid |
| Scopes are not mixed | A mixed scope is ambiguous |
| A group names a whole-group cancellation **or** transactions | Same rule at group level |
| `OrgnlPmtInfId` is unique across groups | Two blocks naming one submitted group leave the bank to guess |
| `AddtlInf` ≤ 105 characters | `Max105Text` |
| Original transaction count ≤ 15 digits | The pinned original-group count bound; zero remains accepted |
| Original control sum ≤ 18 decimal digits | Schema precision in hundredths; signed and representable trailing-zero values remain accepted |
| The assignee BIC fits the schema's pattern | `camt.055.001.05` writes `BICFI` with the letters-only pattern; see [identifiers](@/docs/identifiers.md) |
