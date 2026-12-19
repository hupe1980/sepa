+++
title = "Getting started with SEPA XML in Rust"
description = "Install the sepa crate, validate an IBAN, and build your first SEPA credit transfer and direct debit file in Rust. Feature flags and message shape."
weight = 1
+++

## Install

```sh
cargo add sepa@0.12
```

These guides target 0.12.

The crate needs Rust **1.88** or newer. Its mandatory dependencies are
`thiserror` and `quick-xml`; two features are opt-in:

```sh
cargo add sepa@0.12 --features serde   # Supported values, payment inputs and reports
cargo add sepa@0.12 --features time    # IsoDate <-> time::Date
```

`time` is conversion-only; the crate's own date arithmetic does not depend on it.

## Validate before you build

Identifiers are types, not strings: constructing one runs the checks.

```rust
use sepa::{validate_bic, validate_creditor_id, validate_iban};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let iban = validate_iban("DE89 3704 0044 0532 0130 00")?;
    assert_eq!(iban.as_str(), "DE89370400440532013000");
    assert_eq!(iban.to_string(), "DE89 3704 0044 0532 0130 00");
    assert!(iban.is_sepa());

    let bic = validate_bic("COBADEFFXXX")?;
    assert_eq!(bic.country_code(), "DE");

    let ci = validate_creditor_id("DE98ZZZ09999999999")?;
    assert_eq!(ci.business_code(), "ZZZ");
    Ok(())
}
```

`as_str` gives the normalised value for the wire; `to_string` groups it in
fours for display.

IBAN validation also checks the registered national BBAN structure, not just
the checksum:

```rust
use sepa::iban::{BbanCharClass, IbanError};
use sepa::validate_iban;

fn main() {
    // A capital O typed for a zero. The German BBAN is 18 digits.
    let err = validate_iban("DE8937O400440532013000").unwrap_err();
    assert!(matches!(
        err,
        IbanError::InvalidBbanFormat {
            position: 7,
            expected: BbanCharClass::Digit,
            ..
        }
    ));
}
```

## Your first file

A message carries one or more **payment groups**, each becoming a `PmtInf`
block. The execution date, debtor account, batch booking and — for direct
debits — the sequence type all live at that level.

```rust
use sepa::{CreditTransferEntry, CreditTransferGroup, IsoDate, Pain001Builder, validate_iban};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let debtor = validate_iban("DE89370400440532013000")?;
    let creditor = validate_iban("NL91ABNA0417164300")?;

    let xml = Pain001Builder::new("Acme GmbH", "CT-2026-07-001", "2026-07-15T09:00:00".parse()?)
        .add_group(
            CreditTransferGroup::new("Acme GmbH", &debtor, IsoDate::new(2026, 7, 20)?)
                .add_entry(
                    CreditTransferEntry::new("Supplier AG", creditor, 12_000, "INV-2026-001")
                        .with_description("Rechnung 2026-07"),
                ),
        )
        .build()?;

    assert!(xml.contains("<InstdAmt Ccy=\"EUR\">120.00</InstdAmt>"));
    Ok(())
}
```

`12_000` is **120.00 EUR**. Monetary values use integer hundredths, not floating
point or a general currency minor-unit scale. `IsoDate::new` rejects impossible
dates at construction.

Message IDs, the creation timestamp and payment dates are caller inputs.
`IsoDate::plus_days` is calendar arithmetic; `is_target_day()`,
`next_target_day()` and `plus_target_days()` follow the TARGET closing days
that SEPA inter-bank dates use. The crate never reads the clock: record the
creation timestamp with the run, or pass `IsoDateTime::now()` explicitly. The
same inputs produce the same file byte for byte.

## Writing large files

`build()` returns a `String`. For large batches, stream with `write_to`.
Validation runs first, so a rejected batch leaves the target untouched.

```rust,no_run
use sepa::Pain008Builder;
use std::fs::File;
use std::io::{BufWriter, Write};

fn write_batch(builder: &Pain008Builder, path: &str) -> Result<(), Box<dyn std::error::Error>> {
    builder.validate()?;
    let mut writer = BufWriter::new(File::create(path)?);
    builder.write_to(&mut writer)?;
    writer.flush()?;
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let run = Pain008Builder::new("Stadtwerke GmbH", "DD-1", "2026-07-15T09:00:00".parse()?);
    // ...add groups...
    write_batch(&run, "collections.xml")
}
```

An I/O failure while writing can leave a partial file; for atomic replacement,
write to a temporary file and rename it after flushing.

## Next

- [IBAN, BIC & identifiers](@/docs/identifiers.md) — what the checksums do and do not catch
- [Credit transfers](@/docs/credit-transfers.md) — SCT, instant, scheduled instant
- [Direct debits](@/docs/direct-debits.md) — mandates, sequence types, CORE and B2B
- [Validation rules](@/docs/validation.md) — what banks reject that the XSD allows
