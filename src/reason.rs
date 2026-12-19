//! Why a payment came back: the reason codes of SEPA R-transactions.
//!
//! One [`ReasonCode`] serves every report that carries one: `pain.002`
//! status reasons (`StsRsnInf/Rsn/Cd`) and camt return reasons
//! (`RtrInf/Rsn/Cd`). It knows every code in the EPC's three reason-code
//! guidance tables, each with the ISO name those tables print:
//!
//! | Scheme | Guidance |
//! |---|---|
//! | SDD Core and B2B | EPC173-14 v8.0 |
//! | SCT | EPC135-18 v6.0 |
//! | SCT Inst | EPC059-18 v6.0 |
//! | OCT Inst | EPC237-22 v2.0 |
//!
//! Any other code is kept exactly as the bank sent it, as
//! [`ReasonCode::Other`]. Codes are case-sensitive, as the ISO code set is.
//!
//! ```
//! use sepa::ReasonCode;
//!
//! let reason: ReasonCode = "AM04".parse()?;
//! assert_eq!(reason, ReasonCode::Am04);
//! assert_eq!(reason.name(), Some("Insufficient Funds"));
//! assert!(!reason.is_customer_decision()); // a failed collection: retry is legitimate
//!
//! // A refund the debtor asked for is their decision, not a failure.
//! assert!(ReasonCode::Md06.is_customer_decision());
//!
//! // Unknown text is kept verbatim and has no name.
//! let bank_specific: ReasonCode = "XY99".parse()?;
//! assert_eq!(bank_specific.as_code(), "XY99");
//! assert_eq!(bank_specific.name(), None);
//! # Ok::<(), std::convert::Infallible>(())
//! ```

macro_rules! reason_codes {
    ($($variant:ident = $code:literal, $name:literal;)*) => {
        /// An ISO 20022 reason code explaining a reject, return, refund,
        /// refusal, reversal, recall or inquiry answer.
        ///
        /// See the [module documentation](self) for the sources.
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        #[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
        pub enum ReasonCode {
            $(
                #[doc = concat!("`", $code, "` — ", $name, ".")]
                $variant,
            )*
            /// `NARR` — Narrative: the reason is in the additional information.
            Narr,
            /// A code outside the SEPA tables, exactly as reported.
            Other(String),
        }

        impl ReasonCode {
            /// The ISO 20022 code (`"AM04"`, `"MD06"`, …).
            #[must_use]
            pub fn as_code(&self) -> &str {
                match self {
                    $(Self::$variant => $code,)*
                    Self::Narr => "NARR",
                    Self::Other(code) => code,
                }
            }

            /// The code's ISO name as printed in the EPC guidance tables, such
            /// as `"Insufficient Funds"`; `None` for [`Other`](Self::Other).
            #[must_use]
            pub const fn name(&self) -> Option<&'static str> {
                match self {
                    $(Self::$variant => Some($name),)*
                    Self::Narr => Some("Narrative"),
                    Self::Other(_) => None,
                }
            }

            pub(crate) fn from_code(code: &str) -> Self {
                match code {
                    $($code => Self::$variant,)*
                    "NARR" => Self::Narr,
                    other => Self::Other(other.to_owned()),
                }
            }
        }
    };
}

reason_codes! {
    Ab05 = "AB05", "Timeout Creditor Agent";
    Ab06 = "AB06", "Timeout Instructed Agent";
    Ab07 = "AB07", "Offline Agent";
    Ab08 = "AB08", "Offline Creditor Agent";
    Ab09 = "AB09", "Error Creditor Agent";
    Ab10 = "AB10", "Error Instructed Agent";
    Ac01 = "AC01", "Incorrect Account Number";
    Ac03 = "AC03", "Invalid Creditor Account Number";
    Ac04 = "AC04", "Closed Account Number";
    Ac06 = "AC06", "Blocked Account";
    Ac13 = "AC13", "Invalid Debtor Account Type";
    Acnr = "ACNR", "Accepted Claim Non-Receipt";
    Acva = "ACVA", "Accepted Value Date Adjustment";
    Ag01 = "AG01", "Transaction Forbidden";
    Ag02 = "AG02", "Invalid Bank Operation Code";
    Ag03 = "AG03", "Transaction Not Supported";
    Ag09 = "AG09", "Payment Not Received";
    Ag10 = "AG10", "Agent Suspended";
    Ag11 = "AG11", "Creditor Agent Suspended";
    Agnt = "AGNT", "Incorrect Agent";
    Am02 = "AM02", "Not Allowed Amount";
    Am04 = "AM04", "Insufficient Funds";
    Am05 = "AM05", "Duplication";
    Am09 = "AM09", "Wrong Amount";
    Am23 = "AM23", "Amount Exceeds Settlement Limit";
    Ardt = "ARDT", "The Transaction Has Already Been Returned";
    Arjt = "ARJT", "Already Rejected Transaction";
    Be04 = "BE04", "Missing Creditor Address";
    Be05 = "BE05", "Unrecognised Initiating Party";
    Be07 = "BE07", "Missing Debtor Address";
    Ceri = "CERI", "Check ERI";
    Cnor = "CNOR", "Creditor Bank Is Not Registered";
    Cust = "CUST", "Requested By Customer";
    Cvaa = "CVAA", "Correct Value Date Already Applied";
    Dnor = "DNOR", "Debtor Bank Is Not Registered";
    Ds28 = "DS28", "Return For Technical Reason";
    Dupl = "DUPL", "Duplicate Payment";
    Ed05 = "ED05", "Settlement Failed";
    Erin = "ERIN", "ERI Option Not Supported";
    Ff01 = "FF01", "Invalid File Format";
    Focr = "FOCR", "Following Cancellation Request";
    Frad = "FRAD", "Fraudulent Origin";
    Legl = "LEGL", "Legal Decision";
    Md01 = "MD01", "No Mandate";
    Md02 = "MD02", "Missing Mandatory Information In Mandate";
    Md06 = "MD06", "Refund Request By End Customer";
    Md07 = "MD07", "End Customer Deceased";
    Modi = "MODI", "Modified As Per Request";
    Ms02 = "MS02", "Not Specified Reason Customer Generated";
    Ms03 = "MS03", "Not Specified Reason Agent Generated";
    Neri = "NERI", "No ERI";
    Noas = "NOAS", "No Answer From Customer";
    Noor = "NOOR", "No Original Transaction Received";
    Rc01 = "RC01", "Bank Identifier Incorrect";
    Rjnr = "RJNR", "Rejected Claim Non-Receipt";
    Rjva = "RJVA", "Rejected Value Date Adjustment";
    Rnpr = "RNPR", "Original Transaction Received But Not Processable";
    Rr01 = "RR01", "Missing Debtor Account Or Identification";
    Rr02 = "RR02", "Missing Debtor Name Or Address";
    Rr03 = "RR03", "Missing Creditor Name Or Address";
    Rr04 = "RR04", "Regulatory Reason";
    Sl01 = "SL01", "Specific Service Offered By Debtor Agent";
    Tech = "TECH", "Technical Problem";
    Tm01 = "TM01", "Invalid Cut Off Time";
}

impl ReasonCode {
    /// Whether the customer at the other end chose this outcome, rather than
    /// a bank or the scheme reporting a failure.
    ///
    /// Exactly three codes, per the EPC reason-code guidance:
    ///
    /// - `MD06` — a refund the debtor claimed (the unconditional refund right);
    /// - `MS02` — a refusal by the customer (the debtor of a collection, the
    ///   beneficiary of a transfer);
    /// - `SL01` — a debtor-invoked consumer right at the debtor's bank:
    ///   blocking the creditor, or limiting amount or frequency.
    ///
    /// Presenting the same collection again goes against the customer's
    /// stated will. `MD01` (no mandate) and `MS03` (reason withheld by the
    /// bank) are not included: either can also be a bank's or the creditor's
    /// doing.
    #[must_use]
    pub const fn is_customer_decision(&self) -> bool {
        matches!(self, Self::Md06 | Self::Ms02 | Self::Sl01)
    }
}

impl std::fmt::Display for ReasonCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_code())
    }
}

impl std::str::FromStr for ReasonCode {
    type Err = std::convert::Infallible;

    /// Always succeeds: a code outside the tables becomes
    /// [`ReasonCode::Other`] with the text unchanged.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self::from_code(s))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every distinct code in the reason tables of EPC173-14 v8.0 (SDD),
    /// EPC135-18 v6.0 (SCT), EPC059-18 v6.0 (SCT Inst), all 28 November 2024,
    /// and EPC237-22 v2.0 (OCT Inst, 6 November 2025) — transcribed from the
    /// documents, independently of the table above.
    const EPC_CODES: [&str; 64] = [
        "AB05", "AB06", "AB07", "AB08", "AB09", "AB10", "AC01", "AC03", "AC04", "AC06", "AC13",
        "ACNR", "ACVA", "AG01", "AG02", "AG03", "AG09", "AG10", "AG11", "AGNT", "AM02", "AM04",
        "AM05", "AM09", "AM23", "ARDT", "ARJT", "BE04", "BE05", "BE07", "CERI", "CNOR", "CUST",
        "CVAA", "DNOR", "DS28", "DUPL", "ED05", "ERIN", "FF01", "FOCR", "FRAD", "LEGL", "MD01",
        "MD02", "MD06", "MD07", "MODI", "MS02", "MS03", "NERI", "NOAS", "NOOR", "RC01", "RJNR",
        "RJVA", "RNPR", "RR01", "RR02", "RR03", "RR04", "SL01", "TECH", "TM01",
    ];

    #[test]
    fn every_epc_code_is_known_named_and_round_trips() {
        for code in EPC_CODES {
            let reason = ReasonCode::from_code(code);
            assert!(!matches!(reason, ReasonCode::Other(_)), "{code} is unknown");
            assert!(reason.name().is_some_and(|n| !n.is_empty()), "{code}");
            assert_eq!(reason.as_code(), code);
            assert_eq!(reason.to_string(), code);
        }
        assert_eq!(ReasonCode::Am04.name(), Some("Insufficient Funds"));
        assert_eq!(
            ReasonCode::Md06.name(),
            Some("Refund Request By End Customer")
        );
        assert_eq!(ReasonCode::Narr.name(), Some("Narrative"));

        // Kept verbatim, never folded onto a known code.
        for text in ["am04", "DS02", "XY99", " AM04", ""] {
            let reason: ReasonCode = text.parse().unwrap();
            assert_eq!(reason, ReasonCode::Other(text.to_owned()));
            assert_eq!(reason.as_code(), text);
            assert_eq!(reason.name(), None);
        }
    }

    #[test]
    fn only_refunds_refusals_and_debtor_blocks_are_customer_decisions() {
        let decisions: Vec<&str> = EPC_CODES
            .iter()
            .copied()
            .filter(|code| ReasonCode::from_code(code).is_customer_decision())
            .collect();
        assert_eq!(decisions, ["MD06", "MS02", "SL01"]);
        assert!(!ReasonCode::Narr.is_customer_decision());
        assert!(!ReasonCode::Other("MD06 ".to_owned()).is_customer_decision());
    }
}
