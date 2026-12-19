//! Postal addresses — ISO 20022 `PstlAdr`.
//!
//! Address presence depends on scheme, participants and legal case; schema
//! optionality alone does not authorize omission of required information.
//!
//! ## Structured, hybrid, unstructured
//!
//! EPC153-22 v2.2 (30 September 2026) describes three address forms:
//!
//! | Form | Shape | Status |
//! |---|---|---|
//! | **Structured** | dedicated elements only — `StrtNm`, `BldgNb`, `PstCd`, `TwnNm`, `Ctry` | preferred |
//! | **Hybrid** | `TwnNm` + `Ctry` plus up to two free-text `AdrLine`s | permitted |
//! | **Unstructured** | free-text `AdrLine` | permitted |
//!
//! ## Which form to send
//!
//! This library emits structured and hybrid addresses only; that is library
//! scope, not an EPC prohibition. [`new`] takes `TwnNm` and `Ctry`, so an
//! **unstructured address cannot be represented**; the constructor and serde
//! enforce both. Optional fields are checked when the message is built. Never
//! invent a town to pass construction.
//!
//! [`new`]: PostalAddress::new
//!
//! ## Which elements
//!
//! ISO 20022 grew the type over time: `pain.001.001.03` and `pain.008.001.02`
//! use `PostalAddress6`, while `pain.001.001.09` and `pain.008.001.08` use
//! `PostalAddress24`, which adds `BldgNm`, `Flr`, `PstBx`, `Room`, `TwnLctnNm`
//! and `DstrctNm`. Only the elements common to both are exposed here, so one
//! address value has a shared element vocabulary; build-time validation still
//! applies to its contents for the selected schema.
//!
//! The legacy Deutsche Kreditwirtschaft schemas are the exception: their
//! `PostalAddressSEPA` type holds nothing but `Ctry` and two address lines, so
//! a structured address is unrepresentable there and the builders reject it
//! with [`ValidationError::UnsupportedBySchema`].
//!
//! ## Examples
//!
//! ```
//! use sepa::address::{AddressFormat, PostalAddress};
//!
//! // Structured — the form to aim for.
//! let structured = PostalAddress::new("Berlin", "DE")?
//!     .with_street("Unter den Linden")
//!     .with_building_number("77")
//!     .with_post_code("10117");
//! assert_eq!(structured.format(), AddressFormat::Structured);
//!
//! // Hybrid — the leftovers stay in an address line.
//! let hybrid = PostalAddress::new("Berlin", "DE")?.add_line("Unter den Linden 77");
//! assert_eq!(hybrid.format(), AddressFormat::Hybrid);
//!
//! // A country that is not a country is refused at construction.
//! assert!(PostalAddress::new("Atlantis", "ZZ").is_err());
//! # Ok::<(), sepa::address::AddressError>(())
//! ```

use crate::country::is_country_code;
use crate::validate::{CharsetPolicy, ValidationError, check_text, max_text_len};
use crate::xml_util::write_escaped;

// ── limits ────────────────────────────────────────────────────────────────────

/// Every text-bearing `PstlAdr` element this crate emits, with its ISO 20022
/// path.
///
/// One list, used by the validator and by the test that requires
/// [`max_text_len`] to bound every one of them. Adding an element to the writer
/// without adding it here leaves its text unchecked on the wire.
const ADDRESS_ELEMENTS: [(&str, &str); 8] = [
    ("Dept", "PstlAdr/Dept"),
    ("SubDept", "PstlAdr/SubDept"),
    ("StrtNm", "PstlAdr/StrtNm"),
    ("BldgNb", "PstlAdr/BldgNb"),
    ("PstCd", "PstlAdr/PstCd"),
    ("TwnNm", "PstlAdr/TwnNm"),
    ("CtrySubDvsn", "PstlAdr/CtrySubDvsn"),
    ("AdrLine", "PstlAdr/AdrLine"),
];

/// The ISO 20022 path for a `PstlAdr` element name.
fn address_field(element: &str) -> &'static str {
    ADDRESS_ELEMENTS
        .iter()
        .find(|(name, _)| *name == element)
        .map_or("PstlAdr/AdrLine", |(_, path)| *path)
}

/// Maximum number of `AdrLine` elements the EPC permits.
///
/// The XSD allows seven; the EPC address guidance allows two, and a hybrid
/// address is defined in terms of that pair.
pub const MAX_ADDRESS_LINES: usize = 2;

// ── error ─────────────────────────────────────────────────────────────────────

/// Error returned when a postal address cannot be constructed.
///
/// Only the two facts that make an address structurally impossible live here.
/// Length and character-set violations are [`ValidationError`]s raised by
/// `build()`, alongside every other field rule, because transliteration can
/// change a length after the value was supplied.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum AddressError {
    /// The town name was empty or blank.
    ///
    /// `TwnNm` is mandatory whenever an address is present — see the
    /// [module docs](self).
    #[error("PstlAdr/TwnNm must not be empty")]
    EmptyTown,

    /// The country code is not an ISO 3166-1 alpha-2 country.
    #[error("PstlAdr/Ctry {code:?} is not an ISO 3166-1 alpha-2 country")]
    UnknownCountry {
        /// The two-letter code that was rejected.
        code: String,
    },
}

// ── AddressFormat ─────────────────────────────────────────────────────────────

/// Which of the ISO 20022 address forms an address is written in.
///
/// There is deliberately no `Unstructured` variant: [`PostalAddress`] requires
/// a town and a country, so free-text-only addresses are outside this library's
/// scope. EPC153-22 v2.2 still permits them; see the [module docs](self).
///
/// This set is closed on purpose — a `match` over it needs no wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AddressFormat {
    /// Dedicated elements only — no `AdrLine`.
    Structured,
    /// Dedicated elements plus one or two free-text `AdrLine`s.
    Hybrid,
}

// ── PostalAddress ─────────────────────────────────────────────────────────────

/// An ISO 20022 `PstlAdr`, in structured or hybrid form.
///
/// Build one with [`PostalAddress::new`] and chain the optional elements. Only
/// the elements common to `PostalAddress6` and `PostalAddress24` are exposed,
/// giving a shared vocabulary, not proof that arbitrary optional values are valid.
/// Selected-schema content limits and character rules are checked when building.
///
/// # Examples
///
/// ```
/// use sepa::PostalAddress;
///
/// let address = PostalAddress::new("Berlin", "DE")?
///     .with_street("Unter den Linden")
///     .with_building_number("77")
///     .with_post_code("10117");
///
/// assert_eq!(address.town_name(), "Berlin");
/// assert_eq!(address.country(), "DE");
/// # Ok::<(), sepa::address::AddressError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct PostalAddress {
    department: Option<String>,
    sub_department: Option<String>,
    street: Option<String>,
    building_number: Option<String>,
    post_code: Option<String>,
    town_name: String,
    country_subdivision: Option<String>,
    country: String,
    lines: Vec<String>,
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for PostalAddress {
    fn deserialize<Deserializer: serde::Deserializer<'de>>(
        deserializer: Deserializer,
    ) -> Result<Self, Deserializer::Error> {
        #[derive(serde::Deserialize)]
        struct Fields {
            department: Option<String>,
            sub_department: Option<String>,
            street: Option<String>,
            building_number: Option<String>,
            post_code: Option<String>,
            town_name: String,
            country_subdivision: Option<String>,
            country: String,
            lines: Vec<String>,
        }

        let fields = Fields::deserialize(deserializer)?;
        let mut address =
            Self::new(fields.town_name, &fields.country).map_err(serde::de::Error::custom)?;
        address.department = fields.department;
        address.sub_department = fields.sub_department;
        address.street = fields.street;
        address.building_number = fields.building_number;
        address.post_code = fields.post_code;
        address.country_subdivision = fields.country_subdivision;
        address.lines = fields.lines;
        Ok(address)
    }
}

impl PostalAddress {
    /// An address in `town`, in `country`.
    ///
    /// Both are required for this library's structured/hybrid address model.
    /// This does not prohibit transitional unstructured EPC addresses, which
    /// the library does not represent. `country` is an
    /// ISO 3166-1 alpha-2 code and is upper-cased.
    ///
    /// # Errors
    ///
    /// [`AddressError::EmptyTown`] for a blank town, or
    /// [`AddressError::UnknownCountry`] when `country` is not a country — the
    /// XSD's `CountryCode` type accepts any two letters, and `ZZ` addresses
    /// nowhere.
    ///
    /// # Examples
    ///
    /// ```
    /// use sepa::PostalAddress;
    ///
    /// assert_eq!(PostalAddress::new("Wien", "at")?.country(), "AT");
    /// assert!(PostalAddress::new("", "DE").is_err());
    /// assert!(PostalAddress::new("Atlantis", "ZZ").is_err());
    /// # Ok::<(), sepa::address::AddressError>(())
    /// ```
    pub fn new(town: impl Into<String>, country: &str) -> Result<Self, AddressError> {
        let town_name = town.into();
        if town_name.trim().is_empty() {
            return Err(AddressError::EmptyTown);
        }
        if !is_country_code(country) {
            return Err(AddressError::UnknownCountry {
                code: country.to_owned(),
            });
        }
        Ok(Self {
            department: None,
            sub_department: None,
            street: None,
            building_number: None,
            post_code: None,
            town_name,
            country_subdivision: None,
            country: country.to_ascii_uppercase(),
            lines: Vec::new(),
        })
    }

    /// Set `StrtNm` — the street name, without the number.
    #[must_use]
    pub fn with_street(mut self, street: impl Into<String>) -> Self {
        self.street = Some(street.into());
        self
    }

    /// Set `BldgNb` — the building number, without the street.
    #[must_use]
    pub fn with_building_number(mut self, number: impl Into<String>) -> Self {
        self.building_number = Some(number.into());
        self
    }

    /// Set `PstCd` — the postal code.
    #[must_use]
    pub fn with_post_code(mut self, code: impl Into<String>) -> Self {
        self.post_code = Some(code.into());
        self
    }

    /// Set `CtrySubDvsn` — state, province or canton.
    #[must_use]
    pub fn with_country_subdivision(mut self, subdivision: impl Into<String>) -> Self {
        self.country_subdivision = Some(subdivision.into());
        self
    }

    /// Set `Dept` — the department within the organisation.
    #[must_use]
    pub fn with_department(mut self, department: impl Into<String>) -> Self {
        self.department = Some(department.into());
        self
    }

    /// Set `SubDept` — the sub-department within the department.
    #[must_use]
    pub fn with_sub_department(mut self, sub_department: impl Into<String>) -> Self {
        self.sub_department = Some(sub_department.into());
        self
    }

    /// Append an `AdrLine`, making the address hybrid.
    ///
    /// Use this only for what the structured elements cannot hold. At most
    /// [`MAX_ADDRESS_LINES`] are permitted; a third is rejected by `build()`
    /// rather than silently dropped.
    #[must_use]
    pub fn add_line(mut self, line: impl Into<String>) -> Self {
        self.lines.push(line.into());
        self
    }

    /// The town name (`TwnNm`).
    #[must_use]
    pub fn town_name(&self) -> &str {
        &self.town_name
    }

    /// The ISO 3166-1 alpha-2 country code (`Ctry`), upper-cased.
    #[must_use]
    pub fn country(&self) -> &str {
        &self.country
    }

    /// The street name (`StrtNm`), if set.
    #[must_use]
    pub fn street(&self) -> Option<&str> {
        self.street.as_deref()
    }

    /// The building number (`BldgNb`), if set.
    #[must_use]
    pub fn building_number(&self) -> Option<&str> {
        self.building_number.as_deref()
    }

    /// The post code (`PstCd`), if set.
    #[must_use]
    pub fn post_code(&self) -> Option<&str> {
        self.post_code.as_deref()
    }

    /// The country subdivision (`CtrySubDvsn`), if set.
    #[must_use]
    pub fn country_subdivision(&self) -> Option<&str> {
        self.country_subdivision.as_deref()
    }

    /// The department (`Dept`), if set.
    #[must_use]
    pub fn department(&self) -> Option<&str> {
        self.department.as_deref()
    }

    /// The sub-department (`SubDept`), if set.
    #[must_use]
    pub fn sub_department(&self) -> Option<&str> {
        self.sub_department.as_deref()
    }

    /// The free-text address lines (`AdrLine`), in order.
    #[must_use]
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// Whether this address is written structured or hybrid.
    ///
    /// # Examples
    ///
    /// ```
    /// use sepa::address::{AddressFormat, PostalAddress};
    ///
    /// let a = PostalAddress::new("Berlin", "DE")?.with_street("Hauptstrasse");
    /// assert_eq!(a.format(), AddressFormat::Structured);
    /// assert_eq!(a.add_line("2. OG").format(), AddressFormat::Hybrid);
    /// # Ok::<(), sepa::address::AddressError>(())
    /// ```
    #[must_use]
    pub fn format(&self) -> AddressFormat {
        if self.lines.is_empty() {
            AddressFormat::Structured
        } else {
            AddressFormat::Hybrid
        }
    }

    /// Validate against the ISO 20022 length limits and the EPC line cap.
    ///
    /// Field paths in the returned error are relative to the address
    /// (`PstlAdr/StrtNm`); the [`Location`](crate::Location) on the enclosing
    /// [`BuildError`](crate::BuildError) says which group or transaction — and
    /// hence which party — it belongs to.
    ///
    /// # Errors
    ///
    /// [`ValidationError::TooLong`] for an element over its `Max*Text` bound,
    /// [`ValidationError::Empty`] for a blank one, or
    /// [`ValidationError::InvalidCharacter`] under
    /// [`CharsetPolicy::Strict`].
    pub fn validate(&self, charset: CharsetPolicy) -> Result<(), ValidationError> {
        if !is_country_code(&self.country)
            || !self.country.bytes().all(|byte| byte.is_ascii_uppercase())
        {
            return Err(ValidationError::UnknownCountry {
                field: "PstlAdr/Ctry",
                code: self.country.clone(),
            });
        }
        // Lengths are checked after transliteration, since `Straße` grows a
        // character on its way to `Strasse`, and the bound comes from
        // `max_text_len` rather than from a constant repeated here — one table,
        // so a limit cannot be right in the validator and wrong in the docs.
        let check = |element: &'static str, value: &str| -> Result<(), ValidationError> {
            let field = address_field(element);
            // The bound comes from `validate::max_text_len` and from nowhere
            // else: a limit written at the call site is a limit the next call
            // site forgets. `ADDRESS_ELEMENTS` and the test below make the
            // lookup total for every element this writer emits, so the `0`
            // fallback is unreachable and fails loudly rather than inventing a
            // plausible 70 if it ever stops being.
            let max = max_text_len(Some("PstlAdr"), element).unwrap_or(0);
            check_text(field, &charset.apply(field, value)?, max)
        };

        check("TwnNm", &self.town_name)?;
        for (element, value) in [
            ("Dept", &self.department),
            ("SubDept", &self.sub_department),
            ("StrtNm", &self.street),
            ("BldgNb", &self.building_number),
            ("PstCd", &self.post_code),
            ("CtrySubDvsn", &self.country_subdivision),
        ] {
            if let Some(value) = value {
                check(element, value)?;
            }
        }

        if self.lines.len() > MAX_ADDRESS_LINES {
            return Err(ValidationError::TooMany {
                field: "PstlAdr/AdrLine",
                max: MAX_ADDRESS_LINES,
                actual: self.lines.len(),
            });
        }
        for line in &self.lines {
            check("AdrLine", line)?;
        }
        Ok(())
    }

    /// Write `<PstlAdr>…</PstlAdr>` in XSD sequence order, unindented.
    ///
    /// The order is the one `PostalAddress6` and `PostalAddress24` share, so a
    /// single writer serves every ISO schema this crate emits.
    pub(crate) fn write_xml<W: std::fmt::Write>(
        &self,
        w: &mut W,
        charset: CharsetPolicy,
    ) -> std::fmt::Result {
        fn element<W: std::fmt::Write>(
            w: &mut W,
            tag: &'static str,
            value: &str,
            charset: CharsetPolicy,
        ) -> std::fmt::Result {
            write!(w, "<{tag}>")?;
            write_escaped(w, &charset.render(value))?;
            write!(w, "</{tag}>")
        }

        w.write_str("<PstlAdr>")?;
        for (tag, value) in [
            ("Dept", &self.department),
            ("SubDept", &self.sub_department),
            ("StrtNm", &self.street),
            ("BldgNb", &self.building_number),
            ("PstCd", &self.post_code),
        ] {
            if let Some(value) = value {
                element(w, tag, value, charset)?;
            }
        }
        element(w, "TwnNm", &self.town_name, charset)?;
        if let Some(subdivision) = &self.country_subdivision {
            element(w, "CtrySubDvsn", subdivision, charset)?;
        }
        w.write_str("<Ctry>")?;
        write_escaped(w, &self.country)?;
        w.write_str("</Ctry>")?;
        for line in &self.lines {
            element(w, "AdrLine", line, charset)?;
        }
        w.write_str("</PstlAdr>")
    }
}

// ── tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    #[test]
    fn every_address_element_this_crate_emits_has_a_bound() {
        // The length table must explain every element this writer emits, so an
        // element cannot gain a writer and silently
        // inherit a plausible-looking default.
        for (element, field) in super::ADDRESS_ELEMENTS {
            assert!(
                crate::validate::max_text_len(Some("PstlAdr"), element).is_some(),
                "{field}: no bound in validate::max_text_len"
            );
            assert_eq!(super::address_field(element), field);
        }
    }

    use super::{AddressError, AddressFormat, PostalAddress};
    use crate::validate::{CharsetPolicy, ValidationError};

    fn render(a: &PostalAddress) -> String {
        let mut out = String::new();
        a.write_xml(&mut out, CharsetPolicy::default()).unwrap();
        out
    }

    #[test]
    fn a_town_and_a_country_are_required_at_construction() {
        // An unstructured address is not something this crate can be asked
        // to emit.
        assert_eq!(PostalAddress::new("", "DE"), Err(AddressError::EmptyTown));
        assert_eq!(
            PostalAddress::new("   ", "DE"),
            Err(AddressError::EmptyTown)
        );
        assert_eq!(
            PostalAddress::new("Atlantis", "ZZ"),
            Err(AddressError::UnknownCountry {
                code: "ZZ".to_owned()
            })
        );
        // The XSD pattern is `[A-Z]{2}` and would accept both of these.
        assert!(PostalAddress::new("Nowhere", "QQ").is_err());
        assert!(PostalAddress::new("Berlin", "DEU").is_err());
    }

    #[test]
    fn the_country_code_is_normalised() {
        assert_eq!(PostalAddress::new("Wien", "at").unwrap().country(), "AT");
    }

    #[test]
    fn format_reports_structured_versus_hybrid() {
        let structured = PostalAddress::new("Berlin", "DE")
            .unwrap()
            .with_street("Unter den Linden")
            .with_building_number("77")
            .with_post_code("10117");
        assert_eq!(structured.format(), AddressFormat::Structured);
        assert_eq!(
            structured.clone().add_line("2. OG").format(),
            AddressFormat::Hybrid
        );
    }

    #[test]
    fn elements_are_written_in_xsd_sequence_order() {
        // PostalAddress6 and PostalAddress24 agree on this order, which is why
        // one writer covers every ISO schema.
        let xml = render(
            &PostalAddress::new("Berlin", "DE")
                .unwrap()
                .with_department("Buchhaltung")
                .with_sub_department("Kreditoren")
                .with_street("Unter den Linden")
                .with_building_number("77")
                .with_post_code("10117")
                .with_country_subdivision("BE")
                .add_line("Aufgang C"),
        );
        assert_eq!(
            xml,
            "<PstlAdr><Dept>Buchhaltung</Dept><SubDept>Kreditoren</SubDept>\
             <StrtNm>Unter den Linden</StrtNm><BldgNb>77</BldgNb><PstCd>10117</PstCd>\
             <TwnNm>Berlin</TwnNm><CtrySubDvsn>BE</CtrySubDvsn><Ctry>DE</Ctry>\
             <AdrLine>Aufgang C</AdrLine></PstlAdr>"
        );
    }

    #[test]
    fn the_minimal_address_is_town_and_country() {
        assert_eq!(
            render(&PostalAddress::new("Berlin", "DE").unwrap()),
            "<PstlAdr><TwnNm>Berlin</TwnNm><Ctry>DE</Ctry></PstlAdr>"
        );
    }

    #[test]
    fn text_is_transliterated_and_escaped() {
        let xml = render(
            &PostalAddress::new("München", "DE")
                .unwrap()
                .with_street("Straße & Weg"),
        );
        assert!(xml.contains("<StrtNm>Strasse + Weg</StrtNm>"));
        assert!(xml.contains("<TwnNm>Muenchen</TwnNm>"));
    }

    #[test]
    fn lengths_are_the_iso_maximums_and_are_measured_after_transliteration() {
        let policy = CharsetPolicy::default();
        let at = |a: PostalAddress| a.validate(policy);

        assert!(at(PostalAddress::new("A".repeat(35), "DE").unwrap()).is_ok());
        assert!(matches!(
            at(PostalAddress::new("A".repeat(36), "DE").unwrap()),
            Err(ValidationError::TooLong {
                field: "PstlAdr/TwnNm",
                max: 35,
                ..
            })
        ));
        assert!(matches!(
            at(PostalAddress::new("Berlin", "DE")
                .unwrap()
                .with_street("A".repeat(71))),
            Err(ValidationError::TooLong {
                field: "PstlAdr/StrtNm",
                max: 70,
                ..
            })
        ));
        assert!(matches!(
            at(PostalAddress::new("Berlin", "DE")
                .unwrap()
                .with_building_number("7".repeat(17))),
            Err(ValidationError::TooLong {
                field: "PstlAdr/BldgNb",
                max: 16,
                ..
            })
        ));

        // 35 'ü' is 35 characters but 70 in the German style — the limit binds
        // on the transliterated value, which is what the bank receives.
        assert!(matches!(
            at(PostalAddress::new("ü".repeat(35), "DE").unwrap()),
            Err(ValidationError::TooLong {
                max: 35,
                actual: 70,
                ..
            })
        ));
        assert!(at(PostalAddress::new("ü".repeat(17), "DE").unwrap()).is_ok());
    }

    #[test]
    fn a_third_address_line_is_rejected_rather_than_dropped() {
        let policy = CharsetPolicy::default();
        let two = PostalAddress::new("Berlin", "DE")
            .unwrap()
            .add_line("one")
            .add_line("two");
        assert!(two.validate(policy).is_ok());
        assert_eq!(
            two.add_line("three").validate(policy),
            Err(ValidationError::TooMany {
                field: "PstlAdr/AdrLine",
                max: 2,
                actual: 3,
            })
        );
    }

    #[test]
    fn a_blank_element_is_rejected() {
        assert!(matches!(
            PostalAddress::new("Berlin", "DE")
                .unwrap()
                .with_street("   ")
                .validate(CharsetPolicy::default()),
            Err(ValidationError::Empty {
                field: "PstlAdr/StrtNm"
            })
        ));
    }

    #[test]
    fn strict_charset_policy_rejects_rather_than_rewrites() {
        assert!(matches!(
            PostalAddress::new("München", "DE")
                .unwrap()
                .validate(CharsetPolicy::Strict),
            Err(ValidationError::InvalidCharacter {
                field: "PstlAdr/TwnNm",
                ch: 'ü'
            })
        ));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn restoration_enforces_required_address_invariants() {
        let address = PostalAddress::new("Berlin", "DE").unwrap();
        for country in ["ZZ", "DE</Ctry><AuditMarker/><Ctry>DE"] {
            let mut value = serde_json::to_value(&address).unwrap();
            value["country"] = serde_json::json!(country);
            assert!(serde_json::from_value::<PostalAddress>(value).is_err());
        }
        let mut value = serde_json::to_value(&address).unwrap();
        value["town_name"] = serde_json::json!("   ");
        assert!(serde_json::from_value::<PostalAddress>(value).is_err());
        let mut value = serde_json::to_value(&address).unwrap();
        value["country"] = serde_json::json!("de");
        assert_eq!(
            serde_json::from_value::<PostalAddress>(value).unwrap(),
            address
        );
    }

    #[test]
    fn country_is_validated_and_escaped_independently() {
        let mut address = PostalAddress::new("Berlin", "DE").unwrap();
        address.country = "DE</Ctry><AuditMarker/><Ctry>DE".to_owned();
        assert!(address.validate(CharsetPolicy::Strict).is_err());
        assert!(!render(&address).contains("<AuditMarker/>"));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn serde_round_trips() {
        let a = PostalAddress::new("Berlin", "DE")
            .unwrap()
            .with_street("Unter den Linden")
            .add_line("Aufgang C");
        let json = serde_json::to_string(&a).unwrap();
        assert_eq!(serde_json::from_str::<PostalAddress>(&json).unwrap(), a);
    }

    #[test]
    fn read_back_every_part() {
        let a = PostalAddress::new("Berlin", "de")
            .unwrap()
            .with_department("Buchhaltung")
            .with_sub_department("Debitoren")
            .with_street("Unter den Linden")
            .with_building_number("77")
            .with_post_code("10117")
            .with_country_subdivision("BE")
            .add_line("2. OG");
        assert_eq!(a.town_name(), "Berlin");
        assert_eq!(a.country(), "DE");
        assert_eq!(a.department(), Some("Buchhaltung"));
        assert_eq!(a.sub_department(), Some("Debitoren"));
        assert_eq!(a.street(), Some("Unter den Linden"));
        assert_eq!(a.building_number(), Some("77"));
        assert_eq!(a.post_code(), Some("10117"));
        assert_eq!(a.country_subdivision(), Some("BE"));
        assert_eq!(a.lines(), ["2. OG"]);
        let bare = PostalAddress::new("Berlin", "DE").unwrap();
        assert_eq!(
            (bare.street(), bare.post_code(), bare.department()),
            (None, None, None)
        );
    }
}
