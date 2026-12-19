+++
title = "Status reports & Verification of Payee"
description = "Parse pain.002 status reports in Rust: Verification of Payee outcomes, reject reason codes with their ISO names, and why a rejection explains itself at only one of three levels."
weight = 7
+++

`parse_pain002` reads `pain.002` 001.10, 001.03, 002.03 and 003.03; see
[reader contracts](@/docs/reader-contracts.md) for limits. Parsing is not XSD
validation.

## Acceptance and rejection

```rust,no_run
use sepa::parse_pain002;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let xml = std::fs::read_to_string("status-report.xml")?;
    let doc = parse_pain002(&xml)?;

    if doc.is_fully_accepted() {
        println!("accepted");
    } else {
        for tx in doc.rejected_transactions() {
            // `OrgnlEndToEndId` is optional in every version, so this is an
            // Option rather than a stand-in you cannot tell apart from real data.
            // `tx.refs` also carries `OrgnlInstrId`, `OrgnlUETR` and the mandate.
            match tx.refs.end_to_end_id.as_deref() {
                Some(id) => println!("{id} rejected: {:?}", tx.reason_codes),
                None => println!("unattributable rejection: {:?}", tx.reason_codes),
            }
        }
    }
    Ok(())
}
```

`ACTC` means the file was technically valid, not that money moved. `ACSC` is
settlement completed. `PaymentStatus::is_final` tells the two apart when you
need to wait for a terminal state.

## Inspect every level

Reasons can appear at group, payment-information or transaction level.
`rejected_transactions()` only covers transaction rows; `reason_codes()` gathers
reasons from all three levels:

```rust
use sepa::parse_pain002;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<Document xmlns="urn:iso:std:iso:20022:tech:xsd:pain.002.001.10">
 <CstmrPmtStsRpt><GrpHdr><MsgId>M</MsgId></GrpHdr>
  <OrgnlGrpInfAndSts>
    <OrgnlMsgId>DD-1</OrgnlMsgId><OrgnlMsgNmId>pain.008.001.08</OrgnlMsgNmId>
    <GrpSts>RJCT</GrpSts>
    <StsRsnInf><Rsn><Cd>DUPL</Cd></Rsn>
      <AddtlInf>MsgId already received</AddtlInf></StsRsnInf>
  </OrgnlGrpInfAndSts>
 </CstmrPmtStsRpt></Document>"#;

    let doc = parse_pain002(xml)?;
    assert!(!doc.is_fully_accepted());
    assert!(doc.rejected_transactions().is_empty()); // nothing to iterate
    let reasons = doc.reason_codes();                     // but there is a reason
    assert_eq!(reasons[0].name(), Some("Duplicate Payment"));
    assert_eq!(doc.group_additional_info, ["MsgId already received"]);
    Ok(())
}
```

`ReasonCode` knows every code in the EPC's reason-code guidance for SDD
(EPC173-14), SCT (EPC135-18), SCT Inst (EPC059-18) and OCT Inst (EPC237-22),
each with its ISO name. A bank-specific code stays `ReasonCode::Other`, exactly as sent.
`is_customer_decision()` is true only for `MD06` (refund), `MS02` (refusal)
and `SL01` (a block the debtor set at their bank): collections not to present
again.

## Verification of Payee

DK Anlage 3 section 2.2.6 defines these VoP outcomes in pain.002.001.10: since
V3.9 (12 March 2025,
[archive](https://www.ebics.de/fileadmin/unsecured/anlage3/anlage3_archiv/Anlage3_Archiv_V3_9.zip)),
unchanged in V26.11 (9 April 2026, effective 15 November 2026,
[data formats](https://www.ebics.de/de/datenformate)). They are **DK customer-profile
semantics**, not a universal EPC mapping, and separate from the EPC103-24
inter-PSP API. The codes do not establish liability or settlement.

```rust,no_run
use sepa::{VerificationOutcome, parse_pain002};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let xml = std::fs::read_to_string("status-report.xml")?;

    for block in &parse_pain002(&xml)?.payment_info_statuses {
        // A file of hundreds reports counts per outcome and itemises only
        // what needs a decision.
        for bucket in &block.status_counts {
            // `count` is None when the reported number is unreadable.
            match bucket.count {
                Some(n) => println!("{n} x {:?}", bucket.status),
                None => println!("? x {:?} (count was {:?})", bucket.status, bucket.count_raw),
            }
        }

        for tx in &block.transactions {
            match tx.status.as_ref().and_then(|s| s.verification()) {
                Some(VerificationOutcome::CloseMatch) => {
                    // Reported text is not authentication of the payee.
                    println!("close match, bank holds: {:?}", tx.additional_info);
                }
                Some(VerificationOutcome::NoMatch) => {
                    println!("no match — payer decision required under the applicable process");
                }
                Some(VerificationOutcome::NotApplicable) => {
                    println!("verification not applicable");
                }
                Some(VerificationOutcome::Match) | None => {}
            }
        }
    }
    Ok(())
}
```

| Code | Outcome | What to do |
|---|---|---|
| `RCVC` | Match | Name matched; payment acceptance is separate |
| `RVMC` | Close match | Show the returned name and let the payer confirm |
| `RVNM` | No match | Escalate under the applicable payer-decision process |
| `RVNA` | Not applicable | No answer, a timeout, or a bank outside the scheme |

A verification status is **not** an acceptance: `is_accepted()` is `false` for
`RCVC`; use `verification()` for the name check.

## Reason codes

Rejections carry an ISO reason code: `AC01` wrong account, `AC04` closed,
`AC06` blocked, `AM04` insufficient funds, `MD01` no valid mandate, `MD06`
debtor revoked. Unknown codes are carried through, not dropped.
