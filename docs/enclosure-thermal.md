# Enclosure Thermal tab: user guide and test procedure

The Enclosure Thermal tab estimates the temperature rise inside a switchboard, MCC section or
control enclosure, indoors or outdoors in the sun. It then sizes the cooling or heating: a filter
fan, an air-to-air heat exchanger, a cooling unit or an anti-condensation heater. An animated heat
map shows where the enclosure runs hot and how the sun moves across its faces during the design day.

> **Status:** personal fork build (`enclosure-thermal` branch). It gives a design estimate, not a
> formal verification. See [Limits](#limits-read-before-relying-on-a-result).

## 1. Install the build (Windows)

1. Open your fork on GitHub, go to **Actions > Fork Windows build**, and open the latest green run.
2. Under **Artifacts**, download `solidcraft-enclosure-thermal-windows-portable`. This needs a
   GitHub sign-in.
3. Unzip it to a folder of its own, for example `C:\Tools\SolidCraft-Thermal\`.
4. Run `SolidCraft.exe` from that folder. Windows SmartScreen may warn because the build is
   unsigned. Choose **More info > Run anyway**.

The portable build runs alongside the SolidCraft you installed from the MSI and doesn't change it.
Its version reads `0.52.0-test+<commit>`, so the built-in updater never replaces it with an
upstream release.

To run a new build, push to the `enclosure-thermal` branch, or use **Run workflow** on the
Actions page. Each build takes about 40 to 60 minutes.

## 2. Open the tab

- Ribbon: **INSPECT > MEASURE > Enclosure Thermal** (the sun icon).
- Or press the command search key and type `Enclosure Thermal`.

The tab docks on the right, like the Bill of Materials. Drag its header to dock it elsewhere, float
it, or put it in a tab group. Close it with its ✕. Your inputs are kept until you close SolidCraft.

## 3. What the tab shows (top to bottom)

| Area | What it does |
|---|---|
| Status line | **PASS** (natural cooling is enough) or **COOLING NEEDED**, with the top-of-enclosure temperature against your limit. With the fan on, a second line shows **WITH FAN**: the airflow, the new top temperature and how much the fan took off. |
| Fan and display buttons | **Fan off / Fan on** switches the filter fan. The picture cools down to the fan case over about a second, so you see what the fan does. **Show on model** draws the heat and airflow on the enclosure in the 3D view. **Airflow** shows or hides the moving air. |
| View buttons | **Cut-away** (the default) opens the enclosure on your side, CFD-style: see section 3a. **Surface** shows the outside surface temperature of each face. **Inside air** takes the door off and shows the air temperature by height, with convection rising (faster when the rise is bigger). **⟳ Spin** turns the model; drag the picture to turn it by hand. |
| Outdoor only | **▶ Play day** runs the sun from dawn to dusk at about one hour per second. **Worst hour** jumps to the hour with the most solar gain. The slider sets the solar time. |
| Heat map | Colours run blue (ambient) to red (hottest), with the internal limit marked on the scale in red. Each visible face shows its name and mid-height temperature. Outdoors, the sun and animated rays show which faces it lights. |
| Day chart | Outdoor only. Top (red) and mean (orange) internal air temperature over the day, with the limit line. Click or drag on the chart to pick an hour. |
| Enclosure | H, W and D in mm. **Use model size** takes them from the bounding box of the bodies in the open design (Z = height, X = width, Y = depth). Also sets the installation type (IEC TR 60890 types 1 to 7), the material (k value) and the distribution factor c. |
| Heat losses | One line per item: quantity, loss per item at rated current (W), load (operating current over rated, 0 to 1), and **I²** for losses that rise with the square of current (breakers, contactors, busbars, cables). Leave I² off for VSDs, PSUs and PLCs. |
| Ambient and limits | Design max, 24 h average and night minimum ambient, night RH, altitude, internal limit, heater setpoint, condensation margin and idle losses. The **AS/NZS IEC 61439.1 normal service** button sets 40 °C max and 35 °C average. |
| Ventilation (filter fan) | **Filter fan on**, the **airflow** (0 sizes it for you: the airflow that brings the top of the enclosure down to the limit) and the **arrangement**. The default is **Both sides: fan low, filter high**: a fan in the low cut-out of each side panel blowing in, and an exhaust filter in the high cut-out of each side, so two fans share the airflow. The other arrangements use one fan low on the front, with the exhaust filter high on the front, on the roof, high on the back or high on the right side. The tab warns if the installation type puts a fan or filter face against a wall or a neighbour. |
| Outdoor sun | Latitude (SEQ is about −27.5), design day (355 is 21 December), the compass bearing the door faces (N/E/S/W buttons), finish absorptance (with presets), sunshield transmission, clear-sky scale, ground albedo and outside film coefficient. |
| Results | Effective area, k·Ae, losses, solar gain at the worst hour, mean, top and bottom internal temperatures, excess heat, fan airflow, heat exchanger, cooling unit and heater sizes, recommendation, warnings and notes. With the fan on, it adds the fan case: airflow (sized or entered; with two fans, the airflow per fan and the total), top, mid and bottom temperatures with the fan, outlet air temperature, how far the top dropped, air changes per hour, and PASS or FAIL. **Faces** lists the per-face areas, factors, irradiance and surface temperatures. |
| Report | **Copy calculation sheet** copies a plain-text calculation for your design report. **Copy inputs (JSON)** saves the inputs as a record. **Load inputs** reads them back. **Reset to example** restores the defaults. |

## 3a. Cut-away view (CFD-style picture)

**Cut-away** is the default view, in the tab and on the model. It is drawn like a CFD result, but
it is **not CFD**: it is an estimate from the same IEC TR 60890 heat balance and fan model as the
results, and the picture says so.

- **Cut-away.** The walls and roof on your side are removed (only their edges are drawn). You see
  the far walls and the floor from the inside, and the mounting plate.
- **Contours.** The temperature is drawn as smooth rainbow contours: blue is cool and red is hot.
  The colours follow the inside air (hotter at the top, by the distribution factor c), the warm
  air rising above each heat source, and the cool air coming in at the fans.
- **Heat sources.** Each line in **Heat losses** is a block on the mounting plate, sized by its
  loss and placed in list order, top to bottom, two across. **The positions are indicative.**
  Put the lines in the order of your general arrangement to get a closer picture. Each block has
  its own hot spot. Its surface rise is `P / (h·A)`, with h = 8 W/m²K in still air and more in
  the fan stream. The rise is capped at 45 K because heatsinks are not modelled.
- **Hot spot.** The hottest point over the limit gets a pulsing red ring and a label, such as
  "VSD 22 kW: about NN °C, over the 50 °C limit".
- **Legends.** **Temperature °C** has 12 numbered bands from just below the ambient to the
  hottest point with the fan off, with the limit marked. Because the scale is fixed, switching the
  fan on visibly cools the picture. **Air velocity m/s** has 8 bands from 0 to the velocity
  through the fan cut-outs. The air streaks are coloured on this scale, so they are red and fast
  at the fans and green to blue in the body of the enclosure.
- **Velocities.** Through each fan cut-out: `v = Q per fan / cut-out area`. Enter the cut-out size
  under **Ventilation** (default 177 mm square). Mean upward velocity: `v = Q / (W·D)`. With the fan
  off, the natural convection speed scale is `0.1·√(g·H·ΔT/T)`, typically 0.1 to 0.2 m/s.

## 3b. Heat and airflow on the model (3D view)

With the tab open and **Show on model** on, the enclosure in the 3D view is drawn as a heat map.
This is display only: the design is not changed, and **Show on model** off removes it.

- **Where it draws.** It uses the bounding box of the bodies in the design, so model the
  enclosure (or import it) and it is coloured in place. With no bodies, it draws a box of the H, W
  and D you entered at the origin. Z is up, and the front (door) is the −Y face.
- **Colours.** Each face is coloured by its outside surface temperature at each height, from blue
  (ambient) to red. The scale is fixed to the fan-off case, so switching the fan on visibly cools
  the picture. The legend in the top-right corner of the view marks the internal limit in red.
- **Hot zones.** Any zone over the internal limit has a pulsing red outline. The hottest of them
  gets a red ring and a "Hot spot" label with its temperature.
- **Air, fan off.** Warm air rises from the equipment and collects under the roof (natural
  convection). The plume is stronger when the rise is bigger.
- **Air, fan on.** With the default arrangement, a fan with turning blades shows in the low
  cut-out of each side panel and a louvred filter in each high cut-out. The air streams in at both
  fans, sweeps in past the equipment, rises and leaves through the filters on the same sides.
  With a one-fan arrangement, the fan is low on the front and the stream runs to the filter you chose. The top zone cools from
  red towards the limit as the fan comes in. The caption shows the top temperature with the fan
  and how much it dropped.
- **Outdoors.** The sun position and the hour follow the tab, so **▶ Play day** also plays on the
  model.

Orbit and zoom the view as usual; the overlay follows the model.

## 4. Method and references

| Step | Formula | Reference |
|---|---|---|
| Effective cooling surface | `Ae = Σ b·A`. Exposed side, front or back: b = 0.9. Covered: 0.5. Exposed roof: 1.4. Covered roof: 0.7. Floor: 0. | IEC TR 60890 (DIN VDE 0660-500) surface factors. Reproduces the seven installation-type formulas, for example free-standing `1.8·H·(W+D) + 1.4·W·D`. |
| Heat transfer coefficient | Painted steel 5.5, stainless 3.7, aluminium 12, polyester/GRP 3.5, double-wall 4.5 W/m²K | Published industry values. Use the enclosure maker's value where one is given. |
| Heat balance | `P + Qs = k·Ae·ΔT` | Steady state, one air volume. |
| Device losses | `P = n·Pv·u` (linear) or `n·Pv·u²` (I²) | Manufacturer power-loss data at the operating current, as AS/NZS IEC 61439.1 cl. 10.10 expects. |
| Solar gain | Sol-air method: `Qs = Σ k·Ae,i·α·G_i / h_o` | `G_i` comes from a clear-sky model (Meinel) and the sun's position at your latitude and design day, using each face's compass orientation. Diffuse sky and ground reflection are included. |
| Vertical distribution | Mid-height `ΔT0.5`, top `c·ΔT0.5`, bottom `(2−c)·ΔT0.5` | Take c from IEC TR 60890 for the enclosure. The 1.3 default is an assumption. |
| Filter fan | `V = f·(P + Qs − k·Ae·(Tlim − Ta)) / (Tlim − Ta)` m³/h, with f = 3.1 m³K/Wh at sea level and an altitude correction | Industry practice (enclosure and fan manufacturers' sizing). This is free-blowing airflow: allow for the filter's back pressure. |
| Fan case (picture and results) | Air capacity `Ca = V/f` W/K in parallel with the shell `k·Ae`. Mixed rise `ΔTm = (P + Qs)/(Ca + k·Ae)`. Share of the heat the air takes: `w = Ca/(Ca + k·Ae)`. Top `ΔTm·(1 + (c−1)(1−w))`, bottom `ΔTm·(0.25w + (2−c)(1−w))`. A sized fan is the airflow that puts the top at the limit (found by bisection). | Mixing model built on the IEC TR 60890 distribution: with no fan it gives the natural profile, and with a strong fan the air leaves at about the top temperature. It sizes slightly above the basic formula because it keeps some stratification. It is an engineering estimate, not a CFD result. |
| Heat exchanger | `q = excess / (Tlim − Ta)` W/K | Air-to-air units keep the enclosure's IP rating, which is usually preferred outdoors. |
| Cooling unit | `Qc = P + Qs − k·Ae·(Tlim − Ta)` | Also covers a limit below ambient. Select the next standard size up. |
| Heater | `max(k·Ae·(Tset − Tmin), k·Ae·margin) − Pidle`, + 15 % | Frost case and anti-condensation case. Dew point by the Magnus formula. |
| Service conditions | Warns above 40 °C max or 35 °C 24 h average | AS/NZS IEC 61439.1 cl. 7.1 normal service conditions. Beyond them, agree special service conditions with the assembly manufacturer and derate the devices. |

## 5. Test procedure

### 5.1 Indoor check, by hand

Enter the following:
- **Enclosure:** H 2000, W 800, D 600 mm, *1 Single, free-standing*, *Painted sheet steel*, c 1.30
- **Heat losses:** delete the example lines, then add one line of 1 × 1000 W, load 1.00, I² off
- **Ambient and limits:** max 35 °C, 24 h average 30 °C, min 0 °C, RH 90 %, altitude 0 m,
  internal limit 40 °C, heater setpoint 5 °C, margin 5 K, idle 0 W
- **Outdoor sun:** off

Expected results (check them by hand):

| Result | Hand calculation | Expected |
|---|---|---|
| Effective area Ae | 1.8·2.0·(0.8+0.6) + 1.4·0.8·0.6 | **5.712 m²** |
| k·Ae | 5.5 × 5.712 | **31.42 W/K** |
| Mean rise ΔT | 1000 / 31.42 | **31.8 K** |
| Inside, mid-height | 35 + 31.8 | **66.8 °C** |
| Inside, top | 35 + 1.3 × 31.8 | **76.4 °C**, COOLING NEEDED |
| Inside, bottom | 35 + 0.7 × 31.8 | **57.3 °C** |
| Excess heat at limit | 1000 − 31.42 × 5 | **843 W** |
| Filter fan | 3.1 × 843 / 5 | **523 m³/h** |
| Heat exchanger | 843 / 5 | **168.6 W/K** |
| Cooling unit | same as the excess | **843 W** |
| Heater | 31.42 × 5 × 1.15 | **181 W** |

Then change only these and check how the results move:
1. Installation *2 Single, wall-mounted*: Ae falls to 1.4·0.8·2.6 + 1.8·0.6·2.0 = **5.072 m²**, and every temperature rises.
2. Internal limit 30 °C (below the 35 °C ambient): the filter fan shows "not possible" and the cooling unit becomes 1000 + 31.42 × 5 = **1157 W**.
3. Altitude 1000 m: the fan factor becomes about **3.49** and the airflow rises by about 12 %.
4. Ambient max 45 °C: the AS/NZS IEC 61439.1 service-conditions warning appears.

### 5.2 Outdoor check: west-facing door in SEQ

Press **Reset to example**, then enter the following:
- **Enclosure:** H 1800, W 1200, D 500 mm, *1 Single, free-standing*, painted steel, c 1.30
- **Heat losses:** VSD 22 kW 1 × 660 W at load 0.80 (I² off); MCCB, contactors and busbar 1 × 90 W at load 0.80 (I² on); PLC, PSU and router 1 × 50 W at load 1.00 (I² off). Total P = **635.6 W** (528 + 57.6 + 50).
- **Ambient and limits:** max 40 °C, 24 h average 35 °C, internal limit 50 °C (the rest as in the default)
- **Outdoor sun:** on, latitude −27.5, day 355, door faces **W** (270°), finish 0.50 (RAL 7035), sunshield 1.00, scale 1.00, albedo 0.20, h_o 17

Expected results (within rounding):

| Result | Expected |
|---|---|
| Worst hour | **15:00 solar time**, because the west door takes the afternoon sun |
| Front (west) irradiance at 15:00 | about **690 W/m²**; the roof about **755 W/m²** |
| Solar gain Qs | about **395 W** |
| Total heat | about **1031 W** |
| Inside, top | about **78.4 °C**, COOLING NEEDED |
| Filter fan | about **211 m³/h**, with a note that it lowers the IP rating |
| Heat exchanger | about **68 W/K** |
| Cooling unit | about **682 W** |
| Warning | "Solar gain 395 W is significant…" |

Animation checks:
1. **▶ Play day**: the sun rises behind the enclosure (the back faces east), passes almost overhead at midday, and sets in front of the west door. The door face turns from blue-green to red in the afternoon. The day chart cursor moves with it.
2. **Worst hour** jumps to 15:00.
3. **Inside air**: the door comes off. The air is cooler at the bottom and hotter at the top, and the convection dots rise.
4. Set the door to **E**. The worst hour moves to the morning and the solar gain drops.
5. Press **sunshield 0.2**. Solar gain falls to about **79 W**, the top to about **66.6 °C**, and the fan to about **113 m³/h**.

### 5.3 Fan and on-model check

Use the indoor case from 5.1 (limit 40 °C, ambient 35 °C).

1. Open a design with the enclosure modelled, or an empty design. Turn on **Show on model**. The
   enclosure in the 3D view turns red at the top, with pulsing outlines and a "Hot spot 76 °C"
   label. The warm-air plume rises to the roof.
2. Press **Fan on** (airflow 0, arrangement **Both sides: fan low, filter high**). The picture
   cools over about a second. Fans turn in the low cut-outs of both side panels, and the air rises
   to the filters in the high cut-outs. Expected:

| Result | Expected |
|---|---|
| Fan case airflow | **2 fans × 276 m³/h = 551 m³/h (sized)**, about 5 % above the basic **523 m³/h** |
| With fan: top / mid / bottom | **40.0 / 38.3 / 36.5 °C** |
| Top reduced by the fan | **36.4 K** |
| Air changes | about **574 per hour** (0.96 m³ enclosure) |
| Air velocity: fan cut-out / mean | about **2.45 / 0.32 m/s** (177 mm cut-outs) |
| Fan case | **PASS** |

   In **Cut-away**, the air velocity legend runs 0 to **2.5 m/s**. The streaks are red at the four
   side cut-outs and green to blue in the body, and the heat-source blocks turn from red to
   yellow-green as the fan comes in.
3. Set the airflow to **523** (the basic formula). The top is **40.2 °C**, FAIL, with a warning that the fan is just short. This is the stratification margin the basic formula leaves out.
4. Set the airflow to **300**. The top is **43.4 °C**, and the hot zone stays red at the top of the model.
5. Outdoor case from 5.2 with **Fan on**, airflow 0: sized airflow about **241 m³/h**, or 2 × 121 m³/h (basic 211),
   top 50.0 °C, PASS, with the note that a filter fan lowers the IP rating. With **sunshield 0.2**: about **142 m³/h**, or 2 × 71 m³/h (basic 113).
6. Change the arrangement to **Front, high** and then **Roof**. There is now one fan, low on the
   front, carrying the full 551 m³/h, and the stream follows the new filter. The total does not
   change, because the model assumes the air goes in low and leaves high in every arrangement.
7. With **Both sides** selected, set the installation to *5 Middle of suite, free-standing*. A warning appears:
   the side panels are against the neighbours, so the fans and filters there cannot breathe.

### 5.4 Command line (optional)

The same calculation runs headless, which is useful for checking a result or for a batch of
enclosures:

```json
[{"command":"thermal.enclosure","params":{"height_mm":2000,"width_mm":800,"depth_mm":600,
  "loads":[{"name":"Total","quantity":1,"loss_w":1000,"utilisation":1}],
  "environment":{"t_max":35,"t_avg24":30,"t_internal_limit":40}}}]
```

Save that as `thermal.json` and run `solidcraft-cli run thermal.json` from the build folder. The
JSON that **Copy inputs** produces is the same parameter set.

## Limits (read before relying on a result)

- **This is a design estimate.** Temperature-rise verification by calculation is only valid within
  the scope of AS/NZS IEC 61439.1 cl. 10.10.4 (its current and compartment limits). It needs the
  IEC TR 60890 factors and the manufacturers' power-loss data at the operating currents. For a
  formal design verification record, apply those factors (c and the TR's own constants) yourself
  and check the result.
- The IEC TR 60890 curves are copyright and are not built in. Enter c from your licensed copy.
- Steady state, one air volume, no internal partitions, no forms of separation, and no thermal mass.
  The ambient is held at the design maximum at every hour, which is conservative outdoors.
- The clear-sky model and the absorptance, sunshield and h_o values are typical figures. Confirm
  the design ambient, solar irradiance and any sunshield requirement against the project
  specification (for example, the client's standards for outdoor switchboards).
- The cut-away contours, the heat-source hot spots and the air velocities are an estimate drawn
  from the heat balance, not a CFD solution. Where the layout is tight, or a device runs near its
  rating, confirm with the device makers' derating data or a CFD study.
- The on-model picture is an animated estimate built on the same numbers. It is not CFD: it does
  not model internal partitions, device placement, short-circuiting between inlet and outlet, or
  the duct losses through the filters.
- With fans on both sides, the model assumes the two fans are equal and in parallel, so each
  takes half the airflow. Keep the fans and filters on the same side well apart vertically (as in
  your side-panel cut-outs) so the hot exhaust is not drawn back into the fan. Check that the
  equipment layout does not block the cross-flow from the side fans.
- Filter-fan airflow is free-blowing. Select the fan on its curve with the filter fitted, and check
  that the IP rating it leaves meets the specification.
