# `SPR-15-T03` — Defensive Web Security Scanner & Intelligent API Fuzzer (`roze.sec.web`)

## 1. Overview & Authorization Boundary

[stdlib/src/websec.roze](file:///home/firoze/projects/Others/roze/stdlib/src/websec.roze) (`import "websec"` / `"roze.sec.web"` / `"owasp"`) provides a **pure-Roze, dual-backend (Java 25 LTS JVM + Cranelift Native)** defensive web security auditing engine and deterministic REST/JSON mutation fuzzer.

> **Security & Scope Boundary**: Both the scanner (`WebScanConfig`) and fuzzer (`FuzzConfig`) enforce explicit `is_authorized` and `authorized_host` checks and refuse out-of-scope or unauthorized targets. SQLi/XSS auditors use SAST pattern checks, inert markers, and local response-variance comparison rather than active exploitation payloads.

---

## 2. Architecture & Public APIs

| Section | Subsystem | Core Types & Functions |
| :--- | :--- | :--- |
| **1** | **Scope-Restricted Web Scanner** | `WebScanConfig`, `WebHttpObservation`, `WebSecFinding`, `websec_scanner_create`, `websec_is_in_scope`, `websec_audit_http_response` |
| **2** | **Defensive SQLi Auditor** | `SqliVarianceReport`, `websec_sqli_audit_source`, `websec_sqli_assess_local_responses` |
| **3** | **Defensive XSS Auditor** | `websec_xss_audit_source`, `websec_xss_audit_reflection` |
| **4** | **SSRF Security Auditor** | `SsrfValidationResult`, `websec_ssrf_validate_url` (scheme, loopback, RFC1918, cloud metadata `169.254.169.254`, allowlist) |
| **5** | **Path Traversal Auditor** | `PathValidationResult`, `websec_url_decode`, `websec_path_validate` (double-URL decode, backslash normalization, `..` containment) |
| **6** | **15-Strategy REST/JSON Fuzzer** | `FuzzConfig`, `FuzzCase`, `FuzzRunSummary`, `websec_fuzz_config_new`, `websec_fuzz_mutate_json`, `websec_fuzz_run_corpus`, `websec_fuzz_record_outcome`, `websec_fuzz_minimize_payload` |
| **7** | **Optional AFL++ & OWASP ZAP** | `WebSecExtToolStatus`, `websec_ext_check_aflpp`, `websec_ext_check_zap`, `websec_ext_parse_afl_stats`, `websec_ext_parse_zap_alerts` |
| **8** | **Reporting Engine** | `WebSecReport`, `websec_report_build`, `websec_report_generate_json`, `websec_report_generate_html`, `websec_report_generate_text` |

---

## 3. Test Execution

```bash
cargo test -p roze-compiler --test golden spr15_websec_fuzzer_suite
cargo test -p roze-compiler --test native_golden native_spr15_websec_fuzzer_suite
```

---

## 4. Known Limitations

- `afl-fuzz` (AFL++) and `zap.sh`/`zaproxy` (OWASP ZAP) are optional host dependencies; when absent from `PATH`, Roze reports their absence clearly and runs its built-in analyzers.
- DNS rebinding protection in offline URL validation inspects literal IPv4/hostnames; runtime DNS pinning should also be enforced in live HTTP clients.
