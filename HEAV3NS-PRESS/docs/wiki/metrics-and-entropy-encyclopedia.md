<!-- [LAYER: UI] -->
# Metrics, Entropy Math, & Forensics Encyclopedia

<p align="center">
  <a href="README.md">Wiki Hub</a> ·
  <a href="../OPERATIONS.md">Operations</a> ·
  <a href="../CODEBASE_STANDARDS.md">Codebase Standards</a> ·
  <a href="../papers/whitepaper.md">Whitepaper</a>
</p>

A mathematical and forensic guide to the metrics, entropy calculations, and graph properties evaluated across **HEAV3NS-PRESS**.

---

## 1. Joyzoning Structural Entropy ($E_S$)

Structural Entropy measures the degree of coupling and disorder across architectural boundaries:

$$E_S = w_D \cdot D + w_N \cdot N + w_O \cdot O + w_C \cdot C + w_{Comp} \cdot M_{comp} + P_{cycle}$$

Where:
- $D$: Dependency Depth Penalty (exceeding 3 parent imports).
- $N$: Naming/Symbol Resonance Penalty (confusing cross-zone names).
- $O$: Orphan / Ghost Coupling Penalty.
- $C$: Layer Coupling Penalty (e.g. Domain importing I/O).
- $M_{comp}$: Cyclomatic Complexity Variance.
- $P_{cycle}$: Strongly Connected Component (Cycle) Penalty.

In HEAV3NS-PRESS, $E_S$ evaluates to **0.0019** (SOVEREIGN grade).

---

## 2. Stability Index ($SI$)

The Stability Index reflects the proportion of architectural rules satisfied across all analyzed source files:

$$SI = \max\left(0, 1.0 - \frac{E_S}{E_{threshold}}\right) \times 100\%$$

A score of **100%** indicates zero blocking violations and full adherence to spatial boundaries.

---

## 3. Gini Hubbiness & Tarjan Articulation Bridges

### Gini Hubbiness
The Gini coefficient measures the inequality of incoming/outgoing dependency distribution across modules. A healthy modular architecture maintains a Gini score between `0.4` and `0.7`, preventing either flat anarchy or extreme monolithic concentration.
- Current HEAV3NS-PRESS Gini score: **0.5649**.

### Tarjan Articulation Bridges (`SPI-207`)
In Tarjan's bridge-finding algorithm, an edge or node whose removal disconnects the graph is an articulation point. In HEAV3NS-PRESS:
- `src/domain/interfaces/mod.rs` is a deliberate articulation bridge connecting domain traits to infrastructure adapters.
- `src/ui/mod.rs` connects CLI and HTTP presenters to core use-cases.

---

## 4. Prometheus Telemetry at `/metrics`

Live operational telemetry emitted on `GET /metrics`:

| Metric Name | Prometheus Type | Description |
| :--- | :--- | :--- |
| `heav3ns_press_uptime_seconds` | Gauge | Total process uptime |
| `heav3ns_press_content_total` | Gauge | Count of content entities |
| `heav3ns_press_health_status` | Gauge | `0` (Healthy), `1` (Degraded), `2` (Critical) |
| `heav3ns_press_disk_free_bytes` | Gauge | Host storage availability in bytes |
| `heav3ns_press_quarantined_items` | Gauge | Isolated damaged records |

