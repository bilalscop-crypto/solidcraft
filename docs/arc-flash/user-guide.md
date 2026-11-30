# Arc flash boundary: user guide

The **Arc flash** panel (command `electrical.arc_flash`) estimates the incident energy at a
working distance, the arc flash boundary and the PPE band for a piece of switchgear, an MCC, a
switchboard or a control panel. It is a **design aid**: use it for design checks, option studies
and draft labels. It does not replace a protection coordination and arc flash study by a
competent person, and it does not replace the network's or site's safe work procedures.

## Methods

| Method | When | Needs |
|---|---|---|
| IEEE 1584-2018 (default) | 208 V to 15 kV three-phase AC equipment | Your coefficient file (below) |
| Lee (1982) | Above 15 kV, or as a quick upper bound | Nothing extra |

The Lee method assumes maximum power transfer in open air. Below 15 kV it is very conservative
(often several times the IEEE 1584 energy) and ignores the electrode configuration and the
enclosure.

## The coefficient file (IEEE 1584-2018 only)

The IEEE 1584-2018 model tables (arcing current, variation correction factor, incident energy
and enclosure size correction coefficients) are copyright IEEE, so they are not shipped with
SolidCraft. Transcribe them once from your licensed copy of the standard:

1. Copy `docs/arc-flash/ieee1584-coefficients.template.json` to a private location, for example
   your company's engineering share. Do not commit the filled-in file to a public repository.
2. For each electrode configuration (VCB, VCBB, HCB, VOA, HOA) enter:
   - `arcing_current` "600", "2700", "14300": k1 to k10 of the intermediate average arcing
     current equation (10 numbers each).
   - `variation`: k1 to k7 of the arcing current variation correction factor (7 numbers).
   - `incident_energy` "600", "2700", "14300": k1 to k13 of the incident energy equations
     (13 numbers each; the same coefficients give the boundary).
   - `enclosure` (VCB, VCBB, HCB only): `typical` and `shallow` b1, b2, b3, and the A and B
     constants of the equivalent width and height equation.
3. Fill in `source` with the standard edition, who transcribed the file and who checked it. It is
   printed on every result.
4. Optionally replace `ppe_bands` with the bands in the procedure that governs the site (see
   PPE bands below).
5. Verify the file with the test procedure (`docs/arc-flash/test-procedure.md`) before using it.

A file with any table left at zero is refused ("is the table filled in?"), and a table with the
wrong count of numbers is refused with the count it expected.

## Inputs

| Input | Notes |
|---|---|
| System voltage, kV | Nominal line-to-line voltage |
| Bolted fault current, kA | Three-phase prospective fault at the equipment's line terminals, from the network or system study (for Unitywater sites, the fault level the utility or the protection study gives). Use the maximum, and check the minimum too |
| Conductor gap, mm | Bus or terminal gap at the point of the arc (IEEE 1584 only) |
| Working distance, mm | From the arc to the worker's face and chest. At least 305 mm for IEEE 1584 |
| Clearing time, ms | The upstream protective device's total clearing time at the **arcing current**, from its time-current curve, including any breaker opening time |
| Clearing time at reduced current, ms | The same device's time at the reduced arcing current the panel shows. Read it from the curve: a fuse or an inverse time relay can be much slower there. Left empty, the full current's time is used and the result warns |
| Electrode configuration | VCB: vertical bus in a box (most switchboards and MCCs). VCBB: vertical conductors ending in an insulating barrier. HCB: horizontal conductors in a box. VOA, HOA: open air |
| Enclosure | Inside width, height and depth, mm. Or pick the enclosure body in the design and give its wall thickness: the body's bounding box minus the walls is used (x width, z height, y depth) |

## Outputs

- Arcing current at full and reduced value, kA, and the variation factor.
- Enclosure size correction factor, the equivalent enclosure size and whether the box counted as
  shallow (below 600 V, width and height under 508 mm, depth 203.2 mm or less).
- Incident energy at the working distance, J/cm² and cal/cm², for both cases; the higher one
  governs.
- Arc flash boundary, mm: where the incident energy falls to 1.2 cal/cm² (5.0 J/cm²). The larger
  of the two cases' boundaries is reported.
- The PPE band, warnings and the disclaimer.
- **Copy calc sheet** puts a plain text calculation sheet on the clipboard, ready to paste into a
  report or a label request.

## PPE bands

By default: up to 4, 8, 25 and 40 cal/cm² minimum arc rating, PPE categories 1 to 4. Below
1.2 cal/cm² no arc rated PPE is required by incident energy (site minimum PPE still applies).
Above 40 cal/cm² no band applies: the result says no live work. These are the common categories
used by NFPA 70E and many Australian procedures; confirm them against the procedure that governs
the site (for example the network's ENA NENS 09 based arc flash procedure and AS/NZS 4836 for
low voltage work) and set `ppe_bands` in the coefficient file to match.

## Engineering cautions

- The result is only as good as the fault level and clearing times entered. Check both the
  maximum and the minimum fault level: a lower fault can clear much slower and give more energy.
- IEEE 1584 suggests 2 s as a practical maximum arc duration where the worker can move away;
  the command refuses a clearing time above 2000 ms.
- For equipment fed from a transformer, the arc on the line side of the main incomer is cleared
  by the upstream (HV) protection: calculate that case separately.
- The model covers three-phase AC systems only. It does not cover DC, single-phase, or
  generator-fed systems with decaying fault current without adjustment.
- Record the inputs and their sources in the design report, and mark labels produced from this
  tool as provisional until the formal study is issued.

## From the CLI or MCP

```json
{"command": "electrical.arc_flash", "params": {
  "voltage_kv": 0.415, "bolted_fault_ka": 25, "gap_mm": 32, "working_distance_mm": 455,
  "clearing_time_ms": 60, "reduced_clearing_time_ms": 120, "electrode": "VCB",
  "enclosure": {"width_mm": 800, "height_mm": 2000, "depth_mm": 600},
  "coefficients_file": "C:/Engineering/arc-flash/ieee1584-2018.json"}}
```
