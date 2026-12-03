# `SPR-15-T02` — Defensive Payload Analysis, Shellcode Detection & Encoding Security Analyzer (`roze.sec.forensics`)

## 1. Overview & Security Boundary

Sections 18–23 of [stdlib/src/forensics.roze](file:///home/firoze/projects/Others/roze/stdlib/src/forensics.roze) (`roze.sec.forensics`) implement a **pure-Roze, dual-backend (Java 25 LTS JVM + Cranelift Native)** defensive payload-analysis, encoding-detection, polymorphic-similarity, null-byte validation, process-injection detection, and YARA-style signature matching suite.

> **Security Boundary**: Strictly defensive static and telemetry analysis. Does **not** generate reverse/bind shells, staged exploit payloads, polymorphic evasion encoders, null-byte-free exploit payloads, or process-injection execution.

---

## 2. Architecture & Public APIs

| Section | Subsystem | Core Types & Functions |
| :--- | :--- | :--- |
| **18** | **Payload Analysis & Classification** | `ByteFrequencyProfile`, `PayloadInspection`, `forensics_payload_byte_frequency`, `forensics_payload_inspect`, `forensics_detect_decoder_stub_pattern`, `forensics_identify_binary_format` |
| **19** | **Encoding Detection Engine** | `EncodingAnalysis`, `forensics_xor_u8`, `forensics_detect_single_byte_xor`, `forensics_detect_xtea_signature`, `forensics_encoding_is_base64`, `forensics_encoding_decode_base64`, `forensics_encoding_is_hex`, `forensics_encoding_decode_hex`, `forensics_encoding_analyze` |
| **20** | **Polymorphic Similarity Detection** | `PolymorphicComparison`, `forensics_polymorphic_compare` (L1 histogram similarity, entropy delta, 2-gram Jaccard overlap, stub matching) |
| **21** | **Null-Byte & Boundary Validation** | `NullByteReport`, `forensics_binary_find_null_bytes` |
| **22** | **Process Injection Detection** | `InjectionAnalysis`, `forensics_injection_analyze` (`VirtualAllocEx`, `WriteProcessMemory`, `CreateRemoteThread`, `NtWriteVirtualMemory`, `NtCreateThreadEx`, `QueueUserAPC`, RWX transitions) |
| **23** | **YARA & Optional External Tools** | `YaraRule`, `YaraMatch`, `yara_rule_new`, `forensics_yara_scan`, `forensics_yara_export_json`, `forensics_ext_check_yara`, `forensics_ext_check_radare2`, `forensics_ext_check_ghidra`, `forensics_ext_check_capstone`, `forensics_ext_check_volatility3` |

---

## 3. Defensive Example in Roze

```roze
import "roze.sec.forensics";

func main() {
    let sample = parse_hex_pattern_bytes("E8 00 00 00 00 5B 90 90");
    let insp = forensics_payload_inspect(sample, 32);
    println("Classification: " + insp.classification + " (" + int_to_str(insp.confidence_pct) + "%)");

    let enc = forensics_encoding_analyze(sample);
    println("Encoding summary: " + enc.summary);
}
```

---

## 4. Test Execution

```bash
cargo test -p roze-compiler --test golden spr15_payload_analyzer_suite
cargo test -p roze-compiler --test native_golden native_spr15_payload_analyzer_suite
cargo test -p roze-compiler --test golden sec_memory_forensics_suite
cargo test -p roze-compiler --test native_golden native_sec_memory_forensics_suite
```

---

## 5. Known Limitations

- Optional external tools (`yara`, `vol`/`vol3`, `r2`, `analyzeHeadless`, `cstool`) are probed via `PATH`; when absent, Roze reports their status cleanly and runs its built-in offline analyzers.
- Single-byte XOR detection uses frequency-weighted printable ASCII scoring; multi-byte/stream-cipher payloads require known-key or YARA/entropy correlation.
