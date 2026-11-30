# Arc flash boundary: test procedure

Run this before relying on the panel, after every change to the coefficient file, and after each
SolidCraft update. Record the results (date, build, file `source`, tester, checker) with the
project's verification records.

## 1. Automated tests (developers)

```
cargo test -p solidcraft-engine --lib arc_flash
```

These check the model's structure with a synthetic coefficient set whose results have closed
forms: the at-or-below-600 V arcing current equation, the 600 / 2700 / 14300 V interpolation and
its continuity, the boundary sitting at 1.2 cal/cm², the reduced arcing current case, the
enclosure size correction (typical, shallow, VCB versus HCB height), the Lee hand calculation, PPE
bands, refusals, strict reading of the coefficient file, and the enclosure size taken from a body.
They do not check IEEE's numbers, which SolidCraft does not hold.

## 2. Lee method hand check (no coefficient file needed)

Inputs: Lee, 0.415 kV, 25 kA, 100 ms, working distance 455 mm.

| Result | Expected (hand) | Tolerance |
|---|---|---|
| Incident energy | 2.142×10⁶ × 0.415 × 25 × 0.1 / 455² = **10.73 cal/cm²** (44.9 J/cm²) | ±0.01 cal/cm² |
| Arc flash boundary | √(2.142×10⁶ × 0.415 × 25 × 0.1 / 1.2) = **1361 mm** | ±1 mm |
| PPE | PPE category 3 | exact |

## 3. Coefficient file check against the standard's worked examples

IEEE 1584-2018 includes worked examples (one medium voltage, one low voltage) with every
intermediate value. With your filled-in coefficient file:

1. Enter each example's inputs in the panel exactly as the standard gives them (voltage, bolted
   fault, gap, working distance, both clearing times, configuration, enclosure size).
2. Compare each intermediate value the panel shows with the standard's:
   arcing current (full and reduced), variation factor, equivalent enclosure size, enclosure
   correction factor, incident energy (both cases), arc flash boundary.
3. Acceptance: every value within 0.5 % (the standard rounds its intermediate values). A larger
   difference almost always means a mistyped coefficient: check the table for that configuration
   and voltage first.
4. Repeat for at least one case in each configuration you use (VCB, VCBB, HCB, VOA, HOA), using an
   independent tool or spreadsheet that holds the same tables, checked by a second engineer.

## 4. Panel checks (manual)

| # | Step | Expected |
|---|---|---|
| 1 | Open the Arc flash panel with no coefficient file loaded, method IEEE 1584 | The panel says the coefficient file is needed and offers the Lee method |
| 2 | Load the template file unchanged | Refused: "is the table filled in?" |
| 3 | Load your verified file | Its `source` shows under the results |
| 4 | Enter the step 2 Lee inputs | The step 2 values |
| 5 | Pick a box body and set a wall thickness | Width, height and depth fill from the body less two walls |
| 6 | Set a clearing time of 2500 ms | Refused, 2000 ms maximum |
| 7 | Set 0.415 kV, gap 32 mm, VCB, no enclosure | Refused: a box configuration needs the enclosure size |
| 8 | Leave the reduced current clearing time empty | Result shows the warning about the reduced current time |
| 9 | Copy calc sheet, paste into a text editor | Every input, every result, the PPE band, warnings, file source and disclaimer |
| 10 | An input giving above 40 cal/cm² | "no live work" shown, highlighted as a warning |

## 5. Hold points

- **Hold point:** the coefficient file is not used on a project until steps 3 and 4 are recorded
  and checked by a second engineer.
- **Hold point:** labels produced from the panel stay marked provisional until the formal arc
  flash study is issued and accepted.
