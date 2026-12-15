# 🌹 The Roze Programming Language (v2.0 — Java 60% + Go 40%)

[![CI](https://github.com/firoze/roze/actions/workflows/ci.yml/badge.svg)](https://github.com/firoze/roze/actions)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://opensource.org/licenses/MIT)
[![Release](https://img.shields.io/badge/release-v2.0.0-rose.svg)](https://github.com/firoze/roze/releases/tag/v1.0.0)
[![Documentation](https://img.shields.io/badge/docs-rozehub-blue.svg)](https://rozehub.roze-lang.org)

**Roze** is a universal, statically typed programming language combining **60% Java 25 LTS** structure (`class`, `record`, `interface`, `implements`, `extends`, `switch`, `var`, `;`) with **40% Go** ergonomics (`func`, `:=`, `struct`, `defer`, `go`, clean `name Type` signatures). It compiles to both **Native Cranelift** and **Java 25 LTS JVM**, features deterministic ARC memory, and achieves 100% self-hosting independence across all 10 computing domains.

---

## ⚡ Quickstart

### Install via One-Line Script
```bash
# Linux & macOS:
curl -fsSL https://roze-lang.org/install.sh | bash

# Windows (PowerShell):
iwr -useb https://roze-lang.org/install.ps1 | iex
```

### Hello, World! (Java 60% + Go 40% Syntax)
```roze
record Point(x int, y int);

interface Measurable {
    func area() int;
}

class Box implements Measurable {
    w int;
    h int;
}

impl Measurable for Box {
    func area() int {
        return this.w * this.h;
    }
}

func main() {
    greeting := "Hello, Roze v2.0! 🌹";
    var status int = 200;
    println(greeting);

    p := new Point(3, 4);
    b := new Box(6, 7);
    println("Point: " + p.x + ", Box area: " + b.area());

    switch (status) {
        case 200 -> println("Status: OK (200)");
        case 404 -> println("Status: Not Found");
        default -> println("Status: Other");
    }
}
```

### Compile & Run
```bash
# Compile to a standalone native ELF/Mach-O/PE binary via Cranelift:
roze build main.roze --target native

# Or run via JVM bytecode:
roze run main.roze
```

### Build from Source (Autonomous - Zero Rust Required)
```bash
# Clone the repository:
git clone https://github.com/firoze/roze.git && cd roze

# Build the self-hosted compiler and verify 3-stage bootstrap fixpoint:
make

# Run the complete pure Roze test suite:
make test

# Install Roze to /usr/local/bin:
sudo make install
```

---

## 🌟 Key Language Features

- **Dual-Backend Versatility**:
  - `--target native`: Pure Cranelift backend producing standalone executables with zero JVM or runtime dependencies.
  - `--target jvm`: Direct translation to optimized JVM bytecode for enterprise interoperability.
  - `--target freestanding`: Bare-metal kernel mode with zero libc/OS dependencies, multiboot2 header, and VGA text buffer drivers.
- **Deterministic ARC Memory**: Thread-safe atomic reference counting (`atomic_rmw`) with zero garbage collection pauses.
- **Java 25 + Go Ergonomics**:
  - Java-style `record`, `class`, `interface`, `implements`, `extends`, `var`, `switch`/`case ... ->`/`default ->`, and required semicolons (`;`).
  - Go-style `:=` short declarations, `struct`, `func name(a int, b int) int`, LIFO `defer`, and `go` lightweight concurrency.
  - Sum types (`enum`), `Result<T, E>` / `Option<T>` with `?`, generics `<T>`, and first-class closures (`(x) => x * 2`).
- **Systems & Concurrency**:
  - Direct C-ABI FFI bindings (`extern "C"`).
  - Native OS threads (`thread_spawn`) and thread-safe MPMC channels (`channel_new`, `channel_send`, `channel_recv`).
  - Unsafe blocks (`unsafe { alloc(64); ... }`) for low-level memory operations.
- **Pure Self-Hosting**: The compiler is written in Roze and verified through 3-stage bootstrap fixpoint closure (`diff roze_stage2.c roze_stage3.c` is zero).

---

## 📦 Toolchain & Ecosystem

- **`roze`**: Compiler driver supporting native, JVM, and freestanding targets.
- **`roze-pkg`**: Package manager and dependency resolver supporting semver, lockfiles, and registry publishing.
- **`roze-lsp`**: Language Server Protocol engine with diagnostics, syntax checking, and code hover.
- **`roze-build`**: Incremental workspace build tool.
- **VS Code Extension**: Syntax highlighting, snippet library, and LSP integration ([Marketplace VSIX](ide/vscode/roze-language-1.0.0.vsix)).

---

## 📚 Documentation & Specifications

- [Language Reference Specification](docs/SPECIFICATION.md)
- [Formal EBNF Grammar](docs/GRAMMAR.md)
- [Installation Guide](docs/INSTALLATION.md)
- [Standard Library Reference](docs/STDLIB.md)
- [Production Cookbook](docs/COOKBOOK.md)
- [Self-Hosted Compiler Architecture](demos/self_hosted/README.md)
- [Changelog](CHANGELOG.md)

---

## 📜 License

Roze is open-source software licensed under the [MIT License](LICENSE).
