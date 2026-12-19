+++
title = "Matching reports to payments"
description = "Reconcile pain.002 status reports, camt.052/053/054 statement lines and camt.029 recall answers against your own payments in Rust: end-to-end id, UETR, mandate, remittance and a conflict-aware matcher."
weight = 9
+++

A bank answers a payment you sent in up to three messages: a `pain.002` status
report, a `camt.052/053/054` statement line, and, after a recall, a
`camt.029`. Each names the original transaction with the same keys, and every
reader in this crate exposes them under the same names, so one matching routine
covers all three.

| Field | pain.002 | camt `TxDtls` | camt.029 |
|---|---|---|---|
| `refs` | `tx.refs` | `detail.refs` | `tx.refs` |
| `remittance` | `tx.remittance` (`OrgnlTxRef/RmtInf`) | `detail.remittance` | `tx.remittance` |

## The keys

`TransactionRefs` holds nine optional keys, each exactly as the bank reported
it. An empty element reads as absent, and nothing is copied down from a parent
block, so a key on a transaction is one the bank stated *for that transaction*.

| Key | pain.002 | camt `Refs` | camt.029 |
|---|---|---|---|
| `end_to_end_id` | `OrgnlEndToEndId` | `EndToEndId` | `OrgnlEndToEndId` |
| `uetr` | `OrgnlUETR` (001.10) | `UETR` (001.08+) | — |
| `instruction_id` | `OrgnlInstrId` | `InstrId` | `OrgnlInstrId` |
| `transaction_id` | — | `TxId` | `OrgnlTxId` |
| `account_servicer_ref` | `AcctSvcrRef` | `AcctSvcrRef` | — |
| `clearing_system_ref` | `ClrSysRef` | `ClrSysRef` | `OrgnlClrSysRef` |
| `mandate_id` | `OrgnlTxRef/MndtRltdInf/MndtId` | `MndtId` | `OrgnlTxRef/MndtRltdInf/MndtId` |
| `payment_info_id` | — (on the block) | `PmtInfId` | — (on the block) |
| `message_id` | `OrgnlGrpInf/OrgnlMsgId` | `MsgId` | `OrgnlGrpInf/OrgnlMsgId` |

Which keys arrive is the bank's choice. Under the German DFÜ-Abkommen
(Anlage 3 V26.11), a SEPA status report leaves `OrgnlUETR`, `AcctSvcrRef` and
`ClrSysRef` unallocated, and an SCT Inst notification carries only
`EndToEndId`, `TxId` and `AcctSvcrRef`. The UETR mostly appears on cross-border
payments.

## Matching

Describe your own payment with the keys you know, and ask each reported record
whether it refers to it:

```rust
use sepa::{parse_pain002, RefKey, RefMatch, TransactionRefs};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let xml = r#"<Document xmlns="urn:iso:std:iso:20022:tech:xsd:pain.002.001.10">
  <CstmrPmtStsRpt>
    <GrpHdr><MsgId>M</MsgId><CreDtTm>2026-07-21T09:00:00</CreDtTm></GrpHdr>
    <OrgnlGrpInfAndSts><OrgnlMsgId>DD-1</OrgnlMsgId></OrgnlGrpInfAndSts>
    <OrgnlPmtInfAndSts><OrgnlPmtInfId>PMT-1</OrgnlPmtInfId>
      <TxInfAndSts>
        <OrgnlEndToEndId>INV-2026-0815</OrgnlEndToEndId>
        <TxSts>RJCT</TxSts><StsRsnInf><Rsn><Cd>AC04</Cd></Rsn></StsRsnInf>
        <OrgnlTxRef><MndtRltdInf><MndtId>MND-0815</MndtId></MndtRltdInf></OrgnlTxRef>
      </TxInfAndSts>
    </OrgnlPmtInfAndSts>
  </CstmrPmtStsRpt>
</Document>"#;

    let mine = TransactionRefs::default()
        .with(RefKey::EndToEndId, "INV-2026-0815")
        .with(RefKey::MandateId, "MND-0815");

    for tx in parse_pain002(xml)?.rejected_transactions() {
        match tx.refs.matches(&mine) {
            RefMatch::Matched(key) => println!("rejected, matched by {key}: {:?}", tx.reason_codes),
            RefMatch::Conflict(key) => println!("same-looking payment, but {key} disagrees"),
            RefMatch::Unrelated => {}
            _ => {}
        }
    }
    Ok(())
}
```

The rules are deliberately few:

- Only keys **both** sides carry are compared, strongest first (UETR,
  end-to-end, instruction, transaction, account servicer, clearing system).
- Any compared key that differs is a `Conflict`. A conflict outranks every
  agreement: two references that contradict each other cannot both be right,
  and choosing one by priority hides exactly the case a human should look at.
- The mandate, payment-information and message ids are shared by many
  transactions. They can contradict a match but never establish one.
- `EndToEndId` = `NOTPROVIDED`, the EPC placeholder for "no reference given",
  is not a key: two payments without a reference do not share one.
- The UETR is a UUID, so its hex case is insignificant. Every other key
  compares exactly.

On a cross-border payment, a bank that replaced an invalid UETR answers `ACWC`
and reports its **own** UETR. Matching then shows the conflict; it is the
status that tells you why.

## Remittance

`Remittance` keeps every `Ustrd` line and every structured creditor reference
(`Strd/CdtrRefInf`) in document order. `text()` joins the lines with a single
space for display; `creditor_reference()` is the first structured reference,
the one the EPC allows; `rf()` reads it as an ISO 11649 RF reference.

```rust
use sepa::parse_camt053;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let xml = r#"<Document xmlns="urn:iso:std:iso:20022:tech:xsd:camt.053.001.08">
  <BkToCstmrStmt><GrpHdr><MsgId>M</MsgId><CreDtTm>2026-07-21T23:59:00</CreDtTm></GrpHdr>
    <Stmt><Id>S</Id>
      <Ntry><Amt Ccy="EUR">120.00</Amt><CdtDbtInd>CRDT</CdtDbtInd>
        <NtryDtls><TxDtls>
          <Refs><EndToEndId>NOTPROVIDED</EndToEndId><UETR>8a562c67-ca16-48ba-b074-65581be6f001</UETR></Refs>
          <RmtInf>
            <Strd><CdtrRefInf><Tp><CdOrPrtry><Cd>SCOR</Cd></CdOrPrtry><Issr>ISO</Issr></Tp>
              <Ref>RF18539007547034</Ref></CdtrRefInf></Strd>
          </RmtInf>
        </TxDtls></NtryDtls>
      </Ntry>
    </Stmt>
  </BkToCstmrStmt>
</Document>"#;

    let entry = &parse_camt053(xml)?.statements[0].entries[0];
    let remittance = entry.remittance().expect("one detail");
    let reference = remittance.creditor_reference().expect("structured");
    assert_eq!(reference.rf()?.as_str(), "RF18539007547034");
    assert_eq!(entry.uetr(), Some("8a562c67-ca16-48ba-b074-65581be6f001"));

    Ok(())
}
```

The check digits catch typing errors; they say nothing about who paid.

## The creditor identifier

On a direct debit, `detail.creditor_id` (camt) and `tx.original_creditor_id`
(pain.002) carry the SEPA creditor identifier. In camt it comes from the
creditor's private identification with scheme name `SEPA`, where DK Anlage 3
puts it "as in pain.008"; another identification of the creditor, such as a
customer number, is not reported there.
