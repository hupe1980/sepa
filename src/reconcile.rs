//! Reconciliation keys shared by every report reader.
//!
//! A bank echoes the identity of the payment it is reporting on in several
//! ways: the references the payer chose, the identifiers the banks assigned,
//! and the remittance information the payment carried. Each reader exposes
//! them through the same two records, so one matching routine covers a
//! status report, a statement line and a cancellation status:
//!
//! - [`TransactionRefs`]: the nine reference keys, each exactly as reported;
//! - [`Remittance`]: the free-text lines and structured creditor references.
//!
//! | Key | pain.002 | camt.052/053/054 `Refs` | camt.029 |
//! |---|---|---|---|
//! | [`message_id`](TransactionRefs::message_id) | `OrgnlGrpInf/OrgnlMsgId` | `MsgId` | `OrgnlGrpInf/OrgnlMsgId` |
//! | [`payment_info_id`](TransactionRefs::payment_info_id) | — | `PmtInfId` | — |
//! | [`instruction_id`](TransactionRefs::instruction_id) | `OrgnlInstrId` | `InstrId` | `OrgnlInstrId` |
//! | [`end_to_end_id`](TransactionRefs::end_to_end_id) | `OrgnlEndToEndId` | `EndToEndId` | `OrgnlEndToEndId` |
//! | [`uetr`](TransactionRefs::uetr) | `OrgnlUETR` (`.001.10`) | `UETR` (`.001.08`+) | — |
//! | [`transaction_id`](TransactionRefs::transaction_id) | — | `TxId` | `OrgnlTxId` |
//! | [`mandate_id`](TransactionRefs::mandate_id) | `OrgnlTxRef/MndtRltdInf/MndtId` | `MndtId` | `OrgnlTxRef/MndtRltdInf/MndtId` |
//! | [`account_servicer_ref`](TransactionRefs::account_servicer_ref) | `AcctSvcrRef` | `AcctSvcrRef` | — |
//! | [`clearing_system_ref`](TransactionRefs::clearing_system_ref) | `ClrSysRef` | `ClrSysRef` | `OrgnlClrSysRef` |
//!
//! A reader fills a key only from the transaction's own block. The payment
//! information id of a status report stays on
//! [`PaymentInfoStatus`](crate::PaymentInfoStatus), because copying it down
//! would present the crate's inference as the bank's statement.
//!
//! Which keys arrive is the bank's choice. Under the German DFÜ-Abkommen
//! (Anlage 3), a SEPA status report leaves `OrgnlUETR`, `AcctSvcrRef` and
//! `ClrSysRef` unallocated, and an SCT Inst notification carries only
//! `EndToEndId`, `TxId` and `AcctSvcrRef`.
//!
//! # Matching
//!
//! [`TransactionRefs::matches`] compares two reference sets on the keys both
//! carry and reports the deciding key — or the key that contradicts:
//!
//! ```
//! use sepa::{RefKey, RefMatch, TransactionRefs};
//!
//! // What the caller knows about its own payment.
//! let mine = TransactionRefs::default()
//!     .with(RefKey::EndToEndId, "INV-2026-001")
//!     .with(RefKey::Uetr, "8a562c67-ca16-48ba-b074-65581be6f001");
//!
//! // What a bank reported, e.g. `tx.refs` from a pain.002.
//! let reported = TransactionRefs::default()
//!     .with(RefKey::EndToEndId, "INV-2026-001")
//!     .with(RefKey::Uetr, "8A562C67-CA16-48BA-B074-65581BE6F001");
//! assert_eq!(mine.matches(&reported), RefMatch::Matched(RefKey::Uetr));
//!
//! // Same end-to-end reference, different UETR: a conflict, never a match.
//! let other = TransactionRefs::default()
//!     .with(RefKey::EndToEndId, "INV-2026-001")
//!     .with(RefKey::Uetr, "0d9f2a4e-7c3b-4d1a-9e8f-123456789abc");
//! assert_eq!(mine.matches(&other), RefMatch::Conflict(RefKey::Uetr));
//! ```

use std::borrow::Cow;

use crate::reference::{RfReference, RfReferenceError};
use crate::xml::Node;

/// The EPC placeholder for "the payer gave no end-to-end reference".
///
/// It is reported faithfully, but two payments that both lack a reference do
/// not thereby share one, so it never takes part in matching.
const NOT_PROVIDED: &str = "NOTPROVIDED";

// ── RefKey ────────────────────────────────────────────────────────────────────

/// One reconciliation key of [`TransactionRefs`].
///
/// [`RefKey::ALL`] lists them from the strongest to the weakest. The first six
/// name one transaction ([`is_identifying`](Self::is_identifying)); the last
/// three name a mandate, a payment-information block or a message, which many
/// transactions share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum RefKey {
    /// Unique end-to-end transaction reference (`UETR`), a `UUIDv4`.
    Uetr,
    /// End-to-end reference the payer chose (`EndToEndId`).
    EndToEndId,
    /// Instruction reference between the instructing parties (`InstrId`).
    InstructionId,
    /// Interbank transaction reference (`TxId`).
    TransactionId,
    /// The account-servicing bank's reference (`AcctSvcrRef`).
    AccountServicerRef,
    /// The clearing system's reference (`ClrSysRef`).
    ClearingSystemRef,
    /// SEPA direct-debit mandate reference (`MndtId`).
    MandateId,
    /// Payment-information block of the original message (`PmtInfId`).
    PaymentInfoId,
    /// The original message (`MsgId`).
    MessageId,
}

impl RefKey {
    /// Every key, strongest first.
    pub const ALL: [Self; 9] = [
        Self::Uetr,
        Self::EndToEndId,
        Self::InstructionId,
        Self::TransactionId,
        Self::AccountServicerRef,
        Self::ClearingSystemRef,
        Self::MandateId,
        Self::PaymentInfoId,
        Self::MessageId,
    ];

    /// Whether this key names a single transaction, so that agreement on it
    /// can decide a match.
    ///
    /// Mandate, payment-information and message ids are shared by many
    /// transactions: they can contradict a match but never establish one.
    #[must_use]
    pub const fn is_identifying(self) -> bool {
        !matches!(
            self,
            Self::MandateId | Self::PaymentInfoId | Self::MessageId
        )
    }

    /// The ISO 20022 element name, e.g. `"UETR"`.
    #[must_use]
    pub const fn element(self) -> &'static str {
        match self {
            Self::Uetr => "UETR",
            Self::EndToEndId => "EndToEndId",
            Self::InstructionId => "InstrId",
            Self::TransactionId => "TxId",
            Self::AccountServicerRef => "AcctSvcrRef",
            Self::ClearingSystemRef => "ClrSysRef",
            Self::MandateId => "MndtId",
            Self::PaymentInfoId => "PmtInfId",
            Self::MessageId => "MsgId",
        }
    }
}

impl std::fmt::Display for RefKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.element())
    }
}

// ── RefMatch ──────────────────────────────────────────────────────────────────

/// The outcome of [`TransactionRefs::matches`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum RefMatch {
    /// Both sides carry this identifying key and agree on it, and no key both
    /// carry disagrees. The key is the strongest one that agreed.
    Matched(RefKey),
    /// Both sides carry this key and disagree. The key is the strongest one
    /// that disagreed; a conflict outranks any agreement.
    Conflict(RefKey),
    /// No identifying key is carried by both sides.
    Unrelated,
}

impl RefMatch {
    /// `true` only for [`Matched`](Self::Matched).
    #[must_use]
    pub const fn is_match(self) -> bool {
        matches!(self, Self::Matched(_))
    }
}

// ── TransactionRefs ───────────────────────────────────────────────────────────

/// The references that name one transaction, exactly as a bank reported them.
///
/// Every key is optional in every message, and an empty element is absent.
/// Values are never normalised: a UETR in upper case stays in upper case
/// (only [`matches`](Self::matches) treats its hex case as insignificant), and
/// the EPC placeholder `NOTPROVIDED` stays in
/// [`end_to_end_id`](Self::end_to_end_id). See the [module docs](self) for
/// which element fills which key in each message.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TransactionRefs {
    /// The original message, when reported at transaction level.
    pub message_id: Option<String>,
    /// The original payment-information block, when reported at transaction level.
    pub payment_info_id: Option<String>,
    /// Instruction reference (`InstrId`).
    pub instruction_id: Option<String>,
    /// End-to-end reference (`EndToEndId`), including the `NOTPROVIDED` placeholder.
    pub end_to_end_id: Option<String>,
    /// Unique end-to-end transaction reference (`UETR`), as reported.
    ///
    /// A bank that replaced an invalid UETR the customer sent answers `ACWC`
    /// and reports **its own** UETR here, so it can legitimately differ from
    /// the one submitted.
    pub uetr: Option<String>,
    /// Interbank transaction reference (`TxId`).
    pub transaction_id: Option<String>,
    /// SEPA direct-debit mandate reference (`MndtId`).
    pub mandate_id: Option<String>,
    /// The account-servicing bank's reference (`AcctSvcrRef`).
    pub account_servicer_ref: Option<String>,
    /// The clearing system's reference (`ClrSysRef`).
    pub clearing_system_ref: Option<String>,
}

impl TransactionRefs {
    /// The value of `key`, if reported.
    #[must_use]
    pub fn get(&self, key: RefKey) -> Option<&str> {
        match key {
            RefKey::Uetr => &self.uetr,
            RefKey::EndToEndId => &self.end_to_end_id,
            RefKey::InstructionId => &self.instruction_id,
            RefKey::TransactionId => &self.transaction_id,
            RefKey::AccountServicerRef => &self.account_servicer_ref,
            RefKey::ClearingSystemRef => &self.clearing_system_ref,
            RefKey::MandateId => &self.mandate_id,
            RefKey::PaymentInfoId => &self.payment_info_id,
            RefKey::MessageId => &self.message_id,
        }
        .as_deref()
    }

    /// Set `key` — for describing the caller's own payment to
    /// [`matches`](Self::matches).
    #[must_use]
    pub fn with(mut self, key: RefKey, value: impl Into<String>) -> Self {
        *self.slot_mut(key) = Some(value.into());
        self
    }

    /// `true` when no key is present.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        RefKey::ALL.iter().all(|&key| self.get(key).is_none())
    }

    /// Whether these references and `other` name the same transaction.
    ///
    /// Only keys **both** sides carry are compared, strongest first:
    ///
    /// - any compared key that differs is a [`Conflict`](RefMatch::Conflict) —
    ///   it outranks every agreement, because two references that contradict
    ///   each other cannot both be right;
    /// - otherwise the strongest agreeing *identifying* key is the
    ///   [`Matched`](RefMatch::Matched) key;
    /// - otherwise the outcome is [`Unrelated`](RefMatch::Unrelated). Two
    ///   sides that share only a mandate, a payment-information block or a
    ///   message are unrelated, not matched.
    ///
    /// The UETR compares ASCII-case-insensitively (it is a UUID); every other
    /// key compares exactly. An end-to-end id of `NOTPROVIDED` is treated as
    /// absent. The relation is symmetric.
    #[must_use]
    pub fn matches(&self, other: &Self) -> RefMatch {
        let mut matched = None;
        for key in RefKey::ALL {
            let (Some(mine), Some(theirs)) = (self.matching_value(key), other.matching_value(key))
            else {
                continue;
            };
            let equal = if key == RefKey::Uetr {
                mine.eq_ignore_ascii_case(theirs)
            } else {
                mine == theirs
            };
            if !equal {
                return RefMatch::Conflict(key);
            }
            if matched.is_none() && key.is_identifying() {
                matched = Some(key);
            }
        }
        matched.map_or(RefMatch::Unrelated, RefMatch::Matched)
    }

    fn matching_value(&self, key: RefKey) -> Option<&str> {
        self.get(key)
            .filter(|value| !(key == RefKey::EndToEndId && *value == NOT_PROVIDED))
    }

    const fn slot_mut(&mut self, key: RefKey) -> &mut Option<String> {
        match key {
            RefKey::Uetr => &mut self.uetr,
            RefKey::EndToEndId => &mut self.end_to_end_id,
            RefKey::InstructionId => &mut self.instruction_id,
            RefKey::TransactionId => &mut self.transaction_id,
            RefKey::AccountServicerRef => &mut self.account_servicer_ref,
            RefKey::ClearingSystemRef => &mut self.clearing_system_ref,
            RefKey::MandateId => &mut self.mandate_id,
            RefKey::PaymentInfoId => &mut self.payment_info_id,
            RefKey::MessageId => &mut self.message_id,
        }
    }

    /// The nine keys of a camt `TxDtls/Refs` block.
    pub(crate) fn from_camt_refs(refs: &Node) -> Self {
        // One pass over `Refs`; the first non-empty occurrence of each
        // element wins (the schema allows one).
        let mut out = Self::default();
        for child in &refs.children {
            if child.namespace != refs.namespace {
                continue;
            }
            let slot = match child.name.as_str() {
                "MsgId" => &mut out.message_id,
                "PmtInfId" => &mut out.payment_info_id,
                "InstrId" => &mut out.instruction_id,
                "EndToEndId" => &mut out.end_to_end_id,
                "UETR" => &mut out.uetr,
                "TxId" => &mut out.transaction_id,
                "MndtId" => &mut out.mandate_id,
                "AcctSvcrRef" => &mut out.account_servicer_ref,
                "ClrSysRef" => &mut out.clearing_system_ref,
                _ => continue,
            };
            if slot.is_none() {
                let value = child.text.trim();
                if !value.is_empty() {
                    *slot = Some(value.to_owned());
                }
            }
        }
        out
    }

    /// `OrgnlTxRef/MndtRltdInf/MndtId`, the mandate echoed by pain.002 and camt.029.
    pub(crate) fn original_mandate_id(original_reference: Option<&Node>) -> Option<String> {
        original_reference
            .and_then(|reference| reference.text_at(&["MndtRltdInf", "MndtId"]))
            .map(str::to_owned)
    }
}

// ── Remittance ────────────────────────────────────────────────────────────────

/// What a payment said about its purpose (`RmtInf`), exactly as reported.
///
/// Every non-empty `Ustrd` line and every structured creditor reference is
/// kept, in document order. ISO permits several of each; the EPC allows one
/// `Strd`, but a bank report is read as sent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Remittance {
    /// Each non-empty `Ustrd` line, in document order.
    ///
    /// German banks routinely split one *Verwendungszweck* across several
    /// 35-character lines; [`text`](Self::text) joins them for display.
    pub unstructured: Vec<String>,
    /// Each `Strd` block that carries a creditor reference, in document order.
    pub structured: Vec<CreditorReference>,
}

impl Remittance {
    /// The unstructured lines joined by a single space, or `None` when there
    /// are none.
    ///
    /// Borrows when there is exactly one line.
    #[must_use]
    pub fn text(&self) -> Option<Cow<'_, str>> {
        match self.unstructured.as_slice() {
            [] => None,
            [line] => Some(Cow::Borrowed(line)),
            lines => Some(Cow::Owned(lines.join(" "))),
        }
    }

    /// The first structured creditor reference — the one the EPC allows.
    #[must_use]
    pub fn creditor_reference(&self) -> Option<&CreditorReference> {
        self.structured.first()
    }

    /// `true` when the payment carried no remittance information.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.unstructured.is_empty() && self.structured.is_empty()
    }

    /// Read an `RmtInf` element.
    pub(crate) fn parse(rmt_inf: Option<&Node>) -> Self {
        let Some(rmt_inf) = rmt_inf else {
            return Self::default();
        };
        let mut remittance = Self::default();
        for child in &rmt_inf.children {
            if child.namespace != rmt_inf.namespace {
                continue;
            }
            match child.name.as_str() {
                "Ustrd" => {
                    let line = child.text.trim();
                    if !line.is_empty() {
                        remittance.unstructured.push(line.to_owned());
                    }
                }
                "Strd" => {
                    if let Some(reference) = CreditorReference::parse(child) {
                        remittance.structured.push(reference);
                    }
                }
                _ => {}
            }
        }
        remittance
    }
}

// ── CreditorReference ─────────────────────────────────────────────────────────

/// A structured creditor reference (`Strd/CdtrRefInf`), exactly as reported.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CreditorReference {
    /// The reference (`CdtrRefInf/Ref`).
    pub reference: String,
    /// Its type code (`CdtrRefInf/Tp/CdOrPrtry/Cd`, or `Prtry`), e.g. `SCOR`.
    pub code: Option<String>,
    /// The issuing scheme (`CdtrRefInf/Tp/Issr`) — `ISO` for an ISO 11649
    /// reference.
    pub issuer: Option<String>,
}

impl CreditorReference {
    /// Read the reference as an ISO 11649 RF creditor reference.
    ///
    /// This checks the check digits, which catch typing errors. It says
    /// nothing about who sent the payment.
    ///
    /// # Errors
    ///
    /// [`RfReferenceError::MissingRfPrefix`] for a reference under another
    /// scheme (for example a Belgian structured communication); any other
    /// variant for an RF reference that is malformed.
    pub fn rf(&self) -> Result<RfReference, RfReferenceError> {
        // The prefix decides *whether* this is an RF reference, so it is
        // checked before the length and character rules that decide whether
        // an RF reference is well formed.
        let prefix: String = self
            .reference
            .chars()
            .filter(|c| !c.is_whitespace())
            .take(2)
            .map(|c| c.to_ascii_uppercase())
            .collect();
        if prefix != "RF" {
            return Err(RfReferenceError::MissingRfPrefix { prefix });
        }
        self.reference.parse()
    }

    fn parse(strd: &Node) -> Option<Self> {
        let info = strd.child("CdtrRefInf")?;
        let reference = info.text_of("Ref")?.to_owned();
        let kind = info.child("Tp");
        Some(Self {
            reference,
            code: kind
                .and_then(|tp| tp.child("CdOrPrtry"))
                .and_then(Node::code)
                .map(str::to_owned),
            issuer: kind.and_then(|tp| tp.text_of("Issr")).map(str::to_owned),
        })
    }
}

// ── shared reader helpers ─────────────────────────────────────────────────────

/// The text of a `DateAndDateTime2Choice` or of a plain `ISODate` element:
/// its own text, else `Dt`, else `DtTm`.
pub(crate) fn date_choice_text(node: Option<&Node>) -> Option<String> {
    let node = node?;
    let own = node.text.trim();
    if own.is_empty() {
        node.text_of("Dt")
            .or_else(|| node.text_of("DtTm"))
            .map(str::to_owned)
    } else {
        Some(own.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::Document;

    fn node(xml: &str) -> Node {
        Document::parse(xml).expect("xml").root
    }

    fn rmt_inf(xml: &str) -> Remittance {
        let doc = Document::parse(&format!("<RmtInf>{xml}</RmtInf>"))
            .expect("xml")
            .root;
        Remittance::parse(Some(&doc))
    }

    #[test]
    fn remittance_keeps_every_line_and_reference_in_order() {
        let remittance = rmt_inf(
            "<Ustrd>Invoice 2026-07-001</Ustrd><Ustrd>  </Ustrd><Ustrd>second line</Ustrd>\
             <Ustrd>third</Ustrd>\
             <Strd><CdtrRefInf><Tp><CdOrPrtry><Cd>SCOR</Cd></CdOrPrtry></Tp>\
             <Ref>+++090/9337/55493+++</Ref></CdtrRefInf></Strd>\
             <Strd><RfrdDocInf><Nb>no creditor reference here</Nb></RfrdDocInf></Strd>\
             <Strd><CdtrRefInf><Tp><CdOrPrtry><Cd>SCOR</Cd></CdOrPrtry><Issr>ISO</Issr></Tp>\
             <Ref>RF18539007547034</Ref></CdtrRefInf></Strd>",
        );
        assert_eq!(
            remittance.unstructured,
            ["Invoice 2026-07-001", "second line", "third"]
        );
        assert_eq!(
            remittance.text().as_deref(),
            Some("Invoice 2026-07-001 second line third")
        );
        assert_eq!(remittance.structured.len(), 2);
        let first = remittance.creditor_reference().expect("first");
        assert_eq!(first.reference, "+++090/9337/55493+++");
        assert_eq!(first.code.as_deref(), Some("SCOR"));
        assert_eq!(first.issuer, None);
        assert!(matches!(
            first.rf(),
            Err(RfReferenceError::MissingRfPrefix { .. })
        ));
        let second = &remittance.structured[1];
        assert_eq!(second.issuer.as_deref(), Some("ISO"));
        assert_eq!(second.rf().expect("valid RF").as_str(), "RF18539007547034");
    }

    #[test]
    fn a_single_line_is_borrowed_and_no_remittance_is_empty() {
        let one = rmt_inf("<Ustrd>Rent July</Ustrd>");
        assert!(matches!(one.text(), Some(Cow::Borrowed("Rent July"))));
        let none = Remittance::parse(None);
        assert!(none.is_empty());
        assert_eq!(none.text(), None);
        assert_eq!(none.creditor_reference(), None);
    }

    fn refs(pairs: &[(RefKey, &str)]) -> TransactionRefs {
        pairs
            .iter()
            .fold(TransactionRefs::default(), |refs, &(key, value)| {
                refs.with(key, value)
            })
    }

    type Side<'a> = &'a [(RefKey, &'a str)];

    #[test]
    fn matching_follows_the_contract() {
        use RefKey::*;
        let uetr = "8a562c67-ca16-48ba-b074-65581be6f001";
        let cases: &[(Side<'_>, Side<'_>, RefMatch)] = &[
            // Strongest agreeing identifying key decides.
            (
                &[(EndToEndId, "E1"), (InstructionId, "I1")],
                &[(EndToEndId, "E1"), (InstructionId, "I1")],
                RefMatch::Matched(EndToEndId),
            ),
            // UETR hex case is insignificant.
            (
                &[(Uetr, uetr)],
                &[(Uetr, &uetr.to_ascii_uppercase())],
                RefMatch::Matched(Uetr),
            ),
            // ...but every other key is exact.
            (
                &[(EndToEndId, "e1")],
                &[(EndToEndId, "E1")],
                RefMatch::Conflict(EndToEndId),
            ),
            // A conflict outranks an agreement on a stronger key.
            (
                &[(Uetr, uetr), (MandateId, "M1")],
                &[(Uetr, uetr), (MandateId, "M2")],
                RefMatch::Conflict(MandateId),
            ),
            // The strongest conflicting key is reported.
            (
                &[(EndToEndId, "E1"), (Uetr, uetr)],
                &[
                    (EndToEndId, "E1"),
                    (Uetr, "0d9f2a4e-7c3b-4d1a-9e8f-123456789abc"),
                ],
                RefMatch::Conflict(Uetr),
            ),
            // NOTPROVIDED is no key.
            (
                &[(EndToEndId, "NOTPROVIDED")],
                &[(EndToEndId, "NOTPROVIDED")],
                RefMatch::Unrelated,
            ),
            (
                &[(EndToEndId, "NOTPROVIDED"), (InstructionId, "I1")],
                &[(EndToEndId, "E9"), (InstructionId, "I1")],
                RefMatch::Matched(InstructionId),
            ),
            // Context keys alone never match.
            (
                &[(MandateId, "M1"), (PaymentInfoId, "P1"), (MessageId, "G1")],
                &[(MandateId, "M1"), (PaymentInfoId, "P1"), (MessageId, "G1")],
                RefMatch::Unrelated,
            ),
            // Keys on one side only are not compared.
            (&[(Uetr, uetr)], &[(EndToEndId, "E1")], RefMatch::Unrelated),
            (&[], &[], RefMatch::Unrelated),
        ];
        for (left, right, expected) in cases {
            let (left, right) = (refs(left), refs(right));
            assert_eq!(left.matches(&right), *expected, "{left:?} vs {right:?}");
            assert_eq!(
                right.matches(&left),
                *expected,
                "symmetry: {right:?} vs {left:?}"
            );
        }
        assert!(RefMatch::Matched(Uetr).is_match());
        assert!(!RefMatch::Conflict(Uetr).is_match());
    }

    #[test]
    fn every_key_round_trips_through_with_and_get() {
        let mut refs = TransactionRefs::default();
        assert!(refs.is_empty());
        for key in RefKey::ALL {
            refs = refs.with(key, key.element());
        }
        for key in RefKey::ALL {
            assert_eq!(refs.get(key), Some(key.element()));
            assert_eq!(key.to_string(), key.element());
        }
        assert_eq!(
            RefKey::ALL
                .iter()
                .filter(|key| key.is_identifying())
                .count(),
            6
        );
    }

    #[test]
    fn repeated_remittance_elements_obey_the_parse_budget() {
        let lines = "<Ustrd>x</Ustrd>".repeat(64);
        let xml = format!("<RmtInf>{lines}</RmtInf>");
        let limits = crate::ParseLimits {
            nodes: 32,
            ..crate::ParseLimits::default()
        };
        assert!(Document::parse_with_limits(&xml, limits).is_err());
        let parsed = Document::parse(&xml).expect("fits").root;
        assert_eq!(Remittance::parse(Some(&parsed)).unstructured.len(), 64);
    }

    #[test]
    fn date_choices_read_plain_and_wrapped_forms() {
        let plain = node("<ReqdExctnDt>2026-07-20</ReqdExctnDt>");
        let wrapped = node("<ReqdExctnDt><Dt>2026-07-21</Dt></ReqdExctnDt>");
        let timed = node("<ReqdExctnDt><DtTm>2026-07-22T10:00:00</DtTm></ReqdExctnDt>");
        assert_eq!(
            date_choice_text(Some(&plain)).as_deref(),
            Some("2026-07-20")
        );
        assert_eq!(
            date_choice_text(Some(&wrapped)).as_deref(),
            Some("2026-07-21")
        );
        assert_eq!(
            date_choice_text(Some(&timed)).as_deref(),
            Some("2026-07-22T10:00:00")
        );
        assert_eq!(date_choice_text(None), None);
    }
}
