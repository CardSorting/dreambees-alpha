<!-- [LAYER: DOMAIN] -->
# 03 — Metrics, Graph Forensics, and the SPI Diagnostic Taxonomy

This specification defines the mathematical formulas, graph algorithms, and diagnostic codes (`SPI-101` through `SPI-403`) used by Joyzoning's **Spider Forensic Engine** and **Stability Policy**.

---

## 1. Node-Level AST & Code Metrics

For every source file $v \in V$ in the project graph $G = (V, E)$:

### 1.1 Logic Density ($D_L$)
$$D_L(v) = \frac{N_{\text{logic}}(v)}{\max(1, N_{\text{total}}(v))}$$
- `DOMAIN`: `optimalLogicDensity = 0.15`
- `CORE`: `optimalLogicDensity = 0.05`
- `INFRASTRUCTURE`: `optimalLogicDensity = 0.05`
- `PLUMBING`: `optimalLogicDensity = 0.00`
- `UI`: `optimalLogicDensity = 0.00`

### 1.2 I/O Entropy ($E_{IO}$)
$$E_{IO}(v) = \frac{I_{\text{external}}(v)}{\max(1, I_{\text{total}}(v))}$$
- `DOMAIN`: `0.00` (**Strict 0% I/O**)
- `CORE`: `0.00` (Delegates I/O to `INFRASTRUCTURE`)
- `PLUMBING`: `0.00`
- `INFRASTRUCTURE`: `1.00`
- `UI`: `1.00`

### 1.3 Cognitive Complexity & Maintainability Index
- Cognitive complexity and Halstead volume formulas monitor structural load.

---

## 2. Robert C. Martin Coupling Metrics
- **Afferent Coupling ($C_a$)**: Incoming dependencies (dependents).
- **Efferent Coupling ($C_e$)**: Outgoing dependencies.
- **Instability ($I$)**: $C_e / (C_a + C_e)$.
- **Abstractness ($A$)**: Abstract symbols / total symbols.
- **Distance ($D$)**: $|A + I - 1|$.

---

## 3. Graph Topology Algorithms
- **Weighted Blast Radius ($BR$)**: Weighted direct and transitive dependents ($w(\text{domain})=2.0$, $w(\text{core})=1.5$, $w(\text{other})=1.0$).
- **Structural Bridges (`SPI-207`)**: Tarjan articulation points connecting distinct subgraphs.
- **Orphan Detection (`SPI-204`)**: Unreachable internal modules with $C_a = 0$.

---

## 4. 5-Factor Structural Entropy Formula ($E_S$)
$$E_S = \min\left(1.0, \; 0.10 \cdot S_{\text{depth}} + 0.15 \cdot S_{\text{naming}} + 0.15 \cdot S_{\text{orphan}} + 0.40 \cdot S_{\text{coupling}} + 0.20 \cdot S_{\text{complexity}} + P_{\text{cycles}}\right)$$
$$\text{Stability Index } (SI) = \text{round}((1.0 - E_S) \times 100)$$

---

## 5. SPI Diagnostic Code Summary
- **Series 100**: Transient Integrity Advisories (`SPI-101`..`112`)
- **Series 200**: Structural & Architectural Violations (`SPI-201`..`209`)
- **Series 300**: Predictive & Evolutionary Alerts (`SPI-300`..`302`)
- **Series 400**: Security & Substrate Hygiene Violations (`SPI-401`..`403`)

