<!-- [LAYER: UI] -->
# HEAV3NS-PRESS Research Papers & Architecture Briefs

<p align="center">
  <a href="../README.md">Docs Hub</a> ·
  <a href="companion-brief.md">Companion Brief</a> ·
  <a href="philosophy.md">Philosophy</a> ·
  <a href="whitepaper.md">Whitepaper</a> ·
  <a href="../architecture/current.md">Architecture</a>
</p>

This section contains formal executive briefs, architectural philosophies, and the full technical whitepaper defining **HEAV3NS-PRESS**.

---

## Papers catalog & recommended reading order

```mermaid
flowchart LR
  P1["1. Companion Brief<br/>(Executive summary & workspace metrics)"]
  P2["2. Philosophy<br/>(Category distillation & deploy-and-abandon)"]
  P3["3. Whitepaper<br/>(Full mathematical & architectural treatise)"]

  P1 --> P2 --> P3
```

| Paper | Audience | Summary |
| :--- | :--- | :--- |
| **[Companion Brief](companion-brief.md)** | Technical leads, architects, evaluators | High-level summary of the system, verified metrics, and benchmark findings. |
| **[A Philosophy of Autonomous Publishing](philosophy.md)** | Builders, system designers, developers | The foundational doctrines: category dismantling, 0% I/O domain purity, and autonomous endurance. |
| **[Technical Whitepaper](whitepaper.md)** | Systems engineers, platform researchers | Deep technical analysis of the CAS Merkle storage engine, self-healing state machine, and supervisor loop. |

---

## Verification

All quantitative metrics and architectural claims in these papers are verified against live code:

```bash
cargo test --all-targets
./scripts/verify.sh
```

