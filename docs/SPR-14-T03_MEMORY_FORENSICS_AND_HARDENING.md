# `SPR-14-T03` — Defensive Memory Forensics & Binary Security Analyzer (`roze.sec.forensics`)

## 1. Overview & Security Boundary

The `roze.sec.forensics` module ([stdlib/src/forensics.roze](file:///home/firoze/projects/Others/roze/stdlib/src/forensics.roze)) provides a **pure-Roze, dual-backend (Java 25 LTS JVM + Cranelift Native)** defensive memory-forensics and binary-hardening auditing suite.

> **Security Boundary**: All capabilities are strictly **defensive and offline**. The module does not synthesize executable ROP exploit chains, generate ASLR/NX bypass payloads, or perform unauthorized live process attachment.

---

## 2. Architecture & Module Responsibilities

| Section | Subsystem | Core Types & Entrypoints |
| :--- | :--- | :--- |
| **1–11** | Baseline Memory & Emulation | `MemoryRegion`, `parse_proc_maps`, `virtual_query_to_region`, `ElfCoreDump`, `WindowsMinidump`, `rop_harvest_gadgets`, `detect_stack_pivots`, `SandboxHarness` |
| **12** | **Memory Dump Analyzer** | `MemoryDumpAnalysis`, `forensics_memory_analyze_dump`, `forensics_memory_analyze_regions`, `forensics_hex_dump`, `pattern_find_wildcard` |
| **13** | **Kernel Forensics** | `KernelSymbol`, `KernelModuleInfo`, `KernelStructCheck`, `KernelListNode`, `KernelAuditReport`, `forensics_kernel_parse_symbols`, `forensics_kernel_inspect` |
| **14** | **Offline ROP Surface Analyzer** | `RopSectionInput`, `RopSectionSurface`, `RopSurfaceReport`, `forensics_rop_analyze_surface` |
| **15** | **ELF Hardening Auditor** | `BinaryHardeningReport`, `forensics_binary_audit_elf` (ASLR, PIE, NX, ExecStack, Stack Canary, RELRO, RWX `PT_LOAD`) |
| **16** | **Security Scoring & Reporting** | `SecurityFinding`, `SecurityAssessment`, `forensics_assess_findings`, `forensics_audit_elf_full`, `forensics_report_generate_json`, `forensics_report_generate_text` |
| **17** | **Optional External Bridges** | `ExternalToolResult`, `forensics_ext_check_volatility3`, `forensics_ext_check_ropgadget`, `forensics_ext_parse_volatility_output` |

---

## 3. Supported Formats & Hardening Checks

- **Memory Dumps**: Linux `/proc/<pid>/maps`, Windows `MEMORY_BASIC_INFORMATION` (`VirtualQueryEx`), ELF Core Dumps (`ET_CORE`), Windows Minidumps (`MDMP`), and raw offline buffers.
- **ELF32 / ELF64 Hardening Properties** (`Enabled`, `Disabled`, `Partial`, `Not detected`, `Not applicable`, `Unknown`):
  - **PIE / ASLR**: `ET_DYN` + `PT_INTERP` / `DF_1_PIE` vs `ET_EXEC`
  - **NX / DEP & Executable Stack**: `PT_GNU_STACK` (`PF_X` clear vs set)
  - **Stack Canary**: `__stack_chk_fail` / `__stack_chk_guard` presence in symbol/dynamic metadata
  - **RELRO**: `PT_GNU_RELRO` + `DT_BIND_NOW` / `DF_BIND_NOW` / `DF_1_NOW` (`Full` vs `Partial` vs `Disabled`)
  - **RWX Segments**: `PT_LOAD` segments with simultaneous `R+W+X` flags (`p_flags & 7 == 7`)

---

## 4. Defensive Example in Roze

```roze
import "roze.sec.forensics";

func main() {
    // 1. Audit an offline /proc/<pid>/maps capture
    let maps = "00400000-00410000 r-xp 00000000 00:00 0 /usr/sbin/service\n" +
               "01000000-01020000 rwxp 00000000 00:00 0 [heap]\n";
    let mem = forensics_memory_analyze_dump(list_new(), maps);
    println("RWX regions found: " + int_to_str(mem.rwx_count));

    // 2. Check optional Volatility 3 availability (graceful fallback)
    let vol = forensics_ext_check_volatility3();
    println(vol.status_msg);
}
```

---

## 5. Test Execution

```bash
# New SPR-14-T03 defensive forensics & hardening suites
cargo test -p roze-compiler --test golden spr14_forensics_hardening_suite
cargo test -p roze-compiler --test native_golden native_spr14_forensics_hardening_suite

# Baseline M9-T05 defensive forensics suites
cargo test -p roze-compiler --test golden sec_memory_forensics_suite
cargo test -p roze-compiler --test native_golden native_sec_memory_forensics_suite
```

---

## 6. Known Limitations

- Binary hardening auditing currently targets **ELF32 and ELF64**; PE/Mach-O hardening flags can be added in future extensions using `pe_parse` / `macho_parse` from `stdlib/src/binary.roze`.
- Heuristic scores (`0–100`) are deterministic severity-weighted summaries for triage and **not** a formal proof of security.
- Volatility 3 and ROPgadget are optional host dependencies; when absent from `PATH`, Roze reports their absence explicitly and relies on the built-in offline analyzers.
