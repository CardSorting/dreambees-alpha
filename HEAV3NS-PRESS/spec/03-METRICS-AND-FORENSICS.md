<!-- [LAYER: DOMAIN] -->
# 03 — Metrics & Forensic Auditing

## 1. Structural Entropy ($E_S$)

Structural Entropy quantifies the coupling, layer purity, and boundary compliance of the repository:

$$E_S = w_D \cdot D + w_N \cdot N + w_O \cdot O + w_C \cdot C + w_{Comp} \cdot M_{comp} + P_{cycle}$$

Thresholds in HEAV3NS-PRESS:
- Max Depth: 4
- Max Relative Import Depth: 3
- Current Measured $E_S$: **0.0023** (SOVEREIGN Grade)

---

## 2. Stability Index ($SI$)

The proportion of architectural rules satisfied:

$$SI = \max\left(0, 1.0 - \frac{E_S}{E_{threshold}}\right) \times 100\%$$

Current measured $SI$: **100% (SOVEREIGN)**.

---

## 3. Diagnostic Code Taxonomy (`SPI-*`)

- `SPI-106`: Symbol Resonance across multiple zones.
- `SPI-201`: Circular Dependency (Blocking).
- `SPI-206`: Domain I/O Leak (Blocking).
- `SPI-207`: Tarjan Articulation Bridge (Advisory).
- `SPI-208`: Missing or Misaligned Header Tag (Blocking).
- `SPI-209`: Import Depth Exceeded (Blocking).

