// compiler/src/imports.rs
//
// A minimal module system: resolves `import "...";` statements by
// tokenizing and parsing another file's source and pulling in its
// top-level functions. Intentionally simple:
//
// - One level deep -- an imported file's own `import` statements aren't
//   followed. (Nothing stops you writing them; they're just ignored,
//   same as any other statement type we don't specifically pull in.)
// - No namespacing/aliasing -- an imported `func greet(...)` becomes
//   just `greet` in your program, same as if you'd written it yourself.
// - A name your file already defines always wins over an imported one
//   of the same name, so you can freely shadow/override anything you
//   import instead of getting a duplicate-definition error.
//
// Known limitation: if an imported function has a *type* error (as
// opposed to a *syntax* error, which is caught and reported correctly
// against the module's own file -- see below), it will be reported using
// the top-level file's line numbers once merged in, which won't point at
// the right place. Fully fixing that means tracking a source file per
// statement all the way through the type checker and codegen, which is
// more than a "minimal" module system needs; every function in the
// bundled `core` module is verified to type-check cleanly, so this only
// bites you if you import your own, buggy, multi-file project -- a
// reasonable rough edge for a first version.
use crate::error::{AlreadyReported, RozeError};
use crate::lexer::tokenize;
use crate::parser::ast::*;
use crate::parser::parse;
use anyhow::Result;
use colored::*;
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};

/// Roze's bundled Core module (see stdlib/src/core.roze), embedded
/// directly into the `roze` binary at compile time so `import "core";`
/// always works, regardless of the current working directory or how
/// `roze` itself was installed.
const CORE_SOURCE: &str = include_str!("../../stdlib/src/core.roze");
const CORE_DISPLAY_NAME: &str = "core (built-in)";

const CONCURRENCY_SOURCE: &str = include_str!("../../stdlib/src/concurrency.roze");
const CONCURRENCY_DISPLAY_NAME: &str = "concurrency (built-in)";

const SYNC_SOURCE: &str = include_str!("../../stdlib/src/sync.roze");
const SYNC_DISPLAY_NAME: &str = "sync (built-in)";

const WEB_SOURCE: &str = include_str!("../../stdlib/src/web.roze");
const WEB_DISPLAY_NAME: &str = "web (built-in)";

const VGA_SOURCE: &str = include_str!("../../stdlib/src/vga.roze");
const VGA_DISPLAY_NAME: &str = "vga (built-in)";

const RAYLIB_SOURCE: &str = include_str!("../../stdlib/src/raylib.roze");
const RAYLIB_DISPLAY_NAME: &str = "raylib (built-in)";

const AI_SOURCE: &str = include_str!("../../stdlib/src/ai.roze");
const AI_DISPLAY_NAME: &str = "ai (built-in)";

const COLLECTIONS_SOURCE: &str = include_str!("../../stdlib/src/collections.roze");
const COLLECTIONS_DISPLAY_NAME: &str = "collections (built-in)";

const MEMORY_SOURCE: &str = include_str!("../../stdlib/src/memory.roze");
const MEMORY_DISPLAY_NAME: &str = "memory (built-in)";

const FREESTANDING_SOURCE: &str = include_str!("../../stdlib/src/freestanding.roze");
const FREESTANDING_DISPLAY_NAME: &str = "freestanding (built-in)";

const PAGING_SOURCE: &str = include_str!("../../stdlib/src/paging.roze");
const PAGING_DISPLAY_NAME: &str = "paging (built-in)";

const INTERRUPTS_SOURCE: &str = include_str!("../../stdlib/src/interrupts.roze");
const INTERRUPTS_DISPLAY_NAME: &str = "interrupts (built-in)";

const DRIVERS_SOURCE: &str = include_str!("../../stdlib/src/drivers.roze");
const DRIVERS_DISPLAY_NAME: &str = "drivers (built-in)";

const BINARY_SOURCE: &str = include_str!("../../stdlib/src/binary.roze");
const BINARY_DISPLAY_NAME: &str = "binary (built-in)";

const FORENSICS_SOURCE: &str = include_str!("../../stdlib/src/forensics.roze");
const FORENSICS_DISPLAY_NAME: &str = "forensics (built-in)";

const FFI_SOURCE: &str = include_str!("../../stdlib/src/ffi.roze");
const FFI_DISPLAY_NAME: &str = "ffi (built-in)";

const PTR_SOURCE: &str = include_str!("../../stdlib/src/ptr.roze");
const PTR_DISPLAY_NAME: &str = "ptr (built-in)";

const FS_SOURCE: &str = include_str!("../../stdlib/src/fs.roze");
const FS_DISPLAY_NAME: &str = "fs (built-in)";

const IO_SOURCE: &str = include_str!("../../stdlib/src/io.roze");
const IO_DISPLAY_NAME: &str = "io (built-in)";

const PROCESS_SOURCE: &str = include_str!("../../stdlib/src/process.roze");
const PROCESS_DISPLAY_NAME: &str = "process (built-in)";

const ENV_SOURCE: &str = include_str!("../../stdlib/src/env.roze");
const ENV_DISPLAY_NAME: &str = "env (built-in)";

const TIME_SOURCE: &str = include_str!("../../stdlib/src/time.roze");
const TIME_DISPLAY_NAME: &str = "time (built-in)";

const REGEX_SOURCE: &str = include_str!("../../stdlib/src/regex.roze");
const REGEX_DISPLAY_NAME: &str = "regex (built-in)";

const SERDE_SOURCE: &str = include_str!("../../stdlib/src/serde.roze");
const SERDE_DISPLAY_NAME: &str = "serde (built-in)";

const REFLECT_SOURCE: &str = include_str!("../../stdlib/src/reflect.roze");
const REFLECT_DISPLAY_NAME: &str = "reflect (built-in)";

const LIBC_SOURCE: &str = include_str!("../../stdlib/src/libc.roze");
const LIBC_DISPLAY_NAME: &str = "libc (built-in)";

const SQLITE_SOURCE: &str = include_str!("../../stdlib/src/sqlite.roze");
const SQLITE_DISPLAY_NAME: &str = "sqlite (built-in)";

const EMBEDDED_HAL_SOURCE: &str = include_str!("../../stdlib/src/embedded_hal.roze");
const EMBEDDED_HAL_DISPLAY_NAME: &str = "embedded_hal (built-in)";

const MATH_SOURCE: &str = include_str!("../../stdlib/src/math.roze");
const MATH_DISPLAY_NAME: &str = "math (built-in)";

const DATA_SOURCE: &str = include_str!("../../stdlib/src/data.roze");
const DATA_DISPLAY_NAME: &str = "data (built-in)";

const NIO_SOURCE: &str = include_str!("../../stdlib/src/nio.roze");
const NIO_DISPLAY_NAME: &str = "nio (built-in)";

const CONCURRENT_SOURCE: &str = include_str!("../../stdlib/src/concurrent.roze");
const CONCURRENT_DISPLAY_NAME: &str = "concurrent (built-in)";

const ROZEBOOT_CORE_SOURCE: &str = include_str!("../../stdlib/src/rozeboot_core.roze");
const ROZEBOOT_CORE_DISPLAY_NAME: &str = "rozeboot_core (built-in)";

const ROZEBOOT_AOP_SOURCE: &str = include_str!("../../stdlib/src/rozeboot_aop.roze");
const ROZEBOOT_AOP_DISPLAY_NAME: &str = "rozeboot_aop (built-in)";

const ROZEBOOT_CONFIG_SOURCE: &str = include_str!("../../stdlib/src/rozeboot_config.roze");
const ROZEBOOT_CONFIG_DISPLAY_NAME: &str = "rozeboot_config (built-in)";

const ROZEBOOT_OPENAPI_SOURCE: &str = include_str!("../../stdlib/src/rozeboot_openapi.roze");
const ROZEBOOT_OPENAPI_DISPLAY_NAME: &str = "rozeboot_openapi (built-in)";

const ROZEBOOT_REALTIME_SOURCE: &str = include_str!("../../stdlib/src/rozeboot_realtime.roze");
const ROZEBOOT_REALTIME_DISPLAY_NAME: &str = "rozeboot_realtime (built-in)";

const ROZEBOOT_WEB_SOURCE: &str = include_str!("../../stdlib/src/rozeboot_web.roze");
const ROZEBOOT_WEB_DISPLAY_NAME: &str = "rozeboot_web (built-in)";

const ROZEBOOT_SECURITY_SOURCE: &str = include_str!("../../stdlib/src/rozeboot_security.roze");
const ROZEBOOT_SECURITY_DISPLAY_NAME: &str = "rozeboot_security (built-in)";

const ROZEBOOT_ACTUATOR_SOURCE: &str = include_str!("../../stdlib/src/rozeboot_actuator.roze");
const ROZEBOOT_ACTUATOR_DISPLAY_NAME: &str = "rozeboot_actuator (built-in)";

const ROZEBOOT_BANKING_SOURCE: &str = include_str!("../../stdlib/src/rozeboot_banking.roze");
const ROZEBOOT_BANKING_DISPLAY_NAME: &str = "rozeboot_banking (built-in)";

const GAME_ECS_SOURCE: &str = include_str!("../../stdlib/src/game_ecs.roze");
const GAME_ECS_DISPLAY_NAME: &str = "game_ecs (built-in)";

const GAME_RENDER_SOURCE: &str = include_str!("../../stdlib/src/game_render.roze");
const GAME_RENDER_DISPLAY_NAME: &str = "game_render (built-in)";

const GAME_PHYSICS_SOURCE: &str = include_str!("../../stdlib/src/game_physics.roze");
const GAME_PHYSICS_DISPLAY_NAME: &str = "game_physics (built-in)";

const GAME_MILESTONE_SOURCE: &str = include_str!("../../stdlib/src/game_milestone.roze");
const GAME_MILESTONE_DISPLAY_NAME: &str = "game_milestone (built-in)";

const UI_CANVAS_SOURCE: &str = include_str!("../../stdlib/src/ui_canvas.roze");
const UI_CANVAS_DISPLAY_NAME: &str = "ui_canvas (built-in)";

const UI_WIDGETS_SOURCE: &str = include_str!("../../stdlib/src/ui_widgets.roze");
const UI_WIDGETS_DISPLAY_NAME: &str = "ui_widgets (built-in)";

const OS_KERNEL_SOURCE: &str = include_str!("../../stdlib/src/os_kernel.roze");
const OS_KERNEL_DISPLAY_NAME: &str = "os_kernel (built-in)";

const WASM_SOURCE: &str = include_str!("../../stdlib/src/wasm.roze");
const WASM_DISPLAY_NAME: &str = "wasm (built-in)";

const PKG_SOURCE: &str = include_str!("../../stdlib/src/pkg.roze");
const PKG_DISPLAY_NAME: &str = "pkg (built-in)";

const TITAN_RELEASE_SOURCE: &str = include_str!("../../stdlib/src/titan_release.roze");
const TITAN_RELEASE_DISPLAY_NAME: &str = "titan_release (built-in)";

const ORM_SOURCE: &str = include_str!("../../stdlib/src/orm.roze");
const ORM_DISPLAY_NAME: &str = "orm (built-in)";

const STORAGE_WAL_SOURCE: &str = include_str!("../../stdlib/src/storage_wal.roze");
const STORAGE_WAL_DISPLAY_NAME: &str = "storage_wal (built-in)";

const STORAGE_BUFFER_POOL_SOURCE: &str = include_str!("../../stdlib/src/storage_buffer_pool.roze");
const STORAGE_BUFFER_POOL_DISPLAY_NAME: &str = "storage_buffer_pool (built-in)";

const POLARS_DATA_SOURCE: &str = include_str!("../../packages/roze-data/src/lib.roze");
const POLARS_DATA_DISPLAY_NAME: &str = "roze-data (built-in)";

const WEBSEC_SOURCE: &str = include_str!("../../stdlib/src/websec.roze");
const WEBSEC_DISPLAY_NAME: &str = "websec (built-in)";

const SELFHOST_LEXER_SOURCE: &str = include_str!("../../stdlib/src/selfhost_lexer.roze");
const SELFHOST_LEXER_DISPLAY_NAME: &str = "selfhost_lexer (built-in)";

const SELFHOST_PARSER_SOURCE: &str = include_str!("../../stdlib/src/selfhost_parser.roze");
const SELFHOST_PARSER_DISPLAY_NAME: &str = "selfhost_parser (built-in)";

const SELFHOST_TYPECK_SOURCE: &str = include_str!("../../stdlib/src/selfhost_typeck.roze");
const SELFHOST_TYPECK_DISPLAY_NAME: &str = "selfhost_typeck (built-in)";

const SELFHOST_SSA_SOURCE: &str = include_str!("../../stdlib/src/selfhost_ssa.roze");
const SELFHOST_SSA_DISPLAY_NAME: &str = "selfhost_ssa (built-in)";

const SELFHOST_CODEGEN_SOURCE: &str = include_str!("../../stdlib/src/selfhost_codegen.roze");
const SELFHOST_CODEGEN_DISPLAY_NAME: &str = "selfhost_codegen (built-in)";

const SELFHOST_BOOTSTRAP_SOURCE: &str = include_str!("../../stdlib/src/selfhost_bootstrap.roze");
const SELFHOST_BOOTSTRAP_DISPLAY_NAME: &str = "selfhost_bootstrap (built-in)";

fn statement_defined_name(stmt: &Statement) -> Option<String> {
    match stmt {
        Statement::Function { name, .. } | Statement::ExternFunction { name, .. } | Statement::ClassDecl { name, .. } => Some(name.clone()),
        Statement::Annotated { statement, .. } => statement_defined_name(statement),
        _ => None,
    }
}

/// Walks `program`'s top-level statements, replacing every `Import` with
/// the functions it pulls in. `base_dir` is the directory of the file
/// being compiled, used to resolve relative import paths.
pub fn resolve_imports(program: Program, base_dir: &Path) -> Result<Program> {
    let mut defined_names: HashSet<String> = program.statements.iter()
        .filter_map(statement_defined_name)
        .collect();

    let mut visited_paths: HashSet<String> = HashSet::new();
    let mut imported_functions: Vec<Statement> = Vec::new();
    let mut rest: Vec<Statement> = Vec::new();

    let mut queue: VecDeque<(Statement, PathBuf)> = VecDeque::new();
    for stmt in program.statements {
        match stmt {
            Statement::Import { .. } => queue.push_back((stmt, base_dir.to_path_buf())),
            other => rest.push(other),
        }
    }

    while let Some((stmt, current_base_dir)) = queue.pop_front() {
        if let Statement::Import { path, location } = stmt {
            if visited_paths.contains(&path) {
                continue;
            }
            visited_paths.insert(path.clone());

            let (source, display_name) = load_module_source(&path, &current_base_dir, &location)?;

            let tokens = tokenize(&source);
            let module_program = match parse(tokens) {
                Ok(p) => p,
                Err(e) => {
                    // Report this against the *module's* own file and
                    // source, not the file that imported it -- the
                    // line numbers only make sense there.
                    if let Some(roze_err) = e.downcast_ref::<RozeError>() {
                        eprintln!("{}", roze_err.report(&display_name, &source));
                    } else {
                        eprintln!("{} {}", "❌ Error:".bright_red().bold(), e);
                    }
                    return Err(AlreadyReported.into());
                }
            };

            let next_base_dir = if display_name.contains("(built-in)") {
                current_base_dir.clone()
            } else {
                Path::new(&display_name).parent().unwrap_or(&current_base_dir).to_path_buf()
            };

            for module_stmt in module_program.statements {
                match module_stmt {
                    Statement::Import { .. } => {
                        queue.push_back((module_stmt, next_base_dir.clone()));
                    }
                    stmt if statement_defined_name(&stmt).is_some() => {
                        let name = statement_defined_name(&stmt).unwrap();
                        if defined_names.contains(&name) {
                            // Either the importing file itself, or an
                            // earlier import, already provided this name
                            // -- that one wins, so skip this one rather
                            // than emitting a duplicate Java method/class.
                            continue;
                        }
                        defined_names.insert(name);
                        imported_functions.push(stmt);
                    }
                    other => {
                        imported_functions.push(other);
                    }
                }
            }
        }
    }

    let mut statements = imported_functions;
    statements.extend(rest);
    Ok(Program { statements })
}

/// Attempts to locate and load a modular bsr package (e.g. rozeboot, roze-orm, roze-net, roze-crypto)
/// from the workspace `packages/` directory, project `libs/` directory, cache, or environment.
pub fn resolve_modular_package(path: &str, base_dir: &Path) -> Option<(String, String)> {
    let pkg_subpath = match path {
        "rozeboot.core" | "rozeboot::core" | "roze::boot::core" | "roze.boot.core" | "rozeboot_core" | "rozeboot-core" | "ioc.core" | "spring.core" => {
            Some("rozeboot/src/core.roze".to_string())
        }
        "rozeboot.aop" | "rozeboot::aop" | "roze::boot::aop" | "roze.boot.aop" | "rozeboot_aop" | "rozeboot-aop" | "aop" | "spring.aop" => {
            Some("rozeboot/src/aop.roze".to_string())
        }
        "rozeboot.config" | "rozeboot::config" | "roze::boot::config" | "roze.boot.config" | "rozeboot_config" | "rozeboot-config" | "config" => {
            Some("rozeboot/src/config.roze".to_string())
        }
        "rozeboot.openapi" | "rozeboot::openapi" | "roze::boot::openapi" | "roze.boot.openapi" | "rozeboot_openapi" | "rozeboot-openapi" | "redoc" => {
            Some("rozeboot/src/openapi.roze".to_string())
        }
        "rozeboot.realtime" | "rozeboot::realtime" | "roze::boot::realtime" | "roze.boot.realtime" | "rozeboot_realtime" | "rozeboot-realtime" | "realtime" | "sse" | "websocket" => {
            Some("rozeboot/src/realtime.roze".to_string())
        }
        "rozeboot.web" | "rozeboot::web" | "roze::boot::web" | "roze.boot.web" | "rozeboot_web" | "rozeboot-web" | "reactive_web" => {
            Some("rozeboot/src/web.roze".to_string())
        }
        "rozeboot.security" | "rozeboot::security" | "roze::boot::security" | "roze.boot.security" | "rozeboot_security" | "rozeboot-security" | "spring.security" => {
            Some("rozeboot/src/security.roze".to_string())
        }
        "rozeboot.actuator" | "rozeboot::actuator" | "roze::boot::actuator" | "roze.boot.actuator" | "rozeboot_actuator" | "rozeboot-actuator" | "actuator" | "micrometer" | "otel" | "opentelemetry" | "prometheus" => {
            Some("rozeboot/src/actuator.roze".to_string())
        }
        "rozeboot.banking" | "rozeboot::banking" | "roze::boot::banking" | "roze.boot.banking" | "rozeboot_banking" | "rozeboot-banking" | "banking" | "enterprise_banking" => {
            Some("rozeboot/src/banking.roze".to_string())
        }
        "rozeboot" | "rozeboot2" | "roze::boot" | "roze-boot" | "roze_boot" | "ioc" | "annotations" => {
            Some("rozeboot/src/lib.roze".to_string())
        }
        "enterprise_web" | "roze::web" | "http" | "http2" | "http3" | "quic" | "h2" | "h3" => {
            Some("rozeboot/src/enterprise_web.roze".to_string())
        }
        "cloud_security" | "security" | "roze::security" | "oauth2" | "jwt" | "metrics" | "telemetry" | "openapi" | "swagger" => {
            Some("rozeboot/src/cloud_security.roze".to_string())
        }
        "orm" | "roze::orm" | "roze.orm" | "roze-orm" | "roze_orm" | "sql_orm" | "jpa" | "diesel" | "seaorm" => {
            Some("roze-orm/src/lib.roze".to_string())
        }
        "raw_net" | "net" | "packet" | "pcap" | "roze::net::raw" | "packet_crafting" | "protocol" | "dissector" | "dns" | "dhcp"
        | "scanner" | "port_scanner" | "net_scan" | "roze::net::scanner" | "roze-net" | "roze_net"
        | "roze.sec.raw" | "roze::sec::raw" | "roze-sec::raw" | "roze_sec_raw" | "sec.raw" | "sec::raw" | "sec_raw"
        | "roze.sec.packet" | "roze::sec::packet" | "roze-sec::packet" | "roze_sec_packet" | "sec.packet" | "sec::packet" | "sec_packet" | "scapy" | "stacking"
        | "roze.sec.scan" | "roze::sec::scan" | "roze-sec::scan" | "roze_sec_scan" | "sec.scan" | "sec::scan" | "sec_scan"
        | "roze.sec" | "roze::sec" | "sec" | "security_sec" => {
            Some("roze-net/src/lib.roze".to_string())
        }
        "crypto" | "roze::crypto" | "roze-crypto" | "roze_crypto" | "tls" | "sha" | "aes" | "chacha" | "rsa" => {
            Some("roze-crypto/src/lib.roze".to_string())
        }
        "torch" | "roze::torch" | "roze-torch" | "roze_torch" | "tensors" | "autograd" | "neural" | "ai_torch"
        | "torch::nn" | "roze::torch::nn" | "roze-torch::nn" | "roze_torch::nn" | "nn" | "torch_nn"
        | "torch::optim" | "roze::torch::optim" | "roze-torch::optim" | "roze_torch::optim" | "optim" | "torch_optim"
        | "torch::llm" | "roze::torch::llm" | "roze-torch::llm" | "roze_torch::llm" | "llm" | "torch_llm" | "gguf" | "safetensors"
        | "torch::cuda" | "roze::torch::cuda" | "roze-torch::cuda" | "roze_torch::cuda" | "cuda" | "torch_cuda"
        | "torch::blas" | "roze::torch::blas" | "roze-torch::blas" | "roze_torch::blas" | "blas" | "torch_blas" | "openblas"
        | "torch::simd" | "roze::torch::simd" | "roze-torch::simd" | "roze_torch::simd" | "simd_accel" | "torch_simd"
        | "torch::accel" | "roze::torch::accel" | "roze-torch::accel" | "roze_torch::accel" | "accel"
        | "torch::models" | "roze::torch::models" | "roze-torch::models" | "models" | "torch_models"
        | "torch::vision" | "roze::torch::vision" | "roze-torch::vision" | "torchvision" | "vision"
        | "torch::deploy" | "roze::torch::deploy" | "roze-torch::deploy" | "onnx" => {
            Some("roze-torch/src/lib.roze".to_string())
        }
        "roze-game.ecs" | "roze-game::ecs" | "roze::game::ecs" | "roze.game.ecs" | "game.ecs" | "game::ecs" | "roze_game_ecs" | "game_ecs" | "ecs" | "bevy" | "bevy_ecs" => {
            Some("roze-game/src/ecs.roze".to_string())
        }
        "roze-game.render" | "roze-game::render" | "roze::game::render" | "roze.game.render" | "game.render" | "game::render" | "roze_game_render" | "game_render" | "render" | "graphics" => {
            Some("roze-game/src/render.roze".to_string())
        }
        "roze-game.physics" | "roze-game::physics" | "roze::game::physics" | "roze.game.physics" | "game.physics" | "game::physics" | "roze_game_physics" | "game_physics" | "physics" | "physx" | "box2d" => {
            Some("roze-game/src/physics.roze".to_string())
        }
        "roze-game.milestone" | "roze-game::milestone" | "roze::game::milestone" | "roze.game.milestone" | "game.milestone" | "game::milestone" | "roze_game_milestone" | "game_milestone" | "m11" | "m11.gate" | "milestone_m11" => {
            Some("roze-game/src/milestone.roze".to_string())
        }
        "game" | "roze::game" | "roze-game" | "roze_game" | "raylib_game" | "gamedev" | "engine" => {
            Some("roze-game/src/lib.roze".to_string())
        }
        "ui" | "roze::ui" | "roze-ui" | "roze_ui" | "gui" | "desktop_ui" => {
            Some("roze-ui/src/lib.roze".to_string())
        }
        "roze-ui.canvas" | "roze-ui::canvas" | "roze::ui::canvas" | "roze.ui.canvas" | "ui.canvas" | "ui::canvas" | "roze_ui_canvas" | "ui_canvas" | "canvas" | "skia" => {
            Some("roze-ui/src/canvas.roze".to_string())
        }
        "roze-ui.widgets" | "roze-ui::widgets" | "roze::ui::widgets" | "roze.ui.widgets" | "ui.widgets" | "ui::widgets" | "roze_ui_widgets" | "ui_widgets" | "widgets" | "javafx" | "qt" => {
            Some("roze-ui/src/widgets.roze".to_string())
        }
        "roze-os.kernel" | "roze-os::kernel" | "roze::os::kernel" | "roze.os.kernel" | "os.kernel" | "os::kernel" | "roze_os_kernel" | "os_kernel" => {
            Some("roze-os/src/kernel.roze".to_string())
        }
        "roze-os" | "roze-os::lib" | "roze::os" | "roze.os" | "roze_os" | "rozeos" => {
            Some("roze-os/src/lib.roze".to_string())
        }
        "roze-embedded.hal" | "roze-embedded::hal" | "roze::embedded::hal" | "roze.embedded.hal" | "embedded.hal" | "embedded::hal" | "roze_embedded_hal" | "embedded_hal" | "hal" | "embedded-hal" => {
            Some("roze-embedded/src/hal.roze".to_string())
        }
        "roze-embedded" | "roze-embedded::lib" | "roze::embedded" | "roze.embedded" | "roze_embedded" => {
            Some("roze-embedded/src/lib.roze".to_string())
        }
        "roze-wasm.core" | "roze-wasm::core" | "roze::wasm::core" | "roze.wasm.core" | "wasm.core" | "wasm::core" | "roze_wasm_core" | "wasm_core" => {
            Some("roze-wasm/src/core.roze".to_string())
        }
        "roze-wasm" | "roze-wasm::lib" | "roze::wasm" | "roze.wasm" | "roze_wasm" => {
            Some("roze-wasm/src/lib.roze".to_string())
        }
        "roze-pkg.core" | "roze-pkg::core" | "roze::pkg::core" | "roze.pkg.core" | "pkg.core" | "pkg::core" | "roze_pkg_core" | "pkg_core"
        | "bsr.core" | "bsr::core" | "roze-bsr.core" | "roze-bsr::core" => {
            Some("roze-pkg/src/core.roze".to_string())
        }
        "roze-pkg" | "roze-pkg::lib" | "roze::pkg" | "roze.pkg" | "roze_pkg" | "bsr" | "roze-bsr" | "roze::bsr" => {
            Some("roze-pkg/src/lib.roze".to_string())
        }
        "roze-release.core" | "roze-release::core" | "roze::release::core" | "roze.release.core" | "titan.core" | "titan::core"
        | "roze_release_core" | "titan_release" | "titan_release_core" | "m12.gate" | "milestone_m12" => {
            Some("roze-release/src/core.roze".to_string())
        }
        "roze-release" | "roze-release::lib" | "roze::release" | "roze.release" | "roze_release" | "titan" | "roze-titan" | "roze::titan" | "release" => {
            Some("roze-release/src/lib.roze".to_string())
        }
        "roze-storage.wal" | "roze-storage::wal" | "roze::storage::wal" | "roze.storage.wal" | "storage.wal" | "storage::wal" | "roze_storage_wal" | "storage_wal" | "wal" => {
            Some("roze-storage/src/wal.roze".to_string())
        }
        "roze-storage.buffer_pool" | "roze-storage::buffer_pool" | "roze::storage::buffer_pool" | "roze.storage.buffer_pool"
        | "storage.buffer_pool" | "storage::buffer_pool" | "roze_storage_buffer_pool" | "storage_buffer_pool" | "buffer_pool" | "lru_k" => {
            Some("roze-storage/src/buffer_pool.roze".to_string())
        }
        "roze-storage" | "roze-storage::lib" | "roze::storage" | "roze.storage" | "roze_storage" | "storage" => {
            Some("roze-storage/src/lib.roze".to_string())
        }
        "roze-data" | "roze-data::lib" | "roze_data"
        | "polars" | "roze-polars" | "roze::polars" | "roze_polars"
        | "arrow" | "roze::arrow" | "roze-arrow" | "dataframe" | "parquet" => {
            Some("roze-data/src/lib.roze".to_string())
        }
        _ => None,
    };

    let subpaths = match pkg_subpath {
        Some(sp) => vec![
            sp.clone(),
            sp.replace("src/lib.roze", "lib.roze"),
        ],
        None => {
            let sanitized = path.replace("::", "_").replace('-', "_");
            let mut list = Vec::new();
            list.push(format!("{}/src/lib.roze", path));
            list.push(format!("{}/lib.roze", path));
            if sanitized != path {
                list.push(format!("{}/src/lib.roze", sanitized));
                list.push(format!("{}/lib.roze", sanitized));
            }
            list
        }
    };

    for subpath in &subpaths {
        let mut candidates = Vec::new();

        // 1. Direct relative check
        candidates.push(base_dir.join("libs").join(subpath));
        candidates.push(base_dir.join("packages").join(subpath));
        candidates.push(base_dir.join(subpath));

        // 2. Ascending parent directories
        let mut curr = Some(base_dir);
        let mut depth = 0;
        while let Some(dir) = curr {
            if depth > 5 {
                break;
            }
            candidates.push(dir.join("libs").join(subpath));
            candidates.push(dir.join("packages").join(subpath));
            curr = dir.parent();
            depth += 1;
        }

        // 3. Workspace repository root via CARGO_MANIFEST_DIR
        if let Some(parent) = Path::new(env!("CARGO_MANIFEST_DIR")).parent() {
            candidates.push(parent.join("packages").join(subpath));
        }

        // 4. Environment variable ROZE_PACKAGES_DIR / BSR_PACKAGES_DIR
        if let Ok(dir) = std::env::var("ROZE_PACKAGES_DIR").or_else(|_| std::env::var("BSR_PACKAGES_DIR")) {
            candidates.push(PathBuf::from(dir).join(subpath));
        }

        // 5. Relative to executable
        if let Ok(exe) = std::env::current_exe() {
            if let Some(exe_dir) = exe.parent() {
                if let Some(root) = exe_dir.parent() {
                    candidates.push(root.join("packages").join(subpath));
                    candidates.push(root.join("share").join("roze").join("packages").join(subpath));
                }
            }
        }

        // 6. User package cache (~/.bsr/cache/packages/...)
        if let Ok(home) = std::env::var("HOME") {
            candidates.push(PathBuf::from(home).join(".bsr").join("cache").join("packages").join(subpath));
        }

        // 7. Fallback to stdlib directory on disk if present
        if let Some(parent) = Path::new(env!("CARGO_MANIFEST_DIR")).parent() {
            let stdlib_file = match path {
                "enterprise_web" => Some("enterprise_web.roze"),
                "cloud_security" => Some("cloud_security.roze"),
                "rozeboot" => Some("rozeboot.roze"),
                "rozeboot_aop" | "aop" => Some("rozeboot_aop.roze"),
                "rozeboot_config" | "config" => Some("rozeboot_config.roze"),
                "rozeboot_openapi" | "openapi" | "swagger" => Some("rozeboot_openapi.roze"),
                "rozeboot_realtime" | "realtime" | "sse" | "websocket" => Some("rozeboot_realtime.roze"),
                "rozeboot_actuator" => Some("rozeboot_actuator.roze"),
                "rozeboot_banking" => Some("rozeboot_banking.roze"),
                "game_ecs" => Some("game_ecs.roze"),
                "game_render" => Some("game_render.roze"),
                "game_physics" => Some("game_physics.roze"),
                "game_milestone" => Some("game_milestone.roze"),
                "ui_canvas" => Some("ui_canvas.roze"),
                "ui_widgets" => Some("ui_widgets.roze"),
                "os_kernel" => Some("os_kernel.roze"),
                "embedded_hal" => Some("embedded_hal.roze"),
                "wasm" => Some("wasm.roze"),
                "pkg" | "bsr" => Some("pkg.roze"),
                "titan_release" | "roze-release" | "titan" => Some("titan_release.roze"),
                "orm" => Some("orm.roze"),
                "raw_net" => Some("raw_net.roze"),
                "crypto" => Some("crypto.roze"),
                "storage_wal" | "wal" | "storage" => Some("storage_wal.roze"),
                "storage_buffer_pool" | "buffer_pool" | "lru_k" => Some("storage_buffer_pool.roze"),
                "selfhost_lexer" | "rustc_lexer" => Some("selfhost_lexer.roze"),
                "selfhost_parser" | "rustc_parse" => Some("selfhost_parser.roze"),
                "selfhost_typeck" | "rustc_typeck" => Some("selfhost_typeck.roze"),
                "selfhost_ssa" | "roze_ir" => Some("selfhost_ssa.roze"),
                "selfhost_codegen" | "roze_codegen" => Some("selfhost_codegen.roze"),
                "selfhost_bootstrap" | "roze_bootstrap" => Some("selfhost_bootstrap.roze"),
                _ => None,
            };
            if let Some(sf) = stdlib_file {
                candidates.push(parent.join("stdlib").join("src").join(sf));
            }
        }

        for candidate in candidates {
            if candidate.exists() && candidate.is_file() {
                if let Ok(source) = std::fs::read_to_string(&candidate) {
                    return Some((source, candidate.display().to_string()));
                }
            }
        }
    }

    None
}

/// Resolves an import path to its source text and a human-readable name
/// for error reporting. `"core"` is special-cased to the bundled
/// standard library; anything else is a filesystem path relative to the
/// importing file's own directory (`.roze` is appended if not already
/// present).
fn load_module_source(path: &str, base_dir: &Path, location: &Location) -> Result<(String, String)> {
    // 1. First, check modular bsr packages (rozeboot, roze-orm, roze-net, roze-crypto)
    if let Some((source, display_name)) = resolve_modular_package(path, base_dir) {
        return Ok((source, display_name));
    }

    if path == "core" {
        return Ok((CORE_SOURCE.to_string(), CORE_DISPLAY_NAME.to_string()));
    }
    if path == "concurrency" {
        return Ok((CONCURRENCY_SOURCE.to_string(), CONCURRENCY_DISPLAY_NAME.to_string()));
    }
    if path == "sync" {
        return Ok((SYNC_SOURCE.to_string(), SYNC_DISPLAY_NAME.to_string()));
    }
    if path == "web" {
        return Ok((WEB_SOURCE.to_string(), WEB_DISPLAY_NAME.to_string()));
    }
    if path == "vga" {
        return Ok((VGA_SOURCE.to_string(), VGA_DISPLAY_NAME.to_string()));
    }
    if path == "raylib" || path == "std::raylib" || path == "roze::raylib" || path == "game::raylib" {
        return Ok((RAYLIB_SOURCE.to_string(), RAYLIB_DISPLAY_NAME.to_string()));
    }
    if path == "ai" {
        return Ok((AI_SOURCE.to_string(), AI_DISPLAY_NAME.to_string()));
    }
    if path == "collections" || path == "std::collections" || path == "roze::collections" || path == "roze.collections" || path == "util" || path == "roze::util" || path == "roze.util" {
        return Ok((COLLECTIONS_SOURCE.to_string(), COLLECTIONS_DISPLAY_NAME.to_string()));
    }
    if path == "memory" {
        return Ok((MEMORY_SOURCE.to_string(), MEMORY_DISPLAY_NAME.to_string()));
    }
    if path == "freestanding" {
        return Ok((FREESTANDING_SOURCE.to_string(), FREESTANDING_DISPLAY_NAME.to_string()));
    }
    if path == "paging" || path == "vmm" {
        return Ok((PAGING_SOURCE.to_string(), PAGING_DISPLAY_NAME.to_string()));
    }
    if path == "interrupts" || path == "idt" || path == "gdt" || path == "apic" || path == "pic" {
        return Ok((INTERRUPTS_SOURCE.to_string(), INTERRUPTS_DISPLAY_NAME.to_string()));
    }
    if path == "drivers" || path == "uart" || path == "keyboard" || path == "mouse" || path == "ps2" || path == "timer" || path == "pit" || path == "hpet" || path == "gop" || path == "framebuffer" {
        return Ok((DRIVERS_SOURCE.to_string(), DRIVERS_DISPLAY_NAME.to_string()));
    }
    if path == "roze-wasm" || path == "roze-wasm.core" || path == "roze-wasm::core" || path == "roze::wasm" || path == "roze::wasm::core"
        || path == "roze.wasm" || path == "roze.wasm.core" || path == "wasm.core" || path == "wasm::core" || path == "roze_wasm" || path == "roze_wasm_core" || path == "wasm_core" || path == "wasm" {
        return Ok((WASM_SOURCE.to_string(), WASM_DISPLAY_NAME.to_string()));
    }
    if path == "roze-pkg" || path == "roze-pkg.core" || path == "roze-pkg::core" || path == "roze::pkg" || path == "roze::pkg::core"
        || path == "roze.pkg" || path == "roze.pkg.core" || path == "pkg.core" || path == "pkg::core" || path == "roze_pkg" || path == "roze_pkg_core" || path == "pkg_core" || path == "pkg"
        || path == "bsr" || path == "bsr.core" || path == "bsr::core" || path == "roze-bsr" || path == "roze::bsr" {
        return Ok((PKG_SOURCE.to_string(), PKG_DISPLAY_NAME.to_string()));
    }
    if path == "roze-release" || path == "roze-release.core" || path == "roze-release::core" || path == "roze::release" || path == "roze::release::core"
        || path == "roze.release" || path == "roze.release.core" || path == "titan" || path == "roze-titan" || path == "roze::titan" || path == "titan_release"
        || path == "release" || path == "m12.gate" || path == "milestone_m12" || path == "roze_release" {
        return Ok((TITAN_RELEASE_SOURCE.to_string(), TITAN_RELEASE_DISPLAY_NAME.to_string()));
    }
    if path == "binary" || path == "roze::binary" || path == "disasm" || path == "roze::disasm" || path == "elf" || path == "pe" || path == "macho"
        || path == "roze.sec.disasm" || path == "roze::sec::disasm" || path == "roze-sec::disasm" || path == "roze_sec_disasm" || path == "sec.disasm" || path == "sec::disasm" || path == "sec_disasm" || path == "riscv" {
        return Ok((BINARY_SOURCE.to_string(), BINARY_DISPLAY_NAME.to_string()));
    }
    if path == "forensics" || path == "roze::forensics" || path == "mem_forensics" || path == "memory_forensics" || path == "rop"
        || path == "roze.sec.forensics" || path == "roze::sec::forensics" || path == "roze-sec::forensics" || path == "roze_sec_forensics" || path == "sec.forensics" || path == "sec::forensics" || path == "sec_forensics" {
        return Ok((FORENSICS_SOURCE.to_string(), FORENSICS_DISPLAY_NAME.to_string()));
    }
    if path == "ffi" || path == "roze::ffi" || path == "c_ffi" || path == "cabi" || path == "panama" || path == "dl" {
        return Ok((FFI_SOURCE.to_string(), FFI_DISPLAY_NAME.to_string()));
    }
    if path == "ptr" || path == "roze::ptr" || path == "core::ffi" || path == "ffi::ptr" || path == "std::ptr" || path == "memory_layout" {
        return Ok((PTR_SOURCE.to_string(), PTR_DISPLAY_NAME.to_string()));
    }
    if path == "fs" || path == "std::fs" || path == "roze::fs" || path == "filesystem" || path == "path" || path == "std::path" {
        return Ok((FS_SOURCE.to_string(), FS_DISPLAY_NAME.to_string()));
    }
    if path == "io" || path == "std::io" || path == "roze::io" {
        return Ok((IO_SOURCE.to_string(), IO_DISPLAY_NAME.to_string()));
    }
    if path == "process" || path == "std::process" || path == "roze::process" {
        return Ok((PROCESS_SOURCE.to_string(), PROCESS_DISPLAY_NAME.to_string()));
    }
    if path == "env" || path == "std::env" || path == "roze::env" || path == "os" || path == "std::os" {
        return Ok((ENV_SOURCE.to_string(), ENV_DISPLAY_NAME.to_string()));
    }
    if path == "time" || path == "std::time" || path == "roze::time" || path == "roze.time" || path == "clock" || path == "instant" || path == "duration" {
        return Ok((TIME_SOURCE.to_string(), TIME_DISPLAY_NAME.to_string()));
    }
    if path == "regex" || path == "std::regex" || path == "roze::regex" || path == "text::regex" || path == "re" {
        return Ok((REGEX_SOURCE.to_string(), REGEX_DISPLAY_NAME.to_string()));
    }
    if path == "serde" || path == "std::serde" || path == "roze::serde" || path == "serialization" || path == "json" || path == "toml" || path == "yaml" {
        return Ok((SERDE_SOURCE.to_string(), SERDE_DISPLAY_NAME.to_string()));
    }
    if path == "reflect" || path == "std::reflect" || path == "roze::reflect" || path == "introspection" {
        return Ok((REFLECT_SOURCE.to_string(), REFLECT_DISPLAY_NAME.to_string()));
    }
    if path == "sqlite" || path == "sqlite3" || path == "std::sqlite" || path == "roze::sqlite" || path == "db::sqlite" {
        return Ok((SQLITE_SOURCE.to_string(), SQLITE_DISPLAY_NAME.to_string()));
    }
    if path == "libc" || path == "posix" || path == "std::libc" || path == "std::posix" || path == "roze::libc" {
        return Ok((LIBC_SOURCE.to_string(), LIBC_DISPLAY_NAME.to_string()));
    }
    if path == "embedded_hal" || path == "embedded-hal" || path == "embedded" || path == "hal" || path == "roze::embedded_hal"
        || path == "roze-embedded" || path == "roze-embedded.hal" || path == "roze-embedded::hal" || path == "roze::embedded" || path == "roze::embedded::hal"
        || path == "roze.embedded" || path == "roze.embedded.hal" || path == "embedded.hal" || path == "embedded::hal" || path == "roze_embedded" || path == "roze_embedded_hal" {
        return Ok((EMBEDDED_HAL_SOURCE.to_string(), EMBEDDED_HAL_DISPLAY_NAME.to_string()));
    }
    if path == "math" || path == "std::math" || path == "roze::math" || path == "roze.math" || path == "bigint" || path == "bigdecimal" {
        return Ok((MATH_SOURCE.to_string(), MATH_DISPLAY_NAME.to_string()));
    }
    if path == "data" || path == "std::data" || path == "roze::data" || path == "roze.data"
        || path == "itertools" || path == "roze.itertools" || path == "roze::itertools"
        || path == "functools" || path == "roze.functools" || path == "roze::functools"
        || path == "statistics" || path == "roze.statistics" || path == "roze::statistics" || path == "stats"
        || path == "pathlib" || path == "roze.pathlib" || path == "roze::pathlib"
        || path == "csv" || path == "roze.csv" || path == "roze::csv"
        || path == "argparse" || path == "roze.argparse" || path == "roze::argparse" {
        return Ok((DATA_SOURCE.to_string(), DATA_DISPLAY_NAME.to_string()));
    }
    if path == "nio" || path == "std::nio" || path == "roze::nio" || path == "roze.nio"
        || path == "bytebuffer" || path == "roze.bytebuffer" || path == "roze::bytebuffer"
        || path == "channels" || path == "roze.channels" || path == "roze::channels"
        || path == "mio" || path == "roze.mio" || path == "roze::mio" {
        return Ok((NIO_SOURCE.to_string(), NIO_DISPLAY_NAME.to_string()));
    }
    if path == "concurrent" || path == "std::concurrent" || path == "roze::concurrent" || path == "roze.concurrent"
        || path == "futures" || path == "roze.futures" || path == "roze::futures"
        || path == "forkjoin" || path == "roze.forkjoin" || path == "roze::forkjoin"
        || path == "crossbeam" || path == "roze.crossbeam" || path == "roze::crossbeam" {
        return Ok((CONCURRENT_SOURCE.to_string(), CONCURRENT_DISPLAY_NAME.to_string()));
    }
    if path == "rozeboot.core" || path == "rozeboot::core" || path == "roze::boot::core" || path == "roze.boot.core"
        || path == "rozeboot_core" || path == "rozeboot-core" || path == "ioc.core" || path == "spring.core" {
        return Ok((ROZEBOOT_CORE_SOURCE.to_string(), ROZEBOOT_CORE_DISPLAY_NAME.to_string()));
    }
    if path == "rozeboot.aop" || path == "rozeboot::aop" || path == "roze::boot::aop" || path == "roze.boot.aop"
        || path == "rozeboot_aop" || path == "rozeboot-aop" || path == "aop" || path == "spring.aop" {
        return Ok((ROZEBOOT_AOP_SOURCE.to_string(), ROZEBOOT_AOP_DISPLAY_NAME.to_string()));
    }
    if path == "rozeboot.config" || path == "rozeboot::config" || path == "roze::boot::config" || path == "roze.boot.config"
        || path == "rozeboot_config" || path == "rozeboot-config" || path == "config" {
        return Ok((ROZEBOOT_CONFIG_SOURCE.to_string(), ROZEBOOT_CONFIG_DISPLAY_NAME.to_string()));
    }
    if path == "rozeboot.openapi" || path == "rozeboot::openapi" || path == "roze::boot::openapi" || path == "roze.boot.openapi"
        || path == "rozeboot_openapi" || path == "rozeboot-openapi" || path == "openapi" || path == "swagger" {
        return Ok((ROZEBOOT_OPENAPI_SOURCE.to_string(), ROZEBOOT_OPENAPI_DISPLAY_NAME.to_string()));
    }
    if path == "rozeboot.realtime" || path == "rozeboot::realtime" || path == "roze::boot::realtime" || path == "roze.boot.realtime"
        || path == "rozeboot_realtime" || path == "rozeboot-realtime" || path == "realtime" || path == "sse" || path == "websocket" {
        return Ok((ROZEBOOT_REALTIME_SOURCE.to_string(), ROZEBOOT_REALTIME_DISPLAY_NAME.to_string()));
    }
    if path == "rozeboot.web" || path == "rozeboot::web" || path == "roze::boot::web" || path == "roze.boot.web"
        || path == "rozeboot_web" || path == "rozeboot-web" || path == "reactive_web" {
        return Ok((ROZEBOOT_WEB_SOURCE.to_string(), ROZEBOOT_WEB_DISPLAY_NAME.to_string()));
    }
    if path == "rozeboot.security" || path == "rozeboot::security" || path == "roze::boot::security" || path == "roze.boot.security"
        || path == "rozeboot_security" || path == "rozeboot-security" || path == "spring.security" {
        return Ok((ROZEBOOT_SECURITY_SOURCE.to_string(), ROZEBOOT_SECURITY_DISPLAY_NAME.to_string()));
    }
    if path == "rozeboot.actuator" || path == "rozeboot::actuator" || path == "roze::boot::actuator" || path == "roze.boot.actuator"
        || path == "rozeboot_actuator" || path == "rozeboot-actuator" || path == "actuator" || path == "micrometer" || path == "otel" || path == "opentelemetry" || path == "prometheus" {
        return Ok((ROZEBOOT_ACTUATOR_SOURCE.to_string(), ROZEBOOT_ACTUATOR_DISPLAY_NAME.to_string()));
    }
    if path == "rozeboot.banking" || path == "rozeboot::banking" || path == "roze::boot::banking" || path == "roze.boot.banking"
        || path == "rozeboot_banking" || path == "rozeboot-banking" || path == "banking" || path == "enterprise_banking" {
        return Ok((ROZEBOOT_BANKING_SOURCE.to_string(), ROZEBOOT_BANKING_DISPLAY_NAME.to_string()));
    }
    if path == "roze-game.ecs" || path == "roze-game::ecs" || path == "roze::game::ecs" || path == "roze.game.ecs"
        || path == "game.ecs" || path == "game::ecs" || path == "roze_game_ecs" || path == "game_ecs" || path == "ecs" || path == "bevy" || path == "bevy_ecs" {
        return Ok((GAME_ECS_SOURCE.to_string(), GAME_ECS_DISPLAY_NAME.to_string()));
    }
    if path == "roze-game.render" || path == "roze-game::render" || path == "roze::game::render" || path == "roze.game.render"
        || path == "game.render" || path == "game::render" || path == "roze_game_render" || path == "game_render" || path == "render" || path == "graphics" {
        return Ok((GAME_RENDER_SOURCE.to_string(), GAME_RENDER_DISPLAY_NAME.to_string()));
    }
    if path == "roze-game.physics" || path == "roze-game::physics" || path == "roze::game::physics" || path == "roze.game.physics"
        || path == "game.physics" || path == "game::physics" || path == "roze_game_physics" || path == "game_physics" || path == "physics" || path == "physx" || path == "box2d" {
        return Ok((GAME_PHYSICS_SOURCE.to_string(), GAME_PHYSICS_DISPLAY_NAME.to_string()));
    }
    if path == "roze-game.milestone" || path == "roze-game::milestone" || path == "roze::game::milestone" || path == "roze.game.milestone"
        || path == "game.milestone" || path == "game::milestone" || path == "roze_game_milestone" || path == "game_milestone" || path == "m11" || path == "m11.gate" || path == "milestone_m11" {
        return Ok((GAME_MILESTONE_SOURCE.to_string(), GAME_MILESTONE_DISPLAY_NAME.to_string()));
    }
    if path == "roze-ui.canvas" || path == "roze-ui::canvas" || path == "roze::ui::canvas" || path == "roze.ui.canvas"
        || path == "ui.canvas" || path == "ui::canvas" || path == "roze_ui_canvas" || path == "ui_canvas" || path == "canvas" || path == "skia" {
        return Ok((UI_CANVAS_SOURCE.to_string(), UI_CANVAS_DISPLAY_NAME.to_string()));
    }
    if path == "roze-ui.widgets" || path == "roze-ui::widgets" || path == "roze::ui::widgets" || path == "roze.ui.widgets"
        || path == "ui.widgets" || path == "ui::widgets" || path == "roze_ui_widgets" || path == "ui_widgets" || path == "widgets" || path == "javafx" || path == "qt" {
        return Ok((UI_WIDGETS_SOURCE.to_string(), UI_WIDGETS_DISPLAY_NAME.to_string()));
    }
    if path == "roze-os" || path == "roze-os.kernel" || path == "roze-os::kernel" || path == "roze::os" || path == "roze::os::kernel"
        || path == "roze.os" || path == "roze.os.kernel" || path == "os.kernel" || path == "os::kernel" || path == "roze_os" || path == "roze_os_kernel" || path == "os_kernel" || path == "rozeos" {
        return Ok((OS_KERNEL_SOURCE.to_string(), OS_KERNEL_DISPLAY_NAME.to_string()));
    }
    if path == "roze.compiler.lexer" || path == "roze-compiler.lexer" || path == "roze::compiler::lexer"
        || path == "selfhost.lexer" || path == "selfhost_lexer" || path == "rustc_lexer" || path == "roze_lexer" {
        return Ok((SELFHOST_LEXER_SOURCE.to_string(), SELFHOST_LEXER_DISPLAY_NAME.to_string()));
    }
    if path == "roze.compiler.parser" || path == "roze-compiler.parser" || path == "roze::compiler::parser"
        || path == "selfhost.parser" || path == "selfhost_parser" || path == "rustc_parse" || path == "roze_parser" {
        return Ok((SELFHOST_PARSER_SOURCE.to_string(), SELFHOST_PARSER_DISPLAY_NAME.to_string()));
    }
    if path == "roze.compiler.typeck" || path == "roze-compiler.typeck" || path == "roze::compiler::typeck"
        || path == "selfhost.typeck" || path == "selfhost_typeck" || path == "rustc_typeck" || path == "roze_typeck" {
        return Ok((SELFHOST_TYPECK_SOURCE.to_string(), SELFHOST_TYPECK_DISPLAY_NAME.to_string()));
    }
    if path == "roze.compiler.ssa" || path == "roze-compiler.ssa" || path == "roze::compiler::ssa"
        || path == "selfhost.ssa" || path == "selfhost_ssa" || path == "roze_ir" || path == "llvm_ir" {
        return Ok((SELFHOST_SSA_SOURCE.to_string(), SELFHOST_SSA_DISPLAY_NAME.to_string()));
    }
    if path == "roze.compiler.codegen" || path == "roze-compiler.codegen" || path == "roze::compiler::codegen"
        || path == "selfhost.codegen" || path == "selfhost_codegen" || path == "roze_codegen" {
        return Ok((SELFHOST_CODEGEN_SOURCE.to_string(), SELFHOST_CODEGEN_DISPLAY_NAME.to_string()));
    }
    if path == "roze.compiler.bootstrap" || path == "roze-compiler.bootstrap" || path == "roze::compiler::bootstrap"
        || path == "selfhost.bootstrap" || path == "selfhost_bootstrap" || path == "roze_bootstrap" {
        return Ok((SELFHOST_BOOTSTRAP_SOURCE.to_string(), SELFHOST_BOOTSTRAP_DISPLAY_NAME.to_string()));
    }
    if path == "orm" || path == "roze::orm" || path == "roze.orm" || path == "roze-orm" || path == "roze_orm"
        || path == "sql_orm" || path == "jpa" || path == "diesel" || path == "seaorm" {
        return Ok((ORM_SOURCE.to_string(), ORM_DISPLAY_NAME.to_string()));
    }
    if path == "roze-storage.wal" || path == "roze-storage::wal" || path == "roze::storage::wal" || path == "roze.storage.wal"
        || path == "storage.wal" || path == "storage::wal" || path == "roze_storage_wal" || path == "storage_wal"
        || path == "wal" || path == "roze-storage" || path == "roze-storage::lib" || path == "roze::storage" || path == "roze.storage" || path == "roze_storage" || path == "storage" {
        return Ok((STORAGE_WAL_SOURCE.to_string(), STORAGE_WAL_DISPLAY_NAME.to_string()));
    }
    if path == "roze-storage.buffer_pool" || path == "roze-storage::buffer_pool" || path == "roze::storage::buffer_pool" || path == "roze.storage.buffer_pool"
        || path == "storage.buffer_pool" || path == "storage::buffer_pool" || path == "roze_storage_buffer_pool" || path == "storage_buffer_pool"
        || path == "buffer_pool" || path == "lru_k" {
        return Ok((STORAGE_BUFFER_POOL_SOURCE.to_string(), STORAGE_BUFFER_POOL_DISPLAY_NAME.to_string()));
    }
    if path == "roze-data" || path == "roze-data::lib" || path == "roze_data"
        || path == "polars" || path == "roze-polars" || path == "roze::polars" || path == "roze_polars"
        || path == "arrow" || path == "roze::arrow" || path == "roze-arrow" || path == "dataframe" || path == "parquet" {
        return Ok((POLARS_DATA_SOURCE.to_string(), POLARS_DATA_DISPLAY_NAME.to_string()));
    }
    if path == "websec" || path == "roze.sec.web" || path == "roze::sec::web" || path == "roze::websec"
        || path == "roze-websec" || path == "roze_websec" || path == "owasp" {
        return Ok((WEBSEC_SOURCE.to_string(), WEBSEC_DISPLAY_NAME.to_string()));
    }

    let primary_path: PathBuf = if path.ends_with(".roze") {
        base_dir.join(path)
    } else {
        base_dir.join(format!("{}.roze", path))
    };

    let candidates = {
        let mut list = Vec::new();
        // 1. Direct path relative to base_dir
        list.push(primary_path.clone());

        // 2. Search in `libs/` and `packages/` relative to base_dir and its parent directories (project root)
        let mut curr = Some(base_dir);
        let mut depth = 0;
        while let Some(dir) = curr {
            if depth > 5 {
                break;
            }
            list.push(dir.join("libs").join(path).join("src").join("lib.roze"));
            list.push(dir.join("libs").join(path).join("lib.roze"));
            list.push(dir.join("libs").join(format!("{}.roze", path)));
            list.push(dir.join("packages").join(path).join("src").join("lib.roze"));
            let sanitized = path.replace("::", "_");
            if sanitized != path {
                list.push(dir.join("libs").join(&sanitized).join("src").join("lib.roze"));
                list.push(dir.join("libs").join(&sanitized).join("lib.roze"));
                list.push(dir.join("libs").join(format!("{}.roze", sanitized)));
                list.push(dir.join("packages").join(&sanitized).join("src").join("lib.roze"));
            }
            let hyphenated = path.replace('_', "-");
            if hyphenated != path {
                list.push(dir.join("packages").join(&hyphenated).join("src").join("lib.roze"));
            }
            curr = dir.parent();
            depth += 1;
        }
        list
    };

    for candidate in &candidates {
        if let Ok(source) = std::fs::read_to_string(candidate) {
            return Ok((source, candidate.display().to_string()));
        }
    }

    Err(RozeError::module(
        format!("Could not find module '{}' (looked for {})", path, primary_path.display()),
        location.line,
        location.column,
    )
    .with_hint("built-in modules: \"core\", \"math\", \"concurrency\", \"sync\", \"web\", \"fs\", \"io\", \"process\", \"time\", \"serde\", \"reflect\" -- modular packages: \"rozeboot\", \"roze-orm\", \"roze-net\", \"roze-crypto\", \"packages/<pkg>\", or \"libs/<pkg>/lib.roze\"")
    .into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::tokenize;
    use crate::parser::parse;
    use std::path::Path;

    fn resolve(src: &str) -> Result<Program> {
        let program = parse(tokenize(src)).expect("fixture should parse");
        resolve_imports(program, Path::new("."))
    }

    fn function_names(program: &Program) -> Vec<String> {
        program.statements.iter()
            .filter_map(|s| match s {
                Statement::Function { name, .. } => Some(name.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn importing_core_pulls_in_its_functions() {
        let program = resolve("import \"core\"; func main() { }").unwrap();
        let names = function_names(&program);
        assert!(names.contains(&"clamp".to_string()), "expected 'clamp' to be imported, got {:?}", names);
        assert!(names.contains(&"sign".to_string()), "expected 'sign' to be imported, got {:?}", names);
        assert!(names.contains(&"main".to_string()));
    }

    #[test]
    fn no_import_means_no_core_functions() {
        let program = resolve("func main() { }").unwrap();
        let names = function_names(&program);
        assert_eq!(names, vec!["main".to_string()]);
    }

    #[test]
    fn own_definition_shadows_imported_one_of_the_same_name() {
        let program = resolve("import \"core\"; func square(x: int) -> int { return 999; } func main() { }").unwrap();
        let square_count = program.statements.iter()
            .filter(|s| matches!(s, Statement::Function { name, .. } if name == "square"))
            .count();
        assert_eq!(square_count, 1, "expected exactly one 'square' after shadowing, not a duplicate");
    }

    #[test]
    fn missing_module_is_a_clear_error() {
        let result = resolve("import \"this_module_does_not_exist\"; func main() { }");
        assert!(result.is_err());
    }

    #[test]
    fn import_statements_are_removed_after_resolution() {
        let program = resolve("import \"core\"; func main() { }").unwrap();
        assert!(
            !program.statements.iter().any(|s| matches!(s, Statement::Import { .. })),
            "no Import statements should remain after resolution"
        );
    }

    #[test]
    fn importing_from_libs_directory_pulls_in_functions() {
        let temp_dir = std::env::temp_dir().join(format!("roze_test_import_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp_dir);
        let libs_pkg = temp_dir.join("libs").join("my_math");
        std::fs::create_dir_all(&libs_pkg).unwrap();
        std::fs::write(
            libs_pkg.join("lib.roze"),
            "func custom_add(a: int, b: int) -> int { return a + b; }\n",
        ).unwrap();

        let src_dir = temp_dir.join("src");
        std::fs::create_dir_all(&src_dir).unwrap();

        let code = "import \"my_math\"; func main() -> int { return custom_add(10, 20); }";
        let program = parse(tokenize(code)).unwrap();
        let resolved = resolve_imports(program, &src_dir).unwrap();

        let names = function_names(&resolved);
        assert!(names.contains(&"custom_add".to_string()));
        assert!(names.contains(&"main".to_string()));

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn importing_vga_pulls_in_vga_functions() {
        let program = resolve("import \"vga\"; func main() { }").unwrap();
        let names = function_names(&program);
        assert!(names.contains(&"vga_color_entry".to_string()));
        assert!(names.contains(&"main".to_string()));
    }
}
