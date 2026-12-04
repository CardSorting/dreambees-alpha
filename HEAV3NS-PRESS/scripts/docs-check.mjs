#!/usr/bin/env node
/** [LAYER: UI] */
/**
 * Zero-dependency CLI verifier for HEAV3NS-PRESS documentation guardrails.
 * Verifies required docs, ADRs, Playbooks, Wiki, Postmortems, Knowledge Base,
 * [LAYER] headers, relative links, and live codebase metric parity.
 */

import fs from "node:fs";
import path from "node:path";

const args = process.argv.slice(2);
const wantJson = args.includes("--json");
const targetDir = args.find((a) => !a.startsWith("-")) || ".";
const rootDir = path.resolve(targetDir);

const REQUIRED_DOCS = [
  "README.md",
  "AGENTS.md",
  "SOUL.md",
  "VALIDATION_REPORT.md",
  "Cargo.toml",
  "docs/README.md",
  "docs/DOCS_GUIDE.md",
  "docs/AGENT_STACK.md",
  "docs/PROJECT_MAP.md",
  "docs/CODE_TO_DOC_MAP.md",
  "docs/CONSTITUTION.md",
  "docs/CODEBASE_STANDARDS.md",
  "docs/MAINTAINER.md",
  "docs/GETTING_STARTED.md",
  "docs/GLOSSARY.md",
  "docs/CI_INTEGRATION.md",
  "docs/PROPAGATION.md",
  "docs/OPERATIONS.md",
  "docs/SECURITY_BEST_PRACTICES.md",
  "docs/RELEASING.md",
  "docs/MCP_GUIDE.md",
  "docs/architecture/current.md",
  "docs/papers/README.md",
  "docs/papers/companion-brief.md",
  "docs/papers/philosophy.md",
  "docs/papers/whitepaper.md",
  "docs/api/README.md",
  "docs/api/public-api.md",
  "docs/api/cli.md",
  "docs/api/errors.md",
  "docs/adr/README.md",
  "docs/adr/0000-adr-template.md",
  "docs/adr/0001-autonomous-distillation-and-deploy-and-abandon.md",
  "docs/adr/0002-zero-io-domain-and-joyzoning-architecture.md",
  "docs/adr/0003-agent-native-mcp-and-json-protocols.md",
  "docs/adr/0004-sha256-cas-merkle-backups-and-immutable-revisions.md",
  "docs/adr/0005-self-healing-state-reconciliation-and-quarantine.md",
  "docs/adr/0006-diataxis-documentation-and-knowledge-governance.md",
  "docs/playbooks/README.md",
  "docs/playbooks/architectural-violation-remediation.md",
  "docs/playbooks/corrupted-state-and-quarantine-recovery.md",
  "docs/playbooks/autonomous-engine-stalls-and-drift.md",
  "docs/playbooks/mcp-and-agent-troubleshooting.md",
  "docs/playbooks/backup-and-disaster-recovery.md",
  "docs/wiki/README.md",
  "docs/wiki/mental-models.md",
  "docs/wiki/rust-recipes.md",
  "docs/wiki/mcp-and-agent-harnesses.md",
  "docs/wiki/metrics-and-entropy-encyclopedia.md",
  "docs/postmortems/README.md",
  "docs/postmortems/0000-postmortem-template.md",
  "docs/postmortems/PM-001-corrupted-wal-mid-stream-torn-write.md",
  "docs/postmortems/PM-002-cas-bit-flip-and-silent-corruption-prevention.md",
  "docs/postmortems/PM-003-multibyte-utf8-panic-in-slug-and-excerpt.md",
  "docs/postmortems/PM-004-scheduled-publishing-clock-skew-and-drift.md",
  "docs/postmortems/PM-005-path-traversal-via-malicious-content-slugs.md",
  "docs/kb/README.md",
  "docs/kb/knowledge-handling-architecture.md",
  "docs/kb/symptom-diagnosis-matrix.md",
  "docs/kb/faq-and-edge-cases.md",
  "templates/AGENTS.adopter.md",
  "spec/00-CANONICAL-MODEL.md",
  "spec/01-SYNTAX-AND-HEADERS.md",
  "spec/02-DEPENDENCY-AND-COMPOSITION-RULES.md",
  "spec/03-METRICS-AND-FORENSICS.md",
  "spec/04-ENFORCEMENT-AND-LENIENCY.md",
  "spec/05-PORTABLE-SUBSTRATE-TRINITY.md",
  "workflows/01-TRIAD-AUDIT-PLANNING.md",
  "workflows/02-TACTICAL-REFACTORING-SOPS.md",
  "workflows/03-ADOPTING-IN-EXISTING-PROJECTS.md",
  "workflows/04-AUTONOMOUS-ENDURANCE-AND-TICK-SUPERVISION.md",
  "workflows/05-CAS-AND-STATE-RECONCILIATION.md"
];

const REQUIRED_DOCS_README_SECTIONS = [
  "## At a glance",
  "## Project configuration",
  "## Reading paths by audience",
  "## Where to document what",
  "## Release & policy",
  "## Local development",
  "## Principles"
];

const TAXONOMY_RULES = [
  {
    prefix: "docs/adr/",
    hub: "docs/adr/README.md",
    key: "adrs",
    skip: ["README.md", "0000-adr-template.md"],
    sections: ["## Status", "## Context", "## Decision", "## Consequences", "## Verification"]
  },
  {
    prefix: "docs/playbooks/",
    hub: "docs/playbooks/README.md",
    key: "playbooks",
    skip: ["README.md"],
    sections: ["## Triage at a glance", "## Remediation steps", "## Verification"]
  },
  {
    prefix: "docs/wiki/",
    hub: "docs/wiki/README.md",
    key: "wikiPages",
    skip: ["README.md"],
    sections: []
  },
  {
    prefix: "docs/postmortems/",
    hub: "docs/postmortems/README.md",
    key: "postmortems",
    skip: ["README.md", "0000-postmortem-template.md"],
    sections: ["## Summary", "## Root cause", "## Action items", "## Lessons learned"]
  },
  {
    prefix: "docs/kb/",
    hub: "docs/kb/README.md",
    key: "kbArticles",
    skip: ["README.md"],
    sections: []
  }
];

function scanMarkdownFiles(dir, baseDir = "") {
  let results = [];
  const entries = fs.readdirSync(dir, { withFileTypes: true });
  for (const entry of entries) {
    if (entry.name.startsWith(".") || entry.name === "target" || entry.name === "tests" || entry.name === "node_modules") {
      continue;
    }
    const fullPath = path.join(dir, entry.name);
    const relPath = path.join(baseDir, entry.name).replace(/\\/g, "/");
    if (entry.isDirectory()) {
      results = results.concat(scanMarkdownFiles(fullPath, relPath));
    } else if (entry.isFile() && entry.name.endsWith(".md")) {
      results.push({ fullPath, relPath, content: fs.readFileSync(fullPath, "utf8") });
    }
  }
  return results;
}

const markdownFiles = scanMarkdownFiles(rootDir);
const fileMap = new Map();
for (const file of markdownFiles) {
  fileMap.set(file.relPath, file.content);
}

const missingDocs = [];
for (const req of REQUIRED_DOCS) {
  const full = path.join(rootDir, req);
  if (!fs.existsSync(full)) {
    missingDocs.push(req);
  }
}

const missingHeaders = [];
const headerRegex = /<!--\s*\[LAYER:\s*([A-Z_]+)\]\s*-->/;
for (const file of markdownFiles) {
  const firstChunk = file.content.slice(0, 10240);
  if (!headerRegex.test(firstChunk)) {
    missingHeaders.push(file.relPath);
  }
}

const missingSections = [];
const docsReadme = fileMap.get("docs/README.md") || "";
if (docsReadme) {
  for (const sec of REQUIRED_DOCS_README_SECTIONS) {
    if (!docsReadme.includes(sec)) {
      missingSections.push(`docs/README.md missing section: ${sec}`);
    }
  }
  for (const link of [
    "AGENT_STACK.md", "GETTING_STARTED.md", "OPERATIONS.md",
    "MAINTAINER.md", "PROJECT_MAP.md", "CODE_TO_DOC_MAP.md", "papers/companion-brief.md",
    "papers/philosophy.md", "papers/whitepaper.md", "adr/README.md", "playbooks/README.md",
    "wiki/README.md", "postmortems/README.md", "kb/README.md"
  ]) {
    if (!docsReadme.includes(link)) {
      missingSections.push(`docs/README.md missing required link: ${link}`);
    }
  }
  if (!docsReadme.includes("```mermaid")) {
    missingSections.push("docs/README.md missing Mermaid diagram");
  }
}

const taxonomyCounts = { adrs: 0, playbooks: 0, wikiPages: 0, postmortems: 0, kbArticles: 0 };
for (const rule of TAXONOMY_RULES) {
  const hubContent = fileMap.get(rule.hub) || "";
  for (const file of markdownFiles) {
    if (!file.relPath.startsWith(rule.prefix)) continue;
    const base = file.relPath.slice(rule.prefix.length);
    if (rule.skip.includes(base) || base.includes("/")) continue;
    taxonomyCounts[rule.key] += 1;
    if (!hubContent.includes(base)) {
      missingSections.push(`${rule.hub} missing index link to: ${base}`);
    }
    for (const sec of rule.sections) {
      if (!file.content.includes(sec)) {
        missingSections.push(`${file.relPath} missing required section: ${sec}`);
      }
    }
  }
}

const brokenLinks = [];
let linksChecked = 0;
const linkRegex = /\[[^\]]+\]\(([^)]+)\)/g;

for (const file of markdownFiles) {
  const stripped = file.content
    .replace(/```[\s\S]*?```/g, "")
    .replace(/`[^`\n]+`/g, "");
  let match;
  linkRegex.lastIndex = 0;
  while ((match = linkRegex.exec(stripped)) !== null) {
    const rawTarget = match[1].trim();
    if (
      !rawTarget ||
      rawTarget.startsWith("http://") ||
      rawTarget.startsWith("https://") ||
      rawTarget.startsWith("mailto:") ||
      rawTarget.startsWith("file://") ||
      rawTarget.startsWith("conversation://") ||
      rawTarget.startsWith("#")
    ) {
      continue;
    }
    const noAnchor = rawTarget.split("#")[0].replace(/\/+$/, "");
    if (!noAnchor) continue;
    linksChecked += 1;
    const targetOnDisk = path.resolve(path.dirname(file.fullPath), noAnchor);
    if (!fs.existsSync(targetOnDisk)) {
      brokenLinks.push({
        file: file.relPath,
        target: rawTarget,
        resolved: path.relative(rootDir, targetOnDisk)
      });
    }
  }
}

const metricMismatches = [];
const cargoToml = fs.readFileSync(path.join(rootDir, "Cargo.toml"), "utf8");
const versionMatch = cargoToml.match(/version\s*=\s*"([^"]+)"/);
const cargoVersion = versionMatch ? versionMatch[1] : null;

if (cargoVersion && docsReadme && !docsReadme.includes(cargoVersion)) {
  metricMismatches.push(`docs/README.md does not reference Cargo.toml version: ${cargoVersion}`);
}

const passed =
  missingDocs.length === 0 &&
  missingHeaders.length === 0 &&
  missingSections.length === 0 &&
  brokenLinks.length === 0 &&
  metricMismatches.length === 0;

const result = {
  passed,
  requiredDocsChecked: REQUIRED_DOCS.length,
  markdownFilesScanned: markdownFiles.length,
  linksChecked,
  taxonomyCounts,
  missingDocs,
  missingHeaders,
  missingSections,
  brokenLinks,
  metricMismatches
};

if (wantJson) {
  console.log(JSON.stringify(result, null, 2));
  process.exit(passed ? 0 : 1);
}

if (!passed) {
  console.error("======================================================================");
  console.error("  HEAV3NS-PRESS DOCUMENTATION GUARDRAILS — FAILED");
  console.error("======================================================================");
  for (const m of missingDocs) console.error(`  [MISSING DOC]     ${m}`);
  for (const h of missingHeaders) console.error(`  [MISSING HEADER]  ${h}`);
  for (const s of missingSections) console.error(`  [SECTION/LINK]    ${s}`);
  for (const b of brokenLinks) console.error(`  [BROKEN LINK]     ${b.file} -> ${b.target} (resolved: ${b.resolved})`);
  for (const mm of metricMismatches) console.error(`  [METRIC DRIFT]    ${mm}`);
  console.error("======================================================================");
  process.exit(1);
}

console.log(
  `docs:check OK — ${result.requiredDocsChecked} required docs (${taxonomyCounts.adrs} ADRs, ${taxonomyCounts.playbooks} playbooks, ${taxonomyCounts.wikiPages} wiki pages, ${taxonomyCounts.postmortems} postmortems, ${taxonomyCounts.kbArticles} KB articles), ${result.markdownFilesScanned} markdown files (100% [LAYER] tagged), ${result.linksChecked} relative links verified, live metrics in sync`
);

