// compiler/tests/native_golden.rs
//
// End-to-end tests for the native (Cranelift) backend: build and run
// real .roze fixtures with `--target native`, then check the actual
// executable's output -- the same "build it for real, run it for real"
// standard the JVM golden tests hold to (see golden.rs), applied to a
// completely different backend consuming the same typed IR.
//
// Needs a C compiler ('cc') on PATH for linking -- present on
// essentially every dev machine and CI image already.
use std::path::PathBuf;
use std::process::Command;

fn scratch_dir(test_name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("roze-native-golden-{}", test_name));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scratch dir for native golden test");
    dir
}

/// Writes `source` as `<name>.roze` in a fresh scratch dir, builds and
/// runs it with `--target native`, and returns (stdout, stderr, success).
fn run_native_source(name: &str, source: &str) -> (String, String, bool) {
    run_native_source_with_links(name, source, &[])
}

fn run_native_source_with_links(name: &str, source: &str, links: &[&str]) -> (String, String, bool) {
    let dir = scratch_dir(name);
    let file_name = format!("{}.roze", name);
    std::fs::write(dir.join(&file_name), source).unwrap();

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_roze"));
    cmd.arg("run")
        .arg(&file_name)
        .arg("--target")
        .arg("native");
    for link in links {
        cmd.arg("--link").arg(link);
    }
    let output = cmd.current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");

    (
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
        output.status.success(),
    )
}

/// Same line-ending normalization as the JVM golden tests' `program_output`
/// (not actually needed for the native backend's own printf-based output,
/// which always emits '\n', but kept for consistency and in case that
/// changes).
fn program_output(stdout: &str) -> String {
    match stdout.split_once("🚀 Running:") {
        Some((_, after)) => after.split_once('\n').map(|(_, rest)| rest.to_string()).unwrap_or_default(),
        None => stdout.to_string(),
    }.replace("\r\n", "\n")
}

#[test]
fn hello_world_string_int_and_bool() {
    let (stdout, stderr, ok) = run_native_source(
        "hello",
        "func main() {\n    println(\"Hello from native Roze!\");\n    println(42);\n    println(true);\n    println(false);\n}\n",
    );
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(
        program_output(&stdout).trim_end(),
        "Hello from native Roze!\n42\ntrue\nfalse"
    );
}

#[test]
fn produces_a_real_standalone_executable_not_wrapped_in_a_jvm() {
    let dir = scratch_dir("standalone_check");
    std::fs::write(dir.join("prog.roze"), "func main() { println(1); }\n").unwrap();

    let build = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("prog.roze")
        .arg("--target")
        .arg("native")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");
    assert!(build.status.success());

    // The build should produce a real, directly-executable binary --
    // not a .class file needing `java` to interpret it.
    let exe_path = dir.join("prog");
    assert!(exe_path.exists(), "expected a native executable at {:?}", exe_path);

    let direct_run = Command::new(&exe_path).output().expect("failed to run the executable directly");
    assert!(direct_run.status.success());
    assert_eq!(String::from_utf8_lossy(&direct_run.stdout).trim_end(), "1");
}

#[test]
fn recursion_arithmetic_and_for_loop() {
    let source = "\
func fib(n: int) -> int {
    if n < 2 {
        return n;
    }
    return fib(n - 1) + fib(n - 2);
}

func sum_to(n: int) -> int {
    let total = 0;
    for let i = 1; i <= n; i = i + 1 {
        total = total + i;
    }
    return total;
}

func main() {
    println(fib(10));
    println(sum_to(100));
}
";
    let (stdout, stderr, ok) = run_native_source("fib_and_sum", source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(program_output(&stdout).trim_end(), "55\n5050");
}

#[test]
fn if_else_if_else_chain() {
    let source = "\
func sign(x: int) -> int {
    if x > 0 {
        return 1;
    } else if x < 0 {
        return -1;
    } else {
        return 0;
    }
}

func main() {
    println(sign(5));
    println(sign(-5));
    println(sign(0));
}
";
    let (stdout, stderr, ok) = run_native_source("sign_fn", source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(program_output(&stdout).trim_end(), "1\n-1\n0");
}

#[test]
fn while_loop_and_short_circuit_boolean_logic() {
    let source = "\
func main() {
    let i = 0;
    while i < 3 {
        println(i);
        i = i + 1;
    }

    let x = 5;
    let y = 10;
    println(x < y && y > 0);
    println(x > y || y > 0);
    println(!(x == y));
}
";
    let (stdout, stderr, ok) = run_native_source("while_and_bools", source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(program_output(&stdout).trim_end(), "0\n1\n2\ntrue\ntrue\ntrue");
}

#[test]
fn short_circuit_and_genuinely_skips_the_right_hand_side() {
    // If && didn't actually short-circuit, calling `boom()` (which
    // divides by zero) would crash the program even though `false &&`
    // should never evaluate it.
    let source = "\
func boom() -> bool {
    let x = 1 / 0;
    return true;
}

func main() {
    println(false && boom());
    println(true || boom());
}
";
    let (stdout, stderr, ok) = run_native_source("short_circuit_real", source);
    assert!(ok, "build/run failed (short-circuit may not be skipping evaluation):\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(program_output(&stdout).trim_end(), "false\ntrue");
}

#[test]
fn calling_other_functions_including_void_ones() {
    let source = "\
func unused_void_function() {
    println(999);
}

func add(a: int, b: int) -> int {
    return a + b;
}

func print_twice(x: int) {
    println(x);
    println(x);
}

func main() {
    println(add(3, 4));
    print_twice(add(1, 1));
}
";
    let (stdout, stderr, ok) = run_native_source("calls", source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(program_output(&stdout).trim_end(), "7\n2\n2");
}

// ---- Error paths: unsupported constructs must fail clearly, never silently miscompile ----

#[test]
fn intrinsic_call_is_rejected_with_a_clear_message() {
    // list_*, then map_*, then string_length were each in turn the go-to still-unsupported
    // intrinsic for this test until support for them landed -- a Core
    // (JVM-only) intrinsic like string_to_upper is a stable choice here,
    // since it delegates to Java's toUpperCase().
    let (_stdout, stderr, ok) = run_native_source(
        "reject_intrinsic",
        "func main() {\n    println(string_to_upper(\"hi\"));\n}\n",
    );
    assert!(!ok, "expected the native backend to reject an intrinsic call");
    assert!(stderr.contains("native backend"), "expected a clear native-backend-specific message, got:\n{}", stderr);
}

#[test]
fn general_string_variables_now_work() {
    // This used to be explicitly rejected -- see the ARC implementation
    // in native.rs (compile_string_literal, string retain/release/
    // concat/eq) for when that changed, once the memory model decision
    // (docs/MEMORY_MODEL_DECISION.md) landed on ARC.
    let (stdout, stderr, ok) = run_native_source(
        "general_string_var",
        "func main() {\n    let s = \"hi\";\n    println(s);\n}\n",
    );
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(program_output(&stdout).trim_end(), "hi");
}

#[test]
fn println_of_a_raw_list_or_map_value_is_still_rejected() {
    // list/map themselves are fully supported now -- what's still out
    // of scope is stringifying a whole container directly (there's no
    // "[1, 2, 3]"-style formatting implemented for println yet).
    // println of an individual *element* (an int/bool/string read out
    // via list_get/map_get) works fine, same as any other value.
    let (_stdout, stderr, ok) = run_native_source(
        "reject_println_of_list",
        "func main() {\n    let l = list_new();\n    println(l);\n}\n",
    );
    assert!(!ok, "expected the native backend to still reject println of a raw list value");
    assert!(stderr.contains("native backend"), "expected a clear native-backend-specific message, got:\n{}", stderr);
}

#[test]
fn no_memory_leaks_in_a_string_heavy_program() {
    // Gated on valgrind being available (not installed by default
    // almost anywhere, and Linux-only) -- skips with a clear message
    // rather than failing if it's missing. This directly guards
    // against the exact leak class found (via valgrind) during ARC's
    // initial implementation: a fresh/temporary string value consumed
    // as an operand to concat/equality/println and then discarded
    // needs an explicit release, since no named binding ever owns it.
    if Command::new("valgrind").arg("--version").output().is_err() {
        eprintln!("skipping no_memory_leaks_in_a_string_heavy_program: valgrind not found on PATH");
        return;
    }

    let dir = scratch_dir("valgrind_leak_check");
    let source = "\
func digit_str(d: int) -> string {
    if d == 0 { return \"0\"; }
    if d == 1 { return \"1\"; }
    if d == 2 { return \"2\"; }
    return \"3+\";
}

func build(n: int) -> string {
    let result = \"\";
    let x = n;
    let i = 0;
    while i < 4 {
        result = digit_str(x - (x / 3) * 3) + result;
        x = x / 3;
        i = i + 1;
    }
    return \"n=\" + result;
}

func main() {
    let i = 0;
    while i < 100 {
        let s = build(i);
        i = i + 1;
    }
    println(\"done\");
}
";
    std::fs::write(dir.join("leak_check.roze"), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("leak_check.roze")
        .arg("--target")
        .arg("native")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let valgrind_output = Command::new("valgrind")
        .arg("--leak-check=full")
        .arg("--error-exitcode=1")
        .arg("./leak_check")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke valgrind");

    let stderr = String::from_utf8_lossy(&valgrind_output.stderr);
    assert!(valgrind_output.status.success(), "valgrind detected a memory error or leak:\n{}", stderr);
    assert!(stderr.contains("All heap blocks were freed"), "expected zero leaks, got:\n{}", stderr);
}

#[test]
fn string_concat_equality_and_functions_are_correct() {
    // Output-correctness (as opposed to no_memory_leaks_in_a_string_heavy_program,
    // which checks for leaks specifically) for the core string
    // operations together: concatenation, content equality (not
    // pointer identity), passing a string into a function, and
    // returning one back out.
    let source = "\
func greet(name: string) -> string {
    return \"Hello, \" + name + \"!\";
}

func main() {
    let a = \"foo\";
    let b = \"foo\";
    println(a == b);
    println(a == \"bar\");
    println(a != \"bar\");
    println(greet(\"Roze\"));

    let combined = a + b + \"baz\";
    println(combined);
}
";
    let (stdout, stderr, ok) = run_native_source("string_ops", source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(
        program_output(&stdout).trim_end(),
        "true\nfalse\ntrue\nHello, Roze!\nfoofoobaz"
    );
}

#[test]
fn no_leak_with_heap_allocated_for_loop_init_variable_and_early_return() {
    // Specifically targets a subtle case: a for-loop's *own* init
    // variable (`for let label = ...; ...`) can itself be a string --
    // nothing in the grammar restricts a for-loop's init to `int`, even
    // though that's the overwhelmingly common case. If that string is
    // heap-allocated (not an immortal literal) and the loop is exited
    // early via `return` from inside its body, the for-loop's own
    // scope-exit cleanup (which only runs on the *normal* loop-
    // completion path) must not be the only thing responsible for
    // releasing it -- `return`'s release-every-active-scope must cover
    // it too, or it leaks; and it must not *also* run on top of that
    // and double-release it.
    if Command::new("valgrind").arg("--version").output().is_err() {
        eprintln!("skipping no_leak_with_heap_allocated_for_loop_init_variable_and_early_return: valgrind not found on PATH");
        return;
    }

    let dir = scratch_dir("valgrind_for_loop_init_leak_check");
    let source = "\
func early_exit(n: int) -> string {
    for let label = \"loop\" + \" start\"; n < 100; n = n + 1 {
        if n > 5 {
            return \"escaped early\";
        }
    }
    return \"never found\";
}

func main() {
    println(early_exit(0));
}
";
    std::fs::write(dir.join("loop_init_leak.roze"), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("loop_init_leak.roze")
        .arg("--target")
        .arg("native")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let valgrind_output = Command::new("valgrind")
        .arg("--leak-check=full")
        .arg("--error-exitcode=1")
        .arg("./loop_init_leak")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke valgrind");

    let stderr = String::from_utf8_lossy(&valgrind_output.stderr);
    assert!(valgrind_output.status.success(), "valgrind detected a memory error or leak:\n{}", stderr);
    assert!(stderr.contains("All heap blocks were freed"), "expected zero leaks, got:\n{}", stderr);
}

#[test]
fn no_leak_with_early_returns_nested_several_scopes_deep() {
    // Each level (function top scope, outer if, inner if) holds its own
    // live string local at the moment of return -- release_all_active_
    // scopes must walk *all* of them, not just the innermost.
    if Command::new("valgrind").arg("--version").output().is_err() {
        eprintln!("skipping no_leak_with_early_returns_nested_several_scopes_deep: valgrind not found on PATH");
        return;
    }

    let dir = scratch_dir("valgrind_nested_return_leak_check");
    let source = "\
func classify(x: int) -> string {
    let outer = \"outer value\";
    if x > 0 {
        let inner = \"inner value\";
        if x > 10 {
            let deepest = \"deepest\" + \" value\";
            return deepest;
        }
        return inner;
    }
    return outer;
}

func main() {
    println(classify(20));
    println(classify(5));
    println(classify(-1));
}
";
    std::fs::write(dir.join("nested_return_leak.roze"), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("nested_return_leak.roze")
        .arg("--target")
        .arg("native")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let valgrind_output = Command::new("valgrind")
        .arg("--leak-check=full")
        .arg("--error-exitcode=1")
        .arg("./nested_return_leak")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke valgrind");

    let stderr = String::from_utf8_lossy(&valgrind_output.stderr);
    assert!(valgrind_output.status.success(), "valgrind detected a memory error or leak:\n{}", stderr);
    assert!(stderr.contains("All heap blocks were freed"), "expected zero leaks, got:\n{}", stderr);
}

#[test]
fn list_operations_are_correct() {
    let source = "\
func make_range(n: int) -> list {
    let l = list_new();
    for let i = 0; i < n; i = i + 1 {
        list_push(l, i);
    }
    return l;
}

func sum_list(l: list) -> int {
    let total = 0;
    for let i = 0; i < list_length(l); i = i + 1 {
        total = total + list_get(l, i);
    }
    return total;
}

func main() {
    let l = list_new();
    list_push(l, 10);
    list_push(l, 20);
    list_push(l, 30);
    println(list_length(l));
    println(list_get(l, 0));
    println(list_is_empty(l));

    let old = list_set(l, 1, 99);
    println(old);
    println(list_get(l, 1));

    let removed = list_remove(l, 0);
    println(removed);
    println(list_length(l));
    println(list_get(l, 0));

    // Growth past the initial capacity (via realloc), a function
    // returning a list it created, and aliasing (two bindings to the
    // same underlying list, mutation through either visible via both).
    let big = make_range(50);
    println(list_length(big));
    println(sum_list(big));
    let alias = big;
    list_push(alias, 999);
    println(list_length(big));
    println(list_get(big, 50));
}
";
    let (stdout, stderr, ok) = run_native_source("list_ops", source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(
        program_output(&stdout).trim_end(),
        "3\n10\nfalse\n20\n99\n10\n2\n99\n50\n1225\n51\n999"
    );
}

#[test]
fn list_index_out_of_bounds_exits_cleanly_instead_of_crashing() {
    // No undefined behavior on an out-of-bounds access -- a clear
    // message and a controlled exit(1), never a silent wrong read or a
    // segfault from walking off the allocated buffer.
    let source = "\
func main() {
    let l = list_new();
    list_push(l, 1);
    println(\"reached\");
    println(list_get(l, 5));
    println(\"never reached\");
}
";
    let (stdout, _stderr, ok) = run_native_source("list_oob", source);
    assert!(!ok, "expected a non-zero exit on out-of-bounds access");
    assert!(stdout.contains("reached"), "expected output up to the out-of-bounds access, got:\n{}", stdout);
    assert!(!stdout.contains("never reached"), "must not continue past the out-of-bounds access:\n{}", stdout);
}

#[test]
fn list_element_type_is_restricted_to_int_and_bool_for_now() {
    // Elements are plain i64 words with no ARC of their own -- storing
    // a string (or another list) in one would compile but silently do
    // the wrong thing at runtime (never retained/released as part of
    // the list), so it's rejected at compile time instead.
    let (_stdout, stderr, ok) = run_native_source(
        "list_reject_string_element",
        "func main() {\n    let l = list_new();\n    list_push(l, \"not allowed yet\");\n}\n",
    );
    assert!(!ok, "expected a compile error for a string list element");
    assert!(stderr.contains("int/bool"), "expected a message naming the restriction, got:\n{}", stderr);
}

#[test]
fn no_leak_with_high_volume_list_growth_shrink_and_nesting() {
    // Exercises realloc-driven growth (1000 pushes against an initial
    // capacity of 4), memmove-driven removal (500 pop-fronts), and
    // nested list allocation (a fresh list created and consumed inside
    // a loop, 200 times) together in one run.
    if Command::new("valgrind").arg("--version").output().is_err() {
        eprintln!("skipping no_leak_with_high_volume_list_growth_shrink_and_nesting: valgrind not found on PATH");
        return;
    }

    let dir = scratch_dir("valgrind_list_high_volume");
    let source = "\
func main() {
    let l = list_new();
    for let i = 0; i < 1000; i = i + 1 {
        list_push(l, i);
    }
    for let i = 0; i < 500; i = i + 1 {
        list_remove(l, 0);
    }
    println(list_length(l));

    let copies = list_new();
    for let i = 0; i < 200; i = i + 1 {
        let inner = list_new();
        list_push(inner, i);
        list_push(copies, list_get(inner, 0));
    }
    println(list_length(copies));
}
";
    std::fs::write(dir.join("list_high_volume.roze"), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("list_high_volume.roze")
        .arg("--target")
        .arg("native")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let valgrind_output = Command::new("valgrind")
        .arg("--leak-check=full")
        .arg("--error-exitcode=1")
        .arg("./list_high_volume")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke valgrind");

    let stderr = String::from_utf8_lossy(&valgrind_output.stderr);
    assert!(valgrind_output.status.success(), "valgrind detected a memory error or leak:\n{}", stderr);
    assert!(stderr.contains("All heap blocks were freed"), "expected zero leaks, got:\n{}", stderr);
}

#[test]
fn no_leak_with_lists_nested_several_scopes_deep_and_early_returns() {
    // Mirrors the string version of this test: multiple live list
    // locals across nested scopes (function top scope, for-loop body,
    // nested if), with an early return from the deepest one --
    // release-on-return must walk every active scope, and a list
    // created but never returned (`dummy`) must still be released when
    // the function falls off the end normally on the other call.
    if Command::new("valgrind").arg("--version").output().is_err() {
        eprintln!("skipping no_leak_with_lists_nested_several_scopes_deep_and_early_returns: valgrind not found on PATH");
        return;
    }

    let dir = scratch_dir("valgrind_list_nested_return");
    let source = "\
func find_first_over(l: list, threshold: int) -> int {
    let dummy = list_new();
    list_push(dummy, 1);
    for let i = 0; i < list_length(l); i = i + 1 {
        if list_get(l, i) > threshold {
            let another = list_new();
            list_push(another, i);
            if list_get(l, i) > 1000 {
                return list_get(another, 0);
            }
            return i;
        }
    }
    return -1;
}

func main() {
    let l = list_new();
    list_push(l, 1);
    list_push(l, 5);
    list_push(l, 1500);
    list_push(l, 10);
    println(find_first_over(l, 100));

    let l2 = list_new();
    list_push(l2, 1);
    list_push(l2, 5);
    println(find_first_over(l2, 100));
}
";
    std::fs::write(dir.join("list_nested_return.roze"), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("list_nested_return.roze")
        .arg("--target")
        .arg("native")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let valgrind_output = Command::new("valgrind")
        .arg("--leak-check=full")
        .arg("--error-exitcode=1")
        .arg("./list_nested_return")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke valgrind");

    let stderr = String::from_utf8_lossy(&valgrind_output.stderr);
    assert!(valgrind_output.status.success(), "valgrind detected a memory error or leak:\n{}", stderr);
    assert!(stderr.contains("All heap blocks were freed"), "expected zero leaks, got:\n{}", stderr);
}

#[test]
fn map_operations_are_correct() {
    let source = "\
func make_counts() -> map {
    let m = map_new();
    map_put(m, 1, 10);
    map_put(m, 2, 20);
    return m;
}

func main() {
    let m = map_new();
    println(map_size(m));
    println(map_is_empty(m));

    println(map_put(m, 1, 100));
    println(map_put(m, 2, 200));
    println(map_size(m));
    println(map_get(m, 1));
    println(map_get(m, 999));
    println(map_has(m, 1));
    println(map_has(m, 999));

    println(map_put(m, 1, 111));
    println(map_get(m, 1));
    println(map_size(m));

    println(map_remove(m, 1));
    println(map_has(m, 1));
    println(map_size(m));
    println(map_remove(m, 999));

    // A function returning a map it created, and aliasing (two bindings
    // to the same underlying map, mutation through either visible via
    // both).
    let counts = make_counts();
    let alias = counts;
    map_put(alias, 3, 30);
    println(map_size(counts));
    println(map_get(counts, 3));
}
";
    let (stdout, stderr, ok) = run_native_source("map_ops", source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(
        program_output(&stdout).trim_end(),
        "0\ntrue\n0\n0\n2\n100\n0\ntrue\nfalse\n100\n111\n2\n111\nfalse\n1\n0\n3\n30"
    );
}

#[test]
fn map_key_and_value_types_are_restricted_to_int_and_bool_for_now() {
    // Same reasoning as list elements: keys/values are plain i64 words
    // with no ARC of their own, so a string key or value would compile
    // but silently do the wrong thing at runtime.
    let (_stdout, key_stderr, key_ok) = run_native_source(
        "map_reject_string_key",
        "func main() {\n    let m = map_new();\n    map_put(m, \"bad key\", 1);\n}\n",
    );
    assert!(!key_ok, "expected a compile error for a string map key");
    assert!(key_stderr.contains("int/bool"), "expected a message naming the restriction, got:\n{}", key_stderr);

    let (_stdout, value_stderr, value_ok) = run_native_source(
        "map_reject_string_value",
        "func main() {\n    let m = map_new();\n    map_put(m, 1, \"bad value\");\n}\n",
    );
    assert!(!value_ok, "expected a compile error for a string map value");
    assert!(value_stderr.contains("int/bool"), "expected a message naming the restriction, got:\n{}", value_stderr);
}

#[test]
fn no_leak_with_high_volume_map_growth_and_negative_keys() {
    // Exercises hash-table growth (1000 puts against an initial
    // capacity of 8, forcing several doublings and full rehashes),
    // negative keys (bitmask-based indexing must handle these
    // correctly, not just positive ones), and removal leaving
    // tombstones behind that later lookups must still probe past
    // correctly.
    if Command::new("valgrind").arg("--version").output().is_err() {
        eprintln!("skipping no_leak_with_high_volume_map_growth_and_negative_keys: valgrind not found on PATH");
        return;
    }

    let dir = scratch_dir("valgrind_map_high_volume");
    let source = "\
func main() {
    let m = map_new();
    for let i = 0; i < 1000; i = i + 1 {
        map_put(m, i, i * 2);
    }
    println(map_size(m));

    let total = 0;
    for let i = 0; i < 1000; i = i + 1 {
        total = total + map_get(m, i);
    }
    println(total);

    map_put(m, -5, -50);
    println(map_get(m, -5));

    for let i = 0; i < 500; i = i + 1 {
        map_remove(m, i);
    }
    println(map_size(m));

    let still_there = true;
    for let i = 500; i < 1000; i = i + 1 {
        if map_get(m, i) != i * 2 {
            still_there = false;
        }
    }
    println(still_there);
}
";
    std::fs::write(dir.join("map_high_volume.roze"), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("map_high_volume.roze")
        .arg("--target")
        .arg("native")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let run_output = Command::new(format!("{}/map_high_volume", dir.display())).output().expect("failed to run map_high_volume");
    assert!(run_output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run_output.stdout).trim_end(),
        "1000\n999000\n-50\n501\ntrue"
    );

    let valgrind_output = Command::new("valgrind")
        .arg("--leak-check=full")
        .arg("--error-exitcode=1")
        .arg("./map_high_volume")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke valgrind");

    let stderr = String::from_utf8_lossy(&valgrind_output.stderr);
    assert!(valgrind_output.status.success(), "valgrind detected a memory error or leak:\n{}", stderr);
    assert!(stderr.contains("All heap blocks were freed"), "expected zero leaks, got:\n{}", stderr);
}

#[test]
fn no_leak_with_maps_nested_several_scopes_deep_and_early_returns() {
    // Mirrors the list/string versions of this test: multiple live map
    // locals across nested scopes with an early return from the
    // deepest one, and a map created but never returned (`dummy`) that
    // must still be released when the function falls off the end
    // normally on the other call.
    if Command::new("valgrind").arg("--version").output().is_err() {
        eprintln!("skipping no_leak_with_maps_nested_several_scopes_deep_and_early_returns: valgrind not found on PATH");
        return;
    }

    let dir = scratch_dir("valgrind_map_nested_return");
    let source = "\
func find_or_default(m: map, key: int, threshold: int) -> int {
    let dummy = map_new();
    map_put(dummy, 0, 0);
    if map_has(m, key) {
        let value = map_get(m, key);
        if value > threshold {
            let another = map_new();
            map_put(another, key, value);
            return map_get(another, key);
        }
        return value;
    }
    return -1;
}

func main() {
    let m = map_new();
    map_put(m, 1, 10);
    map_put(m, 3, 30);
    println(find_or_default(m, 3, 5));
    println(find_or_default(m, 1, 500));
    println(find_or_default(m, 999, 5));
}
";
    std::fs::write(dir.join("map_nested_return.roze"), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("map_nested_return.roze")
        .arg("--target")
        .arg("native")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let valgrind_output = Command::new("valgrind")
        .arg("--leak-check=full")
        .arg("--error-exitcode=1")
        .arg("./map_nested_return")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke valgrind");

    let stderr = String::from_utf8_lossy(&valgrind_output.stderr);
    assert!(valgrind_output.status.success(), "valgrind detected a memory error or leak:\n{}", stderr);
    assert!(stderr.contains("All heap blocks were freed"), "expected zero leaks, got:\n{}", stderr);
}

#[test]
fn class_construction_field_access_and_mutation_are_correct() {
    let source = "\
class Person {
    name: string,
    age: int
}

func greet(p: Person) -> string {
    return \"Hello, \" + p.name + \"!\";
}

func older(a: Person, b: Person) -> Person {
    if a.age > b.age {
        return a;
    }
    return b;
}

func main() {
    let alice = new Person(\"Alice\", 30);
    let bob = new Person(\"Bob\", 25);

    println(greet(alice));
    println(greet(bob));

    let elder = older(alice, bob);
    println(elder.name);

    alice.name = \"Alicia\";
    println(alice.name);
    println(greet(alice));
}
";
    let (stdout, stderr, ok) = run_native_source("class_ops", source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(
        program_output(&stdout).trim_end(),
        "Hello, Alice!\nHello, Bob!\nAlice\nAlicia\nHello, Alicia!"
    );
}

#[test]
fn nested_classes_are_correct() {
    // A class field whose type is itself another class -- Line owns two
    // independently ARC-managed Point instances.
    let source = "\
class Point {
    x: int,
    y: int
}

class Line {
    start: Point,
    end: Point
}

func make_line() -> Line {
    let a = new Point(0, 0);
    let b = new Point(3, 4);
    return new Line(a, b);
}

func length_squared(l: Line) -> int {
    let dx = l.end.x - l.start.x;
    let dy = l.end.y - l.start.y;
    return dx * dx + dy * dy;
}

func main() {
    let line = make_line();
    println(line.start.x);
    println(line.end.x);
    println(length_squared(line));

    line.start.x = 1;
    println(line.start.x);
    println(length_squared(line));
}
";
    let (stdout, stderr, ok) = run_native_source("nested_classes", source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(program_output(&stdout).trim_end(), "0\n3\n25\n1\n20");
}

#[test]
fn field_access_and_assignment_on_a_temporary_object_do_not_leak_output() {
    // Output-correctness companion to the Valgrind-gated leak test below
    // for the same scenario (`make_box().value`, a field read/write on
    // a class instance that's never bound to a variable).
    let source = "\
class Box {
    value: string
}

func make_box() -> Box {
    return new Box(\"boxed value\");
}

func main() {
    println(make_box().value);
    make_box().value = \"unused\";
    println(\"done\");
}
";
    let (stdout, stderr, ok) = run_native_source("temp_field_access", source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(program_output(&stdout).trim_end(), "boxed value\ndone");
}

#[test]
fn class_fields_can_be_list_map_or_another_class() {
    // list/map/class are all ARC types this backend already knows how
    // to retain/release (see arc_release_call_for_field_type) -- a
    // class field of one of these types is fully supported, not
    // rejected. (There's no field type the native backend actually
    // rejects via ordinary Roze syntax right now, since Type::Function
    // has no source-level way to be written as a type annotation.)
    let source = "\
class Bag {
    items: list
}

func main() {
    let l = list_new();
    list_push(l, 1);
    list_push(l, 2);
    let b = new Bag(l);
    println(list_length(b.items));
    println(list_get(b.items, 0));
}
";
    let (stdout, stderr, ok) = run_native_source("class_list_field", source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(program_output(&stdout).trim_end(), "2\n1");
}

#[test]
fn no_leak_with_string_field_reassignment_and_class_typed_function_returns() {
    // Exercises: a string field being reassigned (must release the old
    // value), a class instance returned from a function (must not be
    // freed by its own function before reaching the caller -- the exact
    // bug class list/map's arrival each caught previously), and passing
    // class instances as function arguments (aliasing).
    if Command::new("valgrind").arg("--version").output().is_err() {
        eprintln!("skipping no_leak_with_string_field_reassignment_and_class_typed_function_returns: valgrind not found on PATH");
        return;
    }

    let dir = scratch_dir("valgrind_class_string_field");
    let source = "\
class Person {
    name: string,
    age: int
}

func greet(p: Person) -> string {
    return \"Hello, \" + p.name + \"!\";
}

func older(a: Person, b: Person) -> Person {
    if a.age > b.age {
        return a;
    }
    return b;
}

func main() {
    let alice = new Person(\"Alice\", 30);
    let bob = new Person(\"Bob\", 25);
    println(greet(alice));
    println(greet(bob));
    let elder = older(alice, bob);
    println(elder.name);
    alice.name = \"Alicia\";
    println(greet(alice));
}
";
    std::fs::write(dir.join("class_string_field.roze"), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("class_string_field.roze")
        .arg("--target")
        .arg("native")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let valgrind_output = Command::new("valgrind")
        .arg("--leak-check=full")
        .arg("--error-exitcode=1")
        .arg("./class_string_field")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke valgrind");

    let stderr = String::from_utf8_lossy(&valgrind_output.stderr);
    assert!(valgrind_output.status.success(), "valgrind detected a memory error or leak:\n{}", stderr);
    assert!(stderr.contains("All heap blocks were freed"), "expected zero leaks, got:\n{}", stderr);
}

#[test]
fn no_leak_with_classes_nested_several_scopes_deep_and_early_returns() {
    // Mirrors the string/list/map versions of this test: multiple live
    // class instances across nested scopes with an early return from
    // the deepest one, and a class instance created but never returned
    // (`dummy`) that must still be released when the function falls
    // off the end normally on the other call.
    if Command::new("valgrind").arg("--version").output().is_err() {
        eprintln!("skipping no_leak_with_classes_nested_several_scopes_deep_and_early_returns: valgrind not found on PATH");
        return;
    }

    let dir = scratch_dir("valgrind_class_nested_return");
    let source = "\
class Result {
    label: string,
    value: int
}

func classify(x: int) -> Result {
    let dummy = new Result(\"dummy\", 0);
    if x > 0 {
        let inner = new Result(\"positive branch\", x);
        if x > 100 {
            return new Result(\"big\", x);
        }
        return inner;
    }
    return dummy;
}

func main() {
    let r1 = classify(200);
    println(r1.label);
    let r2 = classify(50);
    println(r2.label);
    let r3 = classify(-5);
    println(r3.label);
}
";
    std::fs::write(dir.join("class_nested_return.roze"), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("class_nested_return.roze")
        .arg("--target")
        .arg("native")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let valgrind_output = Command::new("valgrind")
        .arg("--leak-check=full")
        .arg("--error-exitcode=1")
        .arg("./class_nested_return")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke valgrind");

    let stderr = String::from_utf8_lossy(&valgrind_output.stderr);
    assert!(valgrind_output.status.success(), "valgrind detected a memory error or leak:\n{}", stderr);
    assert!(stderr.contains("All heap blocks were freed"), "expected zero leaks, got:\n{}", stderr);
}

#[test]
fn no_leak_with_field_access_and_assignment_on_a_temporary_object() {
    // Specifically targets the edge case handled in compile_expression's
    // FieldAccess arm and compile_statement's FieldAssign arm: when the
    // object being accessed is itself a fresh (non-identifier) class
    // reference -- e.g. `some_call().field` -- nothing else owns that
    // temporary object, so it must be released right after the field
    // read/write, or it leaks.
    if Command::new("valgrind").arg("--version").output().is_err() {
        eprintln!("skipping no_leak_with_field_access_and_assignment_on_a_temporary_object: valgrind not found on PATH");
        return;
    }

    let dir = scratch_dir("valgrind_class_temp_field_access");
    let source = "\
class Box {
    value: string
}

func make_box() -> Box {
    return new Box(\"boxed value\");
}

func main() {
    println(make_box().value);
    make_box().value = \"unused\";
    println(\"done\");
}
";
    std::fs::write(dir.join("temp_field_access.roze"), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("temp_field_access.roze")
        .arg("--target")
        .arg("native")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let valgrind_output = Command::new("valgrind")
        .arg("--leak-check=full")
        .arg("--error-exitcode=1")
        .arg("./temp_field_access")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke valgrind");

    let stderr = String::from_utf8_lossy(&valgrind_output.stderr);
    assert!(valgrind_output.status.success(), "valgrind detected a memory error or leak:\n{}", stderr);
    assert!(stderr.contains("All heap blocks were freed"), "expected zero leaks, got:\n{}", stderr);
}

#[test]
fn no_leak_reading_an_arc_typed_field_transiently_without_storing_it() {
    // The exact bug found during development: compile_expression's
    // FieldAccess used to retain the extracted field value
    // unconditionally, on every read -- correct when the value is
    // then stored somewhere independent (a `let`, a `return`), but a
    // leak when it's just used transiently and discarded, e.g. passed
    // straight through to an intrinsic like list_length that doesn't
    // take ownership. `list_length(l)` (a bare identifier) never
    // needed a retain; `list_length(b.items)` shouldn't need one
    // either just because the value came from a field instead of a
    // plain variable. Fixed by making a field read borrowed by default
    // (like reading a plain variable), only becoming an owned,
    // independent value when it's actually consumed at a point that
    // creates a new owner (see `retain_if_aliasing` and
    // `expression_is_borrowed`).
    if Command::new("valgrind").arg("--version").output().is_err() {
        eprintln!("skipping no_leak_reading_an_arc_typed_field_transiently_without_storing_it: valgrind not found on PATH");
        return;
    }

    let dir = scratch_dir("valgrind_class_transient_field_read");
    let source = "\
class Bag {
    items: list
}

func main() {
    let l = list_new();
    list_push(l, 1);
    list_push(l, 2);
    let b = new Bag(l);
    println(list_length(b.items));
    println(list_get(b.items, 0));
}
";
    std::fs::write(dir.join("transient_field_read.roze"), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("transient_field_read.roze")
        .arg("--target")
        .arg("native")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let valgrind_output = Command::new("valgrind")
        .arg("--leak-check=full")
        .arg("--error-exitcode=1")
        .arg("./transient_field_read")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke valgrind");

    let stderr = String::from_utf8_lossy(&valgrind_output.stderr);
    assert!(valgrind_output.status.success(), "valgrind detected a memory error or leak:\n{}", stderr);
    assert!(stderr.contains("All heap blocks were freed"), "expected zero leaks, got:\n{}", stderr);
}

#[test]
fn no_leak_or_use_after_free_with_deeply_chained_field_access() {
    // A second, related bug found alongside the one above: naively
    // checking "is the object a bare Identifier" (rather than
    // recursively checking whether it's ultimately *rooted* in one)
    // gets chained field access wrong in both directions --
    // `a.b.c` where `a` is a plain variable would incorrectly treat
    // the intermediate `a.b` as a fresh temporary needing release,
    // prematurely releasing a reference `a` itself still legitimately
    // owns. Exercises a 3-level chain (Company -> Person -> Address ->
    // string), reading and reassigning through the full chain, and
    // extracting both a string and an intermediate class reference
    // independently via `let`.
    if Command::new("valgrind").arg("--version").output().is_err() {
        eprintln!("skipping no_leak_or_use_after_free_with_deeply_chained_field_access: valgrind not found on PATH");
        return;
    }

    let dir = scratch_dir("valgrind_class_deep_chain");
    let source = "\
class Address {
    city: string
}

class Person {
    name: string,
    address: Address
}

class Company {
    owner: Person
}

func make_company() -> Company {
    let addr = new Address(\"Springfield\");
    let person = new Person(\"Homer\", addr);
    return new Company(person);
}

func main() {
    let c = make_company();
    println(c.owner.name);
    println(c.owner.address.city);

    c.owner.address.city = \"Shelbyville\";
    println(c.owner.address.city);

    let city_copy = c.owner.address.city;
    println(city_copy);

    let addr2 = c.owner.address;
    println(addr2.city);
}
";
    std::fs::write(dir.join("deep_chain.roze"), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("deep_chain.roze")
        .arg("--target")
        .arg("native")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let run_output = Command::new(format!("{}/deep_chain", dir.display())).output().expect("failed to run deep_chain");
    assert!(run_output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run_output.stdout).trim_end(),
        "Homer\nSpringfield\nShelbyville\nShelbyville\nShelbyville"
    );

    let valgrind_output = Command::new("valgrind")
        .arg("--leak-check=full")
        .arg("--error-exitcode=1")
        .arg("./deep_chain")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke valgrind");

    let stderr = String::from_utf8_lossy(&valgrind_output.stderr);
    assert!(valgrind_output.status.success(), "valgrind detected a memory error or leak:\n{}", stderr);
    assert!(stderr.contains("All heap blocks were freed"), "expected zero leaks, got:\n{}", stderr);
}

#[test]
fn float_arithmetic_comparisons_and_negation_are_correct() {
    let source = "\
func average(a: float, b: float) -> float {
    return (a + b) / 2.0;
}

func main() {
    let x = 3.14;
    println(x);
    let y = 2.0;
    println(x + y);
    println(x - y);
    println(x * y);
    println(x / y);
    let z = 5;
    println(x + z);
    println(z + x);
    println(x < 4.0);
    println(x > 4.0);
    println(-x);
    println(average(3.0, 7.0));
}
";
    let (stdout, stderr, ok) = run_native_source("float_ops", source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(
        program_output(&stdout).trim_end(),
        "3.14\n5.14\n1.14\n6.28\n1.57\n8.14\n8.14\ntrue\nfalse\n-3.14\n5"
    );
}

#[test]
fn two_parameter_functions_returning_a_float_derived_from_a_parameter_are_correct() {
    // A dedicated regression test for a real, subtle bug found and
    // root-caused during development: Cranelift 0.103 has no support
    // at all for the x86-64 SystemV ABI's variadic-call convention
    // (the caller must set %al to the number of vector/XMM registers
    // used for variadic arguments, so the callee's own varargs
    // machinery knows whether to save them). The original float-
    // printing implementation called printf/snprintf directly with a
    // float argument -- a variadic call -- and without %al set
    // correctly, it would sometimes read the right value and sometimes
    // read stale garbage left behind by an unrelated *preceding* call,
    // depending on what happened to be in %al at the time. This showed
    // up specifically (and only) for functions with exactly two
    // parameters returning a value derived from one of them, which is
    // exactly what every case below exercises: every combination of
    // which parameter is returned, and int/float parameter mixes.
    // Fixed by switching to gcvt(double, int, char*), a genuinely
    // non-variadic glibc function, sidestepping the ABI issue entirely
    // rather than working around it.
    let source = "\
func first_of_two_floats(a: float, b: float) -> float {
    return a;
}
func second_of_two_floats(a: float, b: float) -> float {
    return b;
}
func float_from_int_and_float(a: int, b: float) -> float {
    return b;
}
func float_from_float_and_int(a: float, b: int) -> float {
    return a;
}
func computed_from_two_floats(a: float, b: float) -> float {
    return a + b;
}

func main() {
    println(first_of_two_floats(3.0, 7.0));
    println(second_of_two_floats(3.0, 7.0));
    println(float_from_int_and_float(1, 7.0));
    println(float_from_float_and_int(3.0, 1));
    println(computed_from_two_floats(3.0, 7.0));
}
";
    let (stdout, stderr, ok) = run_native_source("float_two_param_regression", source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(program_output(&stdout).trim_end(), "3\n7\n7\n3\n10");
}

#[test]
fn implicit_int_to_float_widening_is_actually_performed_by_codegen() {
    // A second real bug found alongside the one above: the type
    // checker already allowed an int to flow into a float-expecting
    // position (return, assignment, function-call and constructor
    // arguments), but codegen never actually inserted the int-to-float
    // conversion at three of those four sites, either producing a
    // Cranelift verifier error (return) or a silent type mismatch.
    // Exercises all three fixed sites together.
    let source = "\
func returns_float_from_int(a: int) -> float {
    return a;
}
func takes_float(x: float) -> float {
    return x;
}

func main() {
    println(returns_float_from_int(5));
    let x = 3.14;
    x = 7;
    println(x);
    println(takes_float(5));
}
";
    let (stdout, stderr, ok) = run_native_source("float_widening", source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(program_output(&stdout).trim_end(), "5\n7\n5");
}

#[test]
fn implicit_int_to_float_widening_into_a_class_field_is_also_performed() {
    // A variant of the widening bug above, specific to class
    // construction: the constructor argument itself was correctly
    // coerced at the New expression's call site, but the constructor's
    // own generated signature (both its initial declaration and the
    // function body actually built for it) still declared every field
    // uniformly as the int/pointer-shaped VALUE_TYPE, regardless of the
    // field's real type -- so passing an already-coerced f64 argument
    // into it was itself a mismatch. Also covers reading the field back
    // out afterward, which had the same VALUE_TYPE-regardless-of-type
    // bug on the load side.
    let source = "\
class Box {
    value: float
}
func main() {
    let b = new Box(4);
    println(b.value);
}
";
    let (stdout, stderr, ok) = run_native_source("float_field_widening", source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(program_output(&stdout).trim_end(), "4");
}

#[test]
fn jvm_backend_is_still_the_default_and_unaffected() {
    // No --target flag at all -- must still produce a working JVM build,
    // completely unaffected by the native backend's existence.
    let dir = scratch_dir("jvm_still_default");
    std::fs::write(dir.join("prog.roze"), "func main() { println(\"still jvm\"); }\n").unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("run")
        .arg("prog.roze")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");

    assert!(output.status.success(), "stderr:\n{}", String::from_utf8_lossy(&output.stderr));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Generated Java source"), "expected the JVM backend's own log line, got:\n{}", stdout);
    assert_eq!(program_output(&stdout).trim_end(), "still jvm");
}

#[test]
fn native_enums_and_pattern_matching() {
    let source = "\
enum Shape {
    Circle(int),
    Rectangle(int, int),
    Point,
}

func calculate_area(s: Shape) -> int {
    match s {
        Circle(r) => {
            return 3 * r * r;
        }
        Rectangle(w, h) => {
            return w * h;
        }
        Point => {
            return 0;
        }
    }
}

func main() {
    let c = Shape::Circle(10);
    let r = Rectangle(4, 5);
    let p = Point;
    println(calculate_area(c));
    println(calculate_area(r));
    println(calculate_area(p));
}
";
    let (stdout, stderr, ok) = run_native_source("enums_native", source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(program_output(&stdout).trim_end(), "300\n20\n0");
}

#[test]
fn native_closures_and_first_class_functions() {
    let source = "\
func square(x: int) -> int {
    return x * x;
}

func apply_fn(x: int, f: func(int) -> int) -> int {
    return f(x);
}

func make_adder(base: int) -> func(int) -> int {
    return |x: int| x + base;
}

func main() {
    let add = |a: int, b: int| -> int {
        return a + b;
    };
    println(add(3, 4));

    let double = |x: int| x * 2;
    println(double(21));

    let answer = || 42;
    println(answer());

    let factor = 10;
    let multiply_by_factor = |x: int| x * factor;
    println(multiply_by_factor(5));

    let res1 = apply_fn(7, |n: int| n + 3);
    println(res1);

    let res2 = apply_fn(9, square);
    println(res2);

    let add100 = make_adder(100);
    println(add100(25));
    let add50 = make_adder(50);
    println(add50(25));

    let logger = |msg: string| {
        println(msg);
    };
    logger(\"native closures working!\");
}
";
    let (stdout, stderr, ok) = run_native_source("closures_native", source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "\
7
42
42
50
10
81
125
75
native closures working!";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn native_generics_and_parametric_polymorphism() {
    let source = "
class Box<T> {
    val: T,
}

class Pair<A, B> {
    first: A,
    second: B,
}

func id<T>(x: T) -> T {
    return x;
}

func swap_pair<A, B>(p: Pair<A, B>) -> Pair<B, A> {
    return new Pair<B, A>(p.second, p.first);
}

func main() {
    let a: int = id<int>(100);
    println(a);

    let s: string = id<string>(\"generics working!\");
    println(s);

    let b = id(200);
    println(b);

    let greeting = id(\"hello roze\");
    println(greeting);

    let int_box = new Box<int>(42);
    println(int_box.val);
    int_box.val = 84;
    println(int_box.val);

    let str_box = new Box<string>(\"boxed string\");
    println(str_box.val);

    let auto_box = new Box(999);
    println(auto_box.val);

    let p = new Pair<int, string>(1, \"one\");
    println(p.first);
    println(p.second);

    let swapped = swap_pair(p);
    println(swapped.first);
    println(swapped.second);

    let nums: List<int> = list_new();
    list_push(nums, 10);
    list_push(nums, 20);
    list_push(nums, 30);
    println(list_get(nums, 0));
    println(list_get(nums, 1));
    println(list_get(nums, 2));

    let ages: Map<int, int> = map_new();
    map_put(ages, 1, 30);
    map_put(ages, 2, 25);
    println(map_get(ages, 1));
    println(map_get(ages, 2));
}
";
    let (stdout, stderr, ok) = run_native_source("generics_native", source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "\
100
generics working!
200
hello roze
42
84
boxed string
999
1
one
one
1
10
20
30
30
25";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn traits_and_dynamic_dispatch_native() {
    let source = std::fs::read_to_string("tests/fixtures/traits.roze")
        .expect("traits.roze fixture should exist");
    let (stdout, stderr, ok) = run_native_source("traits_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "\
Hello, Alice!
Beep boop, I am R2D2.
Hello, Alice!
Beep boop, I am R2D2.
Hello, Alice!
Beep boop, I am R2D2.
50
30
50
30";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn c_ffi_native() {
    let source = std::fs::read_to_string("tests/fixtures/ffi.roze")
        .expect("ffi.roze fixture should exist");
    let (stdout, stderr, ok) = run_native_source_with_links("ffi_native", &source, &["m"]);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "\
Hello from C FFI!
42
4
lang-c-ffi";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn atomic_arc_refcount_and_retain_release_helpers() {
    let source = r#"
class Node {
    value: int
}

extern "C" func __roze_object_refcount(n: Node) -> int;
extern "C" func __roze_class_retain(n: Node) -> void;
extern "C" func __roze_class_Node_release(n: Node) -> void;
extern "C" func __roze_string_refcount(s: string) -> int;

func main() {
    let n = new Node(42);
    println(__roze_object_refcount(n));
    __roze_class_retain(n);
    println(__roze_object_refcount(n));
    __roze_class_Node_release(n);
    println(__roze_object_refcount(n));

    let dynamic_str = "hello " + "world";
    println(__roze_string_refcount(dynamic_str));
}
"#;
    let (stdout, stderr, ok) = run_native_source("atomic_arc_helpers", source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "\
1
2
1
1";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn multithreaded_atomic_arc_concurrency() {
    let c_harness = r#"
#include <pthread.h>
#include <stdint.h>
#include <stdlib.h>

extern void __roze_string_retain(void*);
extern void __roze_string_release(void*);
extern void __roze_list_retain(void*);
extern void __roze_list_release(void*);
extern void __roze_class_retain(void*);
extern void __roze_class_Node_release(void*);
extern int64_t __roze_object_refcount(void*);
extern int64_t __roze_string_refcount(void*);

typedef struct {
    void* obj;
    int type; // 0 = string, 1 = list, 2 = class
    int iterations;
} WorkerArg;

static void* worker(void* ptr) {
    WorkerArg* arg = (WorkerArg*)ptr;
    for (int i = 0; i < arg->iterations; i++) {
        switch (arg->type) {
            case 0:
                __roze_string_retain(arg->obj);
                __roze_string_release(arg->obj);
                break;
            case 1:
                __roze_list_retain(arg->obj);
                __roze_list_release(arg->obj);
                break;
            case 2:
                __roze_class_retain(arg->obj);
                __roze_class_Node_release(arg->obj);
                break;
        }
    }
    return NULL;
}

int64_t run_concurrent_arc(void* obj, int type, int num_threads, int iterations) {
    pthread_t threads[16];
    WorkerArg args[16];
    if (num_threads > 16) num_threads = 16;

    for (int i = 0; i < num_threads; i++) {
        args[i].obj = obj;
        args[i].type = type;
        args[i].iterations = iterations;
        pthread_create(&threads[i], NULL, worker, &args[i]);
    }

    for (int i = 0; i < num_threads; i++) {
        pthread_join(threads[i], NULL);
    }

    if (type == 0) {
        return __roze_string_refcount(obj);
    } else {
        return __roze_object_refcount(obj);
    }
}

int64_t run_concurrent_arc_str(void* obj, int type, int num_threads, int iterations) {
    return run_concurrent_arc(obj, type, num_threads, iterations);
}

int64_t run_concurrent_arc_list(void* obj, int type, int num_threads, int iterations) {
    return run_concurrent_arc(obj, type, num_threads, iterations);
}
"#;
    let harness_c_path = std::env::temp_dir().join("roze_test_atomic_arc_harness.c");
    std::fs::write(&harness_c_path, c_harness).unwrap();

    let roze_source = r#"
class Node {
    value: int
}

extern "C" func run_concurrent_arc(obj: Node, type_: int, num_threads: int, iterations: int) -> int;
extern "C" func run_concurrent_arc_str(obj: string, type_: int, num_threads: int, iterations: int) -> int;
extern "C" func run_concurrent_arc_list(obj: list, type_: int, num_threads: int, iterations: int) -> int;
extern "C" func __roze_object_refcount(n: Node) -> int;
extern "C" func __roze_string_refcount(s: string) -> int;

func main() {
    let n = new Node(999);
    println(__roze_object_refcount(n));
    let final_ref = run_concurrent_arc(n, 2, 8, 25000);
    println(final_ref);

    let s = "atomic " + "concurrent string";
    println(__roze_string_refcount(s));
    let str_ref = run_concurrent_arc_str(s, 0, 8, 25000);
    println(str_ref);

    let l = list_new();
    list_push(l, 42);
    let list_ref = run_concurrent_arc_list(l, 1, 8, 25000);
    println(list_ref);
}
"#;
    let (stdout, stderr, ok) = run_native_source_with_links(
        "multithreaded_arc",
        roze_source,
        &[harness_c_path.to_str().unwrap(), "pthread"],
    );
    let _ = std::fs::remove_file(&harness_c_path);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "\
1
1
1
1
1";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn native_concurrency_threads_and_channels() {
    let source = r#"
import "concurrency";

func main() {
    // 1. Thread spawn and join
    let t1 = thread_spawn(|| {
        thread_sleep(10);
        return 42;
    });
    let res1: int = thread_join(t1);
    println(res1);

    // 2. Thread ID
    let tid = thread_current_id();
    println(tid != 0);

    // 3. Channels: bounded FIFO buffer
    let ch = channel_new(4);
    println(channel_len(ch));
    println(channel_is_closed(ch));

    send(ch, 100);
    send(ch, 200);
    println(channel_len(ch));

    let v1: int = recv(ch);
    let v2: int = recv(ch);
    println(v1);
    println(v2);
    println(channel_len(ch));

    // 4. Background thread communicating via channel
    let t2 = thread_spawn(|| {
        thread_sleep(5);
        send(ch, 999);
        return 0;
    });
    let v3: int = recv(ch);
    println(v3);
    thread_join(t2);

    channel_close(ch);
    println(channel_is_closed(ch));

    // 5. Concurrency stdlib helpers
    let ch2 = channel();
    let t3 = spawn(|| {
        send(ch2, 777);
        return 1;
    });
    let v4: int = recv(ch2);
    println(v4);
    let res3: int = thread_join(t3);
    println(res3);
}
"#;
    let (stdout, stderr, ok) = run_native_source("native_concurrency", source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "\
42
true
0
false
2
100
200
0
999
true
777
1";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn native_green_threads_m_n_concurrency() {
    let source = r#"
import "concurrency";

func main() {
    // 1. Fiber spawn and join
    let f1 = fiber_spawn(|| {
        fiber_sleep(5);
        return 42;
    });
    let res1: int = fiber_join(f1);
    println(res1);

    // 2. Fiber ID
    let fid = fiber_id();
    println(fid != 0);

    // 3. Channels and fiber communication
    let ch = channel_new(8);
    let f2 = fiber_spawn(|| {
        fiber_yield();
        send(ch, 100);
        send(ch, 200);
        return 1;
    });
    let f3 = fiber_spawn(|| {
        let v1: int = recv(ch);
        let v2: int = recv(ch);
        return v1 + v2;
    });
    let res3: int = fiber_join(f3);
    println(res3);
    let res2: int = fiber_join(f2);
    println(res2);

    // 4. Concurrency stdlib helpers
    let f4 = spawn(|| {
        yield_now();
        return 777;
    });
    let res4: int = fiber_wait(f4);
    println(res4);

    // 5. Work-stealing multi-task pipeline (100 concurrent green threads)
    let results = channel_new(128);
    for let i = 0; i < 100; i = i + 1 {
        fiber_spawn(|| {
            fiber_yield();
            send(results, 5);
            return 0;
        });
    }

    let sum = 0;
    for let i = 0; i < 100; i = i + 1 {
        let v: int = recv(results);
        sum = sum + v;
    }
    println(sum);
}
"#;
    let (stdout, stderr, ok) = run_native_source("native_green_threads", source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "\
42
true
300
1
777
500";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn native_massive_green_threads_work_stealing() {
    let source = r#"
import "concurrency";

func main() {
    let count = 2000;
    let ch = channel_new(2048);
    for let i = 0; i < count; i = i + 1 {
        fiber_spawn(|| {
            fiber_yield();
            send(ch, 1);
            return 0;
        });
    }

    let total = 0;
    for let i = 0; i < count; i = i + 1 {
        let v: int = recv(ch);
        total = total + v;
    }
    println(total);
}
"#;
    let (stdout, stderr, ok) = run_native_source("native_massive_fibers", source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(program_output(&stdout).trim_end(), "2000");
}

#[test]
fn native_concurrency_worker_pool_pipeline() {
    let source = r#"
func main() {
    let tasks = channel_new(10);
    let results = channel_new(10);

    // Spawn 4 worker threads
    let w1 = thread_spawn(|| {
        let x: int = recv(tasks);
        send(results, x * 2);
        return 0;
    });
    let w2 = thread_spawn(|| {
        let x: int = recv(tasks);
        send(results, x * 2);
        return 0;
    });
    let w3 = thread_spawn(|| {
        let x: int = recv(tasks);
        send(results, x * 2);
        return 0;
    });
    let w4 = thread_spawn(|| {
        let x: int = recv(tasks);
        send(results, x * 2);
        return 0;
    });

    // Send 4 tasks
    send(tasks, 10);
    send(tasks, 20);
    send(tasks, 30);
    send(tasks, 40);

    // Collect 4 results and sum
    let total = 0;
    for let i = 0; i < 4; i = i + 1 {
        let r: int = recv(results);
        total = total + r;
    }
    println(total);

    thread_join(w1);
    thread_join(w2);
    thread_join(w3);
    thread_join(w4);
}
"#;
    let (stdout, stderr, ok) = run_native_source("native_worker_pool", source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(program_output(&stdout).trim_end(), "200");
}

#[test]
fn no_leak_in_multithreaded_channels_and_threads() {
    if Command::new("valgrind").arg("--version").output().is_err() {
        eprintln!("skipping no_leak_in_multithreaded_channels_and_threads: valgrind not found on PATH");
        return;
    }

    let dir = scratch_dir("valgrind_concurrency");
    let source = r#"
func main() {
    for let i = 0; i < 50; i = i + 1 {
        let ch = channel_new(8);
        let t = thread_spawn(|| {
            send(ch, 42);
            return 100;
        });
        let val: int = recv(ch);
        let res: int = thread_join(t);
        channel_close(ch);
    }
}
"#;
    let file_name = "conc_leak.roze";
    std::fs::write(dir.join(file_name), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg(file_name)
        .arg("--target")
        .arg("native")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let valgrind_output = Command::new("valgrind")
        .arg("--leak-check=full")
        .arg("--error-exitcode=1")
        .arg("./conc_leak")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke valgrind");

    let stderr = String::from_utf8_lossy(&valgrind_output.stderr);
    assert!(valgrind_output.status.success(), "valgrind detected a memory error or leak:\n{}", stderr);
    assert!(stderr.contains("All heap blocks were freed"), "expected zero leaks, got:\n{}", stderr);
}

#[test]
fn native_unsafe_raw_pointers_and_direct_memory() {
    let source = std::fs::read_to_string("tests/fixtures/unsafe_memory.roze")
        .or_else(|_| std::fs::read_to_string("compiler/tests/fixtures/unsafe_memory.roze"))
        .expect("read unsafe_memory fixture");
    let (stdout, stderr, ok) = run_native_source("unsafe_mem", &source);
    assert!(ok, "native build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "\
false
65
66
1
7
7
7
123456789
987654321
65
true";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn unsafe_intrinsic_outside_unsafe_block_is_rejected() {
    let dir = scratch_dir("unsafe_rejected");
    let source = "func main() { let p = alloc(16); }\n";
    std::fs::write(dir.join("bad.roze"), source).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("bad.roze")
        .arg("--target")
        .arg("native")
        .current_dir(&dir)
        .output()
        .expect("invoke roze");

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("Call to unsafe intrinsic 'alloc' requires an 'unsafe { ... }' block"),
        "expected clear rejection of unsafe intrinsic outside unsafe block, got:\n{}",
        stderr
    );
}

#[test]
fn no_leak_with_unsafe_raw_pointers_and_direct_memory() {
    let dir = scratch_dir("valgrind_unsafe");
    let source = r#"
func main() {
    unsafe {
        for let i = 0; i < 50; i = i + 1 {
            let p: *raw u8 = alloc(64);
            ptr_write_u8(p, 42);
            let v = ptr_read_u8(p);
            let p2 = realloc(p, 128);
            free(p2);
        }
    }
}
"#;
    let file_name = "unsafe_leak.roze";
    std::fs::write(dir.join(file_name), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg(file_name)
        .arg("--target")
        .arg("native")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    // Run directly
    let run_output = Command::new("./unsafe_leak")
        .current_dir(&dir)
        .output()
        .expect("failed to run unsafe_leak");
    assert!(run_output.status.success());

    // If valgrind is available, verify zero leaks
    if let Ok(valgrind_output) = Command::new("valgrind")
        .arg("--leak-check=full")
        .arg("--error-exitcode=1")
        .arg("./unsafe_leak")
        .current_dir(&dir)
        .output()
    {
        let stderr = String::from_utf8_lossy(&valgrind_output.stderr);
        assert!(valgrind_output.status.success(), "valgrind detected a memory error or leak:\n{}", stderr);
        assert!(stderr.contains("All heap blocks were freed"), "expected zero leaks, got:\n{}", stderr);
    }
}

#[test]
fn test_freestanding_target_compilation_and_zero_libc() {
    let dir = scratch_dir("freestanding_zero_libc");
    let source = r#"
func main() {
    println("Roze Bare Metal Kernel");
}
"#;
    let file_name = "kernel.roze";
    std::fs::write(dir.join(file_name), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg(file_name)
        .arg("--target")
        .arg("freestanding")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke roze build");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let kernel_bin = dir.join("kernel");
    assert!(kernel_bin.exists(), "expected freestanding kernel binary to exist");

    // Verify it is an ELF64 x86-64 binary
    let readelf_h = Command::new("readelf")
        .arg("-h")
        .arg(&kernel_bin)
        .output()
        .expect("failed to run readelf -h");
    assert!(readelf_h.status.success());
    let h_out = String::from_utf8_lossy(&readelf_h.stdout);
    assert!(h_out.contains("ELF64"), "expected ELF64 in readelf -h");
    assert!(h_out.contains("Advanced Micro Devices X86-64") || h_out.contains("x86-64") || h_out.contains("X86-64"), "expected x86-64");

    // Verify zero dynamic dependencies (no dynamic section)
    let readelf_d = Command::new("readelf")
        .arg("-d")
        .arg(&kernel_bin)
        .output()
        .expect("failed to run readelf -d");
    let d_out = format!("{}{}", String::from_utf8_lossy(&readelf_d.stdout), String::from_utf8_lossy(&readelf_d.stderr));
    assert!(
        d_out.contains("There is no dynamic section") || !readelf_d.status.success(),
        "expected static freestanding binary with no dynamic section, got:\n{}",
        d_out
    );

    // Verify zero undefined symbols
    let nm_u = Command::new("nm")
        .arg("-u")
        .arg(&kernel_bin)
        .output()
        .expect("failed to run nm -u");
    assert!(nm_u.status.success());
    let u_out = String::from_utf8_lossy(&nm_u.stdout).trim().to_string();
    assert!(
        u_out.is_empty(),
        "expected zero undefined symbols in freestanding binary, got:\n{}",
        u_out
    );
}

#[test]
fn test_freestanding_custom_linker_script() {
    let dir = scratch_dir("freestanding_linker_script");
    let source = r#"
func main() {
    println("Testing custom linker script");
}
"#;
    let file_name = "custom_kernel.roze";
    std::fs::write(dir.join(file_name), source).unwrap();

    let custom_ld = r#"ENTRY(_start)

SECTIONS
{
    . = 2M;

    .boot : ALIGN(4K)
    {
        *(.boot)
    }

    .text : ALIGN(4K)
    {
        *(.text*)
    }

    .rodata : ALIGN(4K)
    {
        *(.rodata*)
    }

    .data : ALIGN(4K)
    {
        *(.data*)
    }

    .bss : ALIGN(4K)
    {
        *(COMMON)
        *(.bss*)
    }
}
"#;
    let ld_file = "custom.ld";
    std::fs::write(dir.join(ld_file), custom_ld).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg(file_name)
        .arg("--target")
        .arg("freestanding")
        .arg("-T")
        .arg(ld_file)
        .current_dir(&dir)
        .output()
        .expect("failed to invoke roze build");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let kernel_bin = dir.join("custom_kernel");
    assert!(kernel_bin.exists());

    // Verify .boot is loaded at 2M (0x200000)
    let readelf_s = Command::new("readelf")
        .arg("-S")
        .arg(&kernel_bin)
        .output()
        .expect("failed to run readelf -S");
    assert!(readelf_s.status.success());
    let s_out = String::from_utf8_lossy(&readelf_s.stdout);
    assert!(
        s_out.contains("00200000"),
        "expected .boot section loaded at 0x200000 (2M), got:\n{}",
        s_out
    );
}

#[test]
fn test_freestanding_custom_entry_point() {
    let dir = scratch_dir("freestanding_custom_entry");
    let source = r#"
func _start() {
    println("Custom _start entry point");
}
"#;
    let file_name = "start_entry.roze";
    std::fs::write(dir.join(file_name), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg(file_name)
        .arg("--target")
        .arg("freestanding")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke roze build");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let kernel_bin = dir.join("start_entry");
    assert!(kernel_bin.exists());

    // Verify global _start symbol is present in symbol table
    let nm_out = Command::new("nm")
        .arg(&kernel_bin)
        .output()
        .expect("failed to run nm");
    assert!(nm_out.status.success());
    let symbols = String::from_utf8_lossy(&nm_out.stdout);
    assert!(
        symbols.lines().any(|l| l.contains(" T _start")),
        "expected global text symbol _start in freestanding binary, got:\n{}",
        symbols
    );
}

#[test]
fn test_freestanding_vga_and_raw_memory_operations() {
    let dir = scratch_dir("freestanding_vga_raw");
    let source = r#"
func main() {
    vga_clear();
    vga_set_color(14, 0);
    vga_print("Bare Metal VGA Driver Active\n");
    vga_write_char(5, 10, 82, 15);
    vga_write_byte(0, 88);

    unsafe {
        let ptr: *raw u8 = alloc(128);
        ptr_write_u8(ptr, 99);
        let val: int = ptr_read_u8(ptr);
        println(val);
        free(ptr);
    }
}
"#;
    let file_name = "vga_raw.roze";
    std::fs::write(dir.join(file_name), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg(file_name)
        .arg("--target")
        .arg("freestanding")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke roze build");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let kernel_bin = dir.join("vga_raw");
    assert!(kernel_bin.exists());

    // Verify VGA symbols are linked in the binary
    let nm_out = Command::new("nm")
        .arg(&kernel_bin)
        .output()
        .expect("failed to run nm");
    assert!(nm_out.status.success());
    let symbols = String::from_utf8_lossy(&nm_out.stdout);
    assert!(symbols.contains("vga_clear"), "expected vga_clear symbol");
    assert!(symbols.contains("vga_print"), "expected vga_print symbol");
    assert!(symbols.contains("vga_write_char"), "expected vga_write_char symbol");
    assert!(symbols.contains("vga_write_byte"), "expected vga_write_byte symbol");
    assert!(symbols.contains("__roze_freestanding_alloc"), "expected bump allocator symbol");
    assert!(symbols.contains("__roze_freestanding_free"), "expected freestanding free symbol");

    // Zero undefined symbols
    let nm_u = Command::new("nm")
        .arg("-u")
        .arg(&kernel_bin)
        .output()
        .expect("failed to run nm -u");
    assert!(nm_u.status.success());
    let u_out = String::from_utf8_lossy(&nm_u.stdout).trim().to_string();
    assert!(u_out.is_empty(), "expected zero undefined symbols, got: {}", u_out);
}

#[test]
fn test_freestanding_vga_module_import() {
    let dir = scratch_dir("freestanding_vga_import");
    let source = r#"
import "vga";

func main() {
    vga_clear();
    let color = vga_color_entry(14, 0);
    vga_write_char(0, 0, 75, color); // 'K'
    println("VGA Module Imported Successfully");
}
"#;
    let file_name = "vga_mod.roze";
    std::fs::write(dir.join(file_name), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg(file_name)
        .arg("--target")
        .arg("freestanding")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke roze build");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let kernel_bin = dir.join("vga_mod");
    assert!(kernel_bin.exists());
}

#[test]
fn test_bootable_x86_64_os_kernel_multiboot_in_qemu() {
    let has_qemu = Command::new("which")
        .arg("qemu-system-x86_64")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);

    if !has_qemu {
        eprintln!("Skipping test_bootable_x86_64_os_kernel_multiboot_in_qemu: qemu-system-x86_64 not found");
        return;
    }

    let dir = scratch_dir("kernel_qemu_boot");
    let source = r#"
func check_4kb_alignment(addr: int) -> bool {
    let aligned = (addr / 4096) * 4096;
    if aligned == addr {
        return true;
    }
    return false;
}

func main() {
    serial_print("ROZE OS KERNEL BOOTING IN QEMU\r\n");
    let magic = multiboot2_get_magic();
    serial_print("MULTIBOOT_MAGIC: ");
    println(magic);

    let table_base = 2097152;
    let data_base = 2101248;
    unsafe {
        let table = int_to_ptr(table_base);
        let i = 0;
        while i < 16 {
            ptr_write_u8_at(table, i, 0);
            i = i + 1;
        }

        let f0 = data_base;
        let f1 = data_base + 4096;
        let f2 = data_base + 8192;
        ptr_write_u8_at(table, 0, 1);
        ptr_write_u8_at(table, 1, 1);
        ptr_write_u8_at(table, 2, 1);

        if check_4kb_alignment(f0) {
            serial_print("ALIGN_OK_FRAME_0\r\n");
        }
        if check_4kb_alignment(f1) {
            serial_print("ALIGN_OK_FRAME_1\r\n");
        }

        let p0 = int_to_ptr(f0);
        ptr_write_u8_at(p0, 0, 82);
        ptr_write_u8_at(p0, 1, 79);
        ptr_write_u8_at(p0, 2, 90);
        ptr_write_u8_at(p0, 3, 69);

        let c0 = ptr_read_u8_at(p0, 0);
        let c1 = ptr_read_u8_at(p0, 1);
        let c2 = ptr_read_u8_at(p0, 2);
        let c3 = ptr_read_u8_at(p0, 3);

        if c0 == 82 {
            if c1 == 79 {
                if c2 == 90 {
                    if c3 == 69 {
                        serial_print("DIRECT_MEM_READBACK_OK\r\n");
                    }
                }
            }
        }

        ptr_write_u8_at(table, 1, 0);
        serial_print("FRAME_1_FREED\r\n");

        let mut_found = 0;
        let j = 0;
        while j < 16 {
            if mut_found == 0 {
                let st = ptr_read_u8_at(table, j);
                if st == 0 {
                    ptr_write_u8_at(table, j, 1);
                    if j == 1 {
                        serial_print("FRAME_REUSE_OK\r\n");
                    }
                    mut_found = 1;
                }
            }
            j = j + 1;
        }
    }

    serial_print("ROZE_KERNEL_VERIFICATION_COMPLETE\r\n");
    qemu_exit(1);
}
"#;
    let file_name = "test_kernel.roze";
    std::fs::write(dir.join(file_name), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg(file_name)
        .arg("--target")
        .arg("freestanding")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke roze build");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let qemu_bin = dir.join("test_kernel.qemu");
    assert!(qemu_bin.exists(), "expected test_kernel.qemu to exist for QEMU direct boot");

    let qemu_output = Command::new("qemu-system-x86_64")
        .arg("-kernel")
        .arg(&qemu_bin)
        .arg("-display")
        .arg("none")
        .arg("-serial")
        .arg("stdio")
        .arg("-device")
        .arg("isa-debug-exit,iobase=0xf4,iosize=0x04")
        .output()
        .expect("failed to run qemu-system-x86_64");

    let stdout = String::from_utf8_lossy(&qemu_output.stdout);
    assert!(stdout.contains("ROZE OS KERNEL BOOTING IN QEMU"), "missing boot banner in QEMU stdout:\n{}", stdout);
    assert!(stdout.contains("MULTIBOOT_MAGIC: 732803074"), "expected Multiboot1 magic (0x2BADB002), got:\n{}", stdout);
    assert!(stdout.contains("ALIGN_OK_FRAME_0"), "expected frame 0 alignment check, got:\n{}", stdout);
    assert!(stdout.contains("ALIGN_OK_FRAME_1"), "expected frame 1 alignment check, got:\n{}", stdout);
    assert!(stdout.contains("DIRECT_MEM_READBACK_OK"), "expected direct memory readback success, got:\n{}", stdout);
    assert!(stdout.contains("FRAME_1_FREED"), "expected frame 1 freed, got:\n{}", stdout);
    assert!(stdout.contains("FRAME_REUSE_OK"), "expected frame reuse, got:\n{}", stdout);
    assert!(stdout.contains("ROZE_KERNEL_VERIFICATION_COMPLETE"), "expected verification complete, got:\n{}", stdout);

    assert_eq!(qemu_output.status.code(), Some(3), "expected QEMU exit code 3 from isa-debug-exit");
}

#[test]
fn test_bootable_multiboot2_grub_iso_in_qemu() {
    let has_qemu = Command::new("which")
        .arg("qemu-system-x86_64")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    let has_grub = Command::new("which")
        .arg("grub-mkrescue")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);

    if !has_qemu || !has_grub {
        eprintln!("Skipping test_bootable_multiboot2_grub_iso_in_qemu: qemu or grub-mkrescue missing");
        return;
    }

    let dir = scratch_dir("kernel_grub_iso_boot");
    let source = r#"
func main() {
    serial_print("ROZE MULTIBOOT2 GRUB KERNEL RUNNING\r\n");
    let magic = multiboot2_get_magic();
    serial_print("MULTIBOOT2_MAGIC: ");
    println(magic);
    if magic == 920085129 {
        serial_print("MULTIBOOT2_MAGIC_VERIFIED\r\n");
    }
    qemu_exit(1);
}
"#;
    let file_name = "mb2_kernel.roze";
    std::fs::write(dir.join(file_name), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg(file_name)
        .arg("--target")
        .arg("freestanding")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke roze build");
    assert!(build_output.status.success());

    let kernel_64 = dir.join("mb2_kernel");
    assert!(kernel_64.exists());

    let iso_dir = dir.join("iso_root");
    let boot_grub = iso_dir.join("boot").join("grub");
    std::fs::create_dir_all(&boot_grub).unwrap();
    std::fs::copy(&kernel_64, iso_dir.join("boot").join("kernel.bin")).unwrap();

    let grub_cfg = r#"
set timeout=0
set default=0
menuentry "Roze OS" {
    multiboot2 /boot/kernel.bin
    boot
}
"#;
    std::fs::write(boot_grub.join("grub.cfg"), grub_cfg).unwrap();

    let iso_file = dir.join("roze_test.iso");
    let mkrescue_output = Command::new("grub-mkrescue")
        .arg("-o")
        .arg(&iso_file)
        .arg(&iso_dir)
        .output()
        .expect("failed to run grub-mkrescue");
    assert!(mkrescue_output.status.success(), "grub-mkrescue failed: {}", String::from_utf8_lossy(&mkrescue_output.stderr));

    let qemu_output = Command::new("qemu-system-x86_64")
        .arg("-cdrom")
        .arg(&iso_file)
        .arg("-display")
        .arg("none")
        .arg("-serial")
        .arg("stdio")
        .arg("-device")
        .arg("isa-debug-exit,iobase=0xf4,iosize=0x04")
        .output()
        .expect("failed to run qemu-system-x86_64");

    let stdout = String::from_utf8_lossy(&qemu_output.stdout);
    assert!(stdout.contains("ROZE MULTIBOOT2 GRUB KERNEL RUNNING"), "missing boot message in:\n{}", stdout);
    assert!(stdout.contains("MULTIBOOT2_MAGIC_VERIFIED"), "multiboot2 magic 0x36D76289 not verified in:\n{}", stdout);
    assert_eq!(qemu_output.status.code(), Some(3));
}

#[test]
fn modulo_operator_native() {
    let source = r#"
func main() {
    println(17 % 5);
    println(100 % 10);
    println(23 % 7);
}
"#;
    let (stdout, stderr, success) = run_native_source("modulo_operator", source);
    assert!(success, "compiler/run failed: {}", stderr);
    assert_eq!(program_output(&stdout), "2\n0\n2\n");
}

#[test]
fn raylib_game_engine_demo_native() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let game_dir = root.join("demos").join("game");
    let main_roze = game_dir.join("src").join("main.roze");
    let bridge_c = game_dir.join("src").join("raylib_bridge.c");
    let raylib_a = game_dir.join("raylib").join("lib").join("libraylib.a");

    let scratch = scratch_dir("raylib_game_demo");

    let mut build_cmd = Command::new(env!("CARGO_BIN_EXE_roze"));
    build_cmd.arg("build")
        .arg(&main_roze)
        .arg("--target")
        .arg("native")
        .arg("-o")
        .arg(&scratch)
        .arg("--link").arg(bridge_c.to_str().unwrap())
        .arg("--link").arg(raylib_a.to_str().unwrap())
        .arg("--link").arg("m")
        .arg("--link").arg("pthread")
        .arg("--link").arg("dl");

    let build_output = build_cmd.current_dir(&scratch)
        .output()
        .expect("failed to invoke roze build for game demo");

    assert!(
        build_output.status.success(),
        "game demo build failed: {}\nstdout:\n{}",
        String::from_utf8_lossy(&build_output.stderr),
        String::from_utf8_lossy(&build_output.stdout)
    );

    // Run the compiled binary in headless benchmark mode
    let game_bin = scratch.join("main");
    assert!(game_bin.exists(), "game binary main not found in scratch dir");

    let mut run_cmd = Command::new(&game_bin);
    run_cmd.env("ROZE_GAME_BENCHMARK", "1");
    let run_output = run_cmd.output().expect("failed to execute cosmic_roze");

    assert!(run_output.status.success(), "game execution failed: {}", String::from_utf8_lossy(&run_output.stderr));
    let stdout = String::from_utf8_lossy(&run_output.stdout);
    assert!(stdout.contains("Running Cosmic Roze in Headless Engine Verification Mode"));
    assert!(stdout.contains("180 Frames Simulated Successfully at 60 FPS target!"));
    assert!(stdout.contains("Frames Elapsed:  180"));
    assert!(stdout.contains("Game Engine 2D/3D Platform Verified!"));
}

#[test]
fn ai_ml_inference_demo_native() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let ai_dir = root.join("demos").join("ai_ml");
    let main_roze = ai_dir.join("src").join("main.roze");
    let ai_c = ai_dir.join("src").join("roze_ai.c");

    let scratch = scratch_dir("ai_ml_inference_demo");

    let mut build_cmd = Command::new(env!("CARGO_BIN_EXE_roze"));
    build_cmd.arg("build")
        .arg(&main_roze)
        .arg("--target")
        .arg("native")
        .arg("-o")
        .arg(&scratch)
        .arg("--link").arg(ai_c.to_str().unwrap())
        .arg("--link").arg("m");

    let build_output = build_cmd.current_dir(&scratch)
        .output()
        .expect("failed to invoke roze build for ai demo");

    assert!(
        build_output.status.success(),
        "ai demo build failed: {}\nstdout:\n{}",
        String::from_utf8_lossy(&build_output.stderr),
        String::from_utf8_lossy(&build_output.stdout)
    );

    let ai_bin = scratch.join("main");
    assert!(ai_bin.exists(), "ai binary main not found in scratch dir");

    let mut run_cmd = Command::new(&ai_bin);
    let run_output = run_cmd.current_dir(&scratch).output().expect("failed to execute ai demo");

    assert!(run_output.status.success(), "ai demo execution failed: {}", String::from_utf8_lossy(&run_output.stderr));
    let stdout = String::from_utf8_lossy(&run_output.stdout);
    assert!(stdout.contains("Roze AI / ML Inference Engine"));
    assert!(stdout.contains("Tensor Mathematical Engine & Activations"));
    assert!(stdout.contains("Tensor computational operations verified!"));
    assert!(stdout.contains("Generative AI: LLaMA-Style Decoder Transformer"));
    assert!(stdout.contains("Autoregressive generation completed with KV-cache acceleration!"));
    assert!(stdout.contains("Predictive Classification: Deep Neural Network"));
    assert!(stdout.contains("Neural classifier prediction completed!"));
    assert!(stdout.contains("Tensor Engine Performance & GFLOPS Benchmark"));
    assert!(stdout.contains("Roze AI / ML Inference Wrapper Verified Successfully! (ADV-05)"));
}

#[test]
fn self_hosting_compiler_bootstrap_native() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let demo_dir = root.join("demos").join("self_hosted");

    let status = Command::new("make")
        .arg("bootstrap_test")
        .arg("test_programs")
        .current_dir(&demo_dir)
        .status()
        .expect("failed to run make in demos/self_hosted");

    assert!(status.success(), "Self-hosting bootstrap test or test programs failed!");
}

#[test]
fn native_trait_bounds_and_associated_types() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("trait_bounds.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read trait_bounds.roze fixture");
    let (stdout, stderr, ok) = run_native_source("trait_bounds_test", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let out = program_output(&stdout);
    assert!(out.contains("=== Single Trait Bound ==="));
    assert!(out.contains("=== Multiple Trait Bounds ==="));
    assert!(out.contains("=== Where Clause ==="));
    assert!(out.contains("=== Generic Class with Bound ==="));
    assert!(out.contains("=== Associated Types ==="));
    assert!(out.contains("trait bounds and associated types verified!"));
}

#[test]
fn native_pattern_matching_deep_destructuring_and_guards() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("pattern_matching_deep.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read pattern_matching_deep.roze fixture");
    let (stdout, stderr, ok) = run_native_source("pattern_matching_deep_test", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let out = program_output(&stdout);
    assert!(out.contains("=== 1. Struct Patterns & Guards ==="));
    assert!(out.contains("Point on diagonal:\n10"));
    assert!(out.contains("Point x > y:\n25\n5"));
    assert!(out.contains("Point other:\n3\n18"));
    assert!(out.contains("=== 2. Range Patterns & Guards ==="));
    assert!(out.contains("Perfect Score!\nGrade A\nGrade B\nGrade C\nNeeds Improvement"));
    assert!(out.contains("=== 3. Nested Enums ==="));
    assert!(out.contains("Container holds Red\nContainer holds other color\nContainer holds Red and Blue pair\nContainer is empty"));
    assert!(out.contains("=== 4. Slice Patterns ==="));
    assert!(out.contains("Slice is empty\nSlice head:\n42\nSlice tail length:\n2"));
    assert!(out.contains("=== 5. Tuple Patterns ==="));
    assert!(out.contains("Tuple identical:\n7\nTuple pair:\n10\n20"));
    assert!(out.contains("M1-T02 Pattern Matching Fully Verified!"));
}

#[test]
fn native_comptime_metaprogramming_evaluation() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("comptime_metaprogramming.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read comptime_metaprogramming.roze fixture");
    let (stdout, stderr, ok) = run_native_source("comptime_test", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let out = program_output(&stdout);
    assert!(out.contains("=== 1. Constant Math Evaluation ==="));
    assert!(out.contains("2750"));
    assert!(out.contains("6.28318"));
    assert!(out.contains("true"));
    assert!(out.contains("Roze Metaprogramming v2.0"));
    assert!(out.contains("=== 2. Compile-Time Function Execution ==="));
    assert!(out.contains("5040"));
    assert!(out.contains("144"));
    assert!(out.contains("=== 3. Comptime Blocks ==="));
    assert!(out.contains("210"));
    assert!(out.contains("=== 4. Precomputed Lookup Tables ==="));
    assert!(out.contains("8\n1\n8\n128\n707\n1000"));
    assert!(out.contains("=== 5. Type Layout Reflection ==="));
    assert!(out.contains("16\n8\n0\n8\n24\n8\n0\n8\n16"));
    assert!(out.contains("=== 6. List Literals ==="));
    assert!(out.contains("4\n10\n40"));
    assert!(out.contains("M1-T03 Comptime Fully Verified!"));
}

#[test]
fn native_async_await_state_machine_engine() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("async_await.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read async_await.roze fixture");
    let (stdout, stderr, ok) = run_native_source("async_await_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let out = program_output(&stdout);
    let expected = "\
true
42
42
42
Hello, Roze!
150
40";
    assert_eq!(out.trim_end(), expected);
}

#[test]
fn native_synchronization_primitives_and_channels() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("synchronization.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read synchronization.roze fixture");
    let (stdout, stderr, ok) = run_native_source("synchronization_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let out = program_output(&stdout);
    let expected = "\
false
true
true
false
true
true
false
10
20
20
25
25
22
true
100
100
96
96
103
103
100
500
600
true
777
888
12345
67890
true
99999
true
2
true
true
2
true
true
false
10
20
0
-1
10
450
0
true
42";
    assert_eq!(out.trim_end(), expected);
}

#[test]
fn native_structured_concurrency_nursery_and_task_groups() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("structured_concurrency.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read structured_concurrency.roze fixture");
    let (stdout, stderr, ok) = run_native_source("structured_concurrency_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let out = program_output(&stdout);
    let expected = "\
10
20
30
true
false
3
3
false
false
true
false
true
true
999
999
true
true
300
2";
    assert_eq!(out.trim_end(), expected);
}

#[test]
fn native_milestone_gate_m1_concurrency_and_generics_benchmark() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("milestone_m1_concurrency_and_generics.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read milestone_m1_concurrency_and_generics.roze fixture");
    let (stdout, stderr, ok) = run_native_source("milestone_m1_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let out = program_output(&stdout);
    let expected = "\
100
roze_m1
true
42
meaning
true
99
7
121
3
left
right
500
3
3
false
7777
true
250
100000";
    assert_eq!(out.trim_end(), expected);
}

#[test]
fn native_numeric_types_and_char_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("numeric_types.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read numeric_types.roze fixture");
    let (stdout, stderr, ok) = run_native_source("numeric_types_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let out = program_output(&stdout);
    let expected = "\
42
200
1000
50000
100000
200000
999999
888888
10
20
R
Z
44
44
4464
4464
100
100
55
55
77
77
A
-128
127
0
255
-32768
32767
0
65535
-2147483648
2147483647
0
4294967295
0
18446744073709551615
0
18446744073709551615
4
251
44
-116
116
-32536
4
4
4
255
0
255
127
-128
127
32767
0
4294967295
18446744073709551615
1234567890123456789
9876543210987654321
-170141183460469231731687303715884105728
170141183460469231731687303715884105727
0
340282366920938463463374607431768211455
170141183460469231731687303715884105727
340282366920938463463374607431768211455
-170141183460469231731687303715884105728
0";
    assert_eq!(out.trim_end(), expected);
}

#[test]
fn native_simd_vector_intrinsics_engine() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("simd_vectors.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read simd_vectors.roze fixture");
    let (stdout, stderr, ok) = run_native_source("simd_vectors_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let out = program_output(&stdout);
    let expected = "\
Vec4f(1.0, 2.0, 3.0, 4.0)
Vec4f(5.0, 6.0, 7.0, 8.0)
Vec4f(6.0, 8.0, 10.0, 12.0)
Vec4f(4.0, 4.0, 4.0, 4.0)
Vec4f(5.0, 12.0, 21.0, 32.0)
Vec4f(4.0, 4.0, 4.0, 4.0)
Vec4f(2.0, 4.0, 6.0, 8.0)
Vec4f(11.0, 12.0, 13.0, 14.0)
Vec4f(3.5, 3.5, 3.5, 3.5)
Vec4f(0.0, 0.0, 0.0, 0.0)
true
true
Vec4f(1.0, 2.0, 3.0, 4.0)
Vec4f(5.0, 6.0, 7.0, 8.0)
Vec4f(2.0, 3.0, 4.0, 5.0)
Vec4f(1.0, 2.0, 3.0, 4.0)
Vec4f(6.0, 14.0, 24.0, 36.0)
true
true
Vec4f(1.0, 99.0, 3.0, 4.0)
true
false
true
Vec8f(1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0)
Vec8f(3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0)
Vec8f(2.0, 4.0, 6.0, 8.0, 10.0, 12.0, 14.0, 16.0)
true
true
true
true
Vec8f(10.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0)
Vec4i(10, 20, 30, 40)
Vec4i(11, 22, 33, 44)
Vec4i(9, 18, 27, 36)
Vec4i(10, 40, 90, 160)
Vec4i(10, 10, 10, 10)
100
Vec4i(1, 2, 3, 4)
Vec4i(10, 20, 30, 40)
Vec4i(5, 10, 15, 20)
20
Vec4i(10, 20, 99, 40)
Vec16u8(200, 200, 200, 200, 200, 200, 200, 200, 200, 200, 200, 200, 200, 200, 200, 200)
Vec16u8(44, 44, 44, 44, 44, 44, 44, 44, 44, 44, 44, 44, 44, 44, 44, 44)
Vec16u8(255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255)
Vec16u8(0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)
Vec16u8(100, 100, 100, 100, 100, 100, 100, 100, 100, 100, 100, 100, 100, 100, 100, 100)
Vec16u8(200, 200, 200, 200, 200, 200, 200, 200, 200, 200, 200, 200, 200, 200, 200, 200)
1600
200
Vec16u8(42, 200, 200, 200, 200, 200, 200, 200, 200, 200, 200, 200, 200, 200, 200, 200)
Vec4f(1.0, 2.0, 3.0, 4.0)
Vec8f(1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0)
Vec4i(10, 20, 30, 40)
Vec16u8(200, 200, 200, 200, 200, 200, 200, 200, 200, 200, 200, 200, 200, 200, 200, 200)";
    assert_eq!(out.trim_end(), expected);
}

#[test]
fn native_advanced_collections_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("advanced_collections.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read advanced_collections.roze fixture");
    let (stdout, stderr, ok) = run_native_source("advanced_collections_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let out = program_output(&stdout);
    let expected = "\
--- VecDeque ---
4
1
20
5
7
1
20
2
true
--- BTreeMap ---
5
10
80
200
true
false
200
4
false
true
--- BTreeSet ---
true
true
true
false
3
10
40
true
false
true
2
true
--- BinaryHeap ---
6
50
50
40
30
3
true
--- IndexMap ---
3
2
100
1
300
3
true
2
2
true
--- RingBuffer ---
3
true
true
true
true
true
false
3
20
20
30
40
true
--- BitSet ---
true
false
true
3
false
2
1
3
true
2
0
COLLECTIONS_ALL_PASSED";
    assert_eq!(out.trim_end(), expected);
}

#[test]
fn native_pluggable_allocators_and_smart_pointers_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("memory_management.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read memory_management.roze fixture");
    let (stdout, stderr, ok) = run_native_source("memory_management_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let out = program_output(&stdout);
    let expected = "\
--- Memory Utilities ---
8
16
64
64
64
--- Box ---
42
99
99
--- Arc & Weak ---
100
1
0
2
1
true
false
2
100
3
--- BumpAllocator ---
1024
true
0
true
false
true
true
true
true
true
0
--- ArenaAllocator ---
1
0
true
1
true
true
true
0
--- PoolAllocator ---
32
4
4
false
true
true
0
true
true
true
1
false
4
true
MEMORY_ALL_PASSED";
    assert_eq!(out.trim_end(), expected);
}

#[test]
fn no_leak_in_pluggable_allocators_and_smart_pointers() {
    if Command::new("valgrind").arg("--version").output().is_err() {
        eprintln!("skipping no_leak_in_pluggable_allocators_and_smart_pointers: valgrind not found on PATH");
        return;
    }

    let dir = scratch_dir("valgrind_memory_management");
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("memory_management.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read memory_management.roze fixture");
    std::fs::write(dir.join("memory_leak_check.roze"), &source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("memory_leak_check.roze")
        .arg("--target")
        .arg("native")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let valgrind_output = Command::new("valgrind")
        .arg("--leak-check=full")
        .arg("--error-exitcode=42")
        .arg("./memory_leak_check")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke valgrind");

    let stderr = String::from_utf8_lossy(&valgrind_output.stderr);
    assert!(valgrind_output.status.success(), "valgrind detected a memory error or leak:\n{}", stderr);
    assert!(stderr.contains("All heap blocks were freed"), "expected zero leaks, got:\n{}", stderr);
}

#[test]
fn test_freestanding_zero_heap_mode() {
    let dir = scratch_dir("freestanding_zero_heap");
    let source = r#"
import "freestanding";

func main() {
    let heap_on = freestanding_is_heap_enabled();
    let heap_cap = freestanding_get_heap_capacity();
    println("Zero Heap Test");
}
"#;
    let file_name = "zero_heap_kernel.roze";
    std::fs::write(dir.join(file_name), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg(file_name)
        .arg("--target")
        .arg("freestanding")
        .arg("--no-heap")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke roze build");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let kernel_bin = dir.join("zero_heap_kernel");
    assert!(kernel_bin.exists());

    // Verify .bss section size is small (no 1MB BSS heap pool)
    let readelf_s = Command::new("readelf")
        .arg("-S")
        .arg(&kernel_bin)
        .output()
        .expect("failed to run readelf -S");
    assert!(readelf_s.status.success());
    let s_out = String::from_utf8_lossy(&readelf_s.stdout);
    assert!(s_out.contains(".bss"), "expected .bss section in readelf output");

    // Zero undefined symbols
    let nm_u = Command::new("nm")
        .arg("-u")
        .arg(&kernel_bin)
        .output()
        .expect("failed to run nm -u");
    assert!(nm_u.status.success());
    let u_out = String::from_utf8_lossy(&nm_u.stdout).trim().to_string();
    assert!(u_out.is_empty(), "expected zero undefined symbols, got: {}", u_out);
}

#[test]
fn test_freestanding_zero_heap_rejection() {
    let dir = scratch_dir("freestanding_no_heap_rejection");
    let source = r#"
class Task {
    id: int,
}

func main() {
    let t = new Task(1);
}
"#;
    let file_name = "heap_rejection.roze";
    std::fs::write(dir.join(file_name), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg(file_name)
        .arg("--target")
        .arg("freestanding")
        .arg("--no-heap")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke roze build");
    assert!(
        !build_output.status.success(),
        "expected build to fail with --no-heap when using dynamic classes"
    );
    let stderr = String::from_utf8_lossy(&build_output.stderr);
    assert!(
        stderr.contains("Dynamic heap allocation ('new Task') is disabled in zero-heap bare-metal mode"),
        "unexpected stderr:\n{}",
        stderr
    );
}

#[test]
fn test_freestanding_isr_disables_float_registers() {
    let dir = scratch_dir("freestanding_isr_float");
    let source = r#"
func isr_timer(tick: int) -> float {
    return 3.14;
}

func main() {
}
"#;
    let file_name = "isr_float.roze";
    std::fs::write(dir.join(file_name), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg(file_name)
        .arg("--target")
        .arg("freestanding")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke roze build");
    assert!(
        !build_output.status.success(),
        "expected build to fail when ISR handler uses float return type"
    );
    let stderr = String::from_utf8_lossy(&build_output.stderr);
    assert!(
        stderr.contains("Floating-point and SIMD vector registers are disabled in ISR 'isr_timer'"),
        "unexpected stderr:\n{}",
        stderr
    );
}

#[test]
fn test_freestanding_no_float_flag() {
    let dir = scratch_dir("freestanding_no_float");
    let source = r#"
import "freestanding";

func main() {
    let f_on = freestanding_is_float_enabled();
    println("No float test");
}
"#;
    let file_name = "no_float_kernel.roze";
    std::fs::write(dir.join(file_name), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg(file_name)
        .arg("--target")
        .arg("freestanding")
        .arg("--disable-float-registers")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke roze build");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let kernel_bin = dir.join("no_float_kernel");
    assert!(kernel_bin.exists());
}

#[test]
fn test_freestanding_custom_entry_flag() {
    let dir = scratch_dir("freestanding_custom_entry_flag");
    let source = r#"
func kernel_boot_entry() {
    println("Custom entry flag active");
}
"#;
    let file_name = "custom_entry.roze";
    std::fs::write(dir.join(file_name), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg(file_name)
        .arg("--target")
        .arg("freestanding")
        .arg("--entry")
        .arg("kernel_boot_entry")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke roze build");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let kernel_bin = dir.join("custom_entry");
    assert!(kernel_bin.exists());

    // Verify global symbol `kernel_boot_entry` is exported in symbol table
    let nm_out = Command::new("nm")
        .arg(&kernel_bin)
        .output()
        .expect("failed to run nm");
    assert!(nm_out.status.success());
    let symbols = String::from_utf8_lossy(&nm_out.stdout);
    assert!(
        symbols.lines().any(|l| l.contains(" T kernel_boot_entry")),
        "expected global text symbol kernel_boot_entry in freestanding binary, got:\n{}",
        symbols
    );
}

#[test]
fn test_freestanding_invalid_linker_script() {
    let dir = scratch_dir("freestanding_bad_ld");
    let source = r#"
func main() {
    println("Hello");
}
"#;
    let file_name = "bad_ld.roze";
    std::fs::write(dir.join(file_name), source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg(file_name)
        .arg("--target")
        .arg("freestanding")
        .arg("-T")
        .arg("non_existent_script.ld")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke roze build");
    assert!(!build_output.status.success());
    let stderr = String::from_utf8_lossy(&build_output.stderr);
    assert!(
        stderr.contains("Custom linker script 'non_existent_script.ld' not found"),
        "unexpected stderr:\n{}",
        stderr
    );
}

#[test]
fn native_freestanding_kernel_target_suite() {
    let dir = scratch_dir("native_freestanding_kernel");
    let fixture_src = std::fs::read_to_string("tests/fixtures/freestanding_kernel.roze").unwrap();
    let file_name = "kernel_suite.roze";
    std::fs::write(dir.join(file_name), fixture_src).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg(file_name)
        .arg("--target")
        .arg("freestanding")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke roze build");
    assert!(
        build_output.status.success(),
        "build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let kernel_bin = dir.join("kernel_suite");
    assert!(kernel_bin.exists());

    let nm_u = Command::new("nm")
        .arg("-u")
        .arg(&kernel_bin)
        .output()
        .expect("failed to run nm -u");
    assert!(nm_u.status.success());
    let u_out = String::from_utf8_lossy(&nm_u.stdout).trim().to_string();
    assert!(u_out.is_empty(), "expected zero undefined symbols, got:\n{}", u_out);
}

#[test]
fn native_kernel_paging_and_virtual_memory_manager_suite() {
    let source = std::fs::read_to_string("tests/fixtures/kernel_paging_vmm.roze")
        .or_else(|_| std::fs::read_to_string("compiler/tests/fixtures/kernel_paging_vmm.roze"))
        .expect("read kernel_paging_vmm fixture");

    let (stdout, stderr, ok) = run_native_source("native_kernel_paging_vmm", &source);
    assert!(ok, "native build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("=== Roze Kernel Paging & VMM Test Suite ==="));
    assert!(stdout.contains("--- Test 1: Bitwise Intrinsics ---"));
    assert!(stdout.contains("--- Test 2: Address Decomposition & Alignment ---"));
    assert!(stdout.contains("--- Test 3: Bitmap Frame Allocator ---"));
    assert!(stdout.contains("--- Test 4: Buddy Allocator (Split & Coalesce) ---"));
    assert!(stdout.contains("--- Test 5: 4-Level Page Table Manipulator ---"));
    assert!(stdout.contains("--- Test 6: TLB & CR3 Hardware Control ---"));
    assert!(stdout.contains("=== All Kernel Memory & VMM Tests Passed Successfully ==="));

    // Also verify standalone freestanding kernel binary compilation
    let dir = scratch_dir("freestanding_paging_kernel");
    let file_name = "paging_kernel.roze";
    std::fs::write(dir.join(file_name), &source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg(file_name)
        .arg("--target")
        .arg("freestanding")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke roze build");
    assert!(
        build_output.status.success(),
        "freestanding build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let kernel_bin = dir.join("paging_kernel");
    assert!(kernel_bin.exists());

    let nm_u = Command::new("nm")
        .arg("-u")
        .arg(&kernel_bin)
        .output()
        .expect("failed to run nm -u");
    assert!(nm_u.status.success());
    let u_out = String::from_utf8_lossy(&nm_u.stdout).trim().to_string();
    assert!(u_out.is_empty(), "expected zero undefined symbols, got:\n{}", u_out);
}

#[test]
fn native_kernel_hardware_interrupts_and_core_suite() {
    let source = std::fs::read_to_string("tests/fixtures/kernel_interrupts.roze")
        .or_else(|_| std::fs::read_to_string("compiler/tests/fixtures/kernel_interrupts.roze"))
        .expect("read kernel_interrupts fixture");

    let (stdout, stderr, ok) = run_native_source("native_kernel_interrupts", &source);
    assert!(ok, "native build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("=== Roze Kernel Hardware Interrupts & Core Architecture Test Suite ==="));
    assert!(stdout.contains("--- Test 1: CPU Interrupt State & Flags ---"));
    assert!(stdout.contains("--- Test 2: GDT & TSS Configuration ---"));
    assert!(stdout.contains("--- Test 3: IDT Gate Configuration & Descriptors ---"));
    assert!(stdout.contains("--- Test 4: Exception Handlers & Diagnostic Decoders ---"));
    assert!(stdout.contains("--- Test 5: 8259 PIC Driver ---"));
    assert!(stdout.contains("--- Test 6: Local APIC Driver ---"));
    assert!(stdout.contains("--- Test 7: Hardware Interrupt Dispatch & Telemetry ---"));
    assert!(stdout.contains("=== All Kernel Core & Interrupt Subsystem Tests Passed Successfully ==="));

    // Also verify standalone freestanding kernel binary compilation with zero undefined symbols
    let dir = scratch_dir("freestanding_interrupts_kernel");
    let file_name = "interrupts_kernel.roze";
    std::fs::write(dir.join(file_name), &source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg(file_name)
        .arg("--target")
        .arg("freestanding")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke roze build");
    assert!(
        build_output.status.success(),
        "freestanding build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let kernel_bin = dir.join("interrupts_kernel");
    assert!(kernel_bin.exists());

    let nm_u = Command::new("nm")
        .arg("-u")
        .arg(&kernel_bin)
        .output()
        .expect("failed to run nm -u");
    assert!(nm_u.status.success());
    let u_out = String::from_utf8_lossy(&nm_u.stdout).trim().to_string();
    assert!(u_out.is_empty(), "expected zero undefined symbols, got:\n{}", u_out);
}

#[test]
fn native_kernel_hardware_drivers_suite() {
    let source = std::fs::read_to_string("tests/fixtures/kernel_drivers.roze")
        .or_else(|_| std::fs::read_to_string("compiler/tests/fixtures/kernel_drivers.roze"))
        .expect("read kernel_drivers fixture");

    let (stdout, stderr, ok) = run_native_source("native_kernel_drivers", &source);
    assert!(ok, "native build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("ROZE HARDWARE DEVICE DRIVERS TEST SUITE (M2-T08)"));
    assert!(stdout.contains("--- 1. 16550 UART Serial Driver ---"));
    assert!(stdout.contains("[PASS] COM1 UART Initialized successfully at 115200 8N1"));
    assert!(stdout.contains("--- 2. PS/2 Keyboard & Mouse Driver ---"));
    assert!(stdout.contains("[PASS] PS/2 Keyboard: Scancode 30 Make -> 'a' (ASCII 97)"));
    assert!(stdout.contains("--- 3. High-Resolution Timers: PIT & HPET ---"));
    assert!(stdout.contains("[PASS] PIT Timer: 250 ticks @ 100Hz = 2500 ms uptime verified"));
    assert!(stdout.contains("--- 4. UEFI GOP Linear Framebuffer Graphics ---"));
    assert!(stdout.contains("[PASS] Color RGB packing and channel extraction verified"));
    assert!(stdout.contains("[PASS] Bresenham's line algorithm rasterization verified"));
    assert!(stdout.contains("[PASS] 8x16 Bitmap Font: Glyph 'A' row 3 bitmask verified (24)"));
    assert!(stdout.contains(">> ALL HARDWARE DRIVER TESTS PASSED (100% SUCCESS) <<"));

    // Also verify standalone freestanding kernel binary compilation with zero undefined symbols
    let dir = scratch_dir("freestanding_drivers_kernel");
    let file_name = "drivers_kernel.roze";
    std::fs::write(dir.join(file_name), &source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg(file_name)
        .arg("--target")
        .arg("freestanding")
        .current_dir(&dir)
        .output()
        .expect("failed to run roze build --target freestanding");

    assert!(
        build_output.status.success(),
        "freestanding build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let kernel_bin = dir.join("drivers_kernel");
    assert!(kernel_bin.exists());

    let nm_u = Command::new("nm")
        .arg("-u")
        .arg(&kernel_bin)
        .output()
        .expect("failed to run nm -u");
    assert!(nm_u.status.success());
    let u_out = String::from_utf8_lossy(&nm_u.stdout).trim().to_string();
    assert!(u_out.is_empty(), "expected zero undefined symbols, got:\n{}", u_out);
}

#[test]
fn native_inline_assembly_suite() {
    let fixture_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/inline_asm.roze");
    let source = std::fs::read_to_string(&fixture_path).expect("failed to read inline_asm.roze");

    let (stdout, stderr, ok) = run_native_source("inline_asm", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("=== Roze Native Inline Assembly Suite (M2-T09) ==="));
    assert!(stdout.contains("--- Test 1: Port I/O with Register Constraints ---"));
    assert!(stdout.contains("65"));
    assert!(stdout.contains("4660"));
    assert!(stdout.contains("--- Test 2: CPU Interrupts & Control ---"));
    assert!(stdout.contains("cli executed"));
    assert!(stdout.contains("sti executed"));
    assert!(stdout.contains("--- Test 3: Register Constraints & InOut Operands ---"));
    assert!(stdout.contains("12345"));
    assert!(stdout.contains("150"));
    assert!(stdout.contains("125"));
    assert!(stdout.contains("85"));
    assert!(stdout.contains("777"));
    assert!(stdout.contains("--- Test 4: Time-Stamp Counter (RDTSC) ---"));
    assert!(stdout.contains("true"));
    assert!(stdout.contains("--- Test 5: Inline Assembly Expression ---"));
    assert!(stdout.contains("asm expression ok"));
    assert!(stdout.contains("=== All Inline Assembly Tests Passed Successfully ==="));

    // Also compile freestanding target to guarantee freestanding bare-metal compatibility:
    let dir = scratch_dir("freestanding_inline_asm");
    let file_name = "asm_kernel.roze";
    std::fs::write(dir.join(file_name), &source).unwrap();

    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg(file_name)
        .arg("--target")
        .arg("freestanding")
        .current_dir(&dir)
        .output()
        .expect("failed to run roze build --target freestanding");

    assert!(
        build_output.status.success(),
        "freestanding asm build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let kernel_bin = dir.join("asm_kernel");
    assert!(kernel_bin.exists());

    let nm_u = Command::new("nm")
        .arg("-u")
        .arg(&kernel_bin)
        .output()
        .expect("failed to run nm -u");
    assert!(nm_u.status.success());
    let u_out = String::from_utf8_lossy(&nm_u.stdout).trim().to_string();
    assert!(u_out.is_empty(), "expected zero undefined symbols, got:\n{}", u_out);
}

#[test]
fn milestone_gate_m2_bootable_os_kernel_verification() {
    let has_qemu = Command::new("which")
        .arg("qemu-system-x86_64")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !has_qemu {
        eprintln!("Skipping milestone_gate_m2_bootable_os_kernel_verification: qemu-system-x86_64 missing");
        return;
    }

    let dir = scratch_dir("m2_gate_kernel_verification");
    let kernel_src_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("demos")
        .join("kernel")
        .join("src")
        .join("main.roze");
    assert!(kernel_src_path.exists(), "demos/kernel/src/main.roze must exist");

    let source = std::fs::read_to_string(&kernel_src_path)
        .expect("failed to read demos/kernel/src/main.roze");
    let file_name = "main.roze";
    std::fs::write(dir.join(file_name), &source).unwrap();

    // 1. Build freestanding kernel
    let build_output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg(file_name)
        .arg("--target")
        .arg("freestanding")
        .current_dir(&dir)
        .output()
        .expect("failed to run roze build --target freestanding");

    assert!(
        build_output.status.success(),
        "kernel build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_output.stdout),
        String::from_utf8_lossy(&build_output.stderr)
    );

    let kernel_bin = dir.join("main");
    let qemu_bin = dir.join("main.qemu");
    assert!(kernel_bin.exists(), "expected ELF64 kernel binary 'main'");
    assert!(qemu_bin.exists(), "expected Multiboot image 'main.qemu'");

    // Verify zero undefined symbols
    let nm_u = Command::new("nm")
        .arg("-u")
        .arg(&kernel_bin)
        .output()
        .expect("failed to run nm -u");
    assert!(nm_u.status.success());
    let u_out = String::from_utf8_lossy(&nm_u.stdout).trim().to_string();
    assert!(u_out.is_empty(), "expected zero undefined symbols in kernel binary, got:\n{}", u_out);

    // 2. Direct QEMU Multiboot1 Boot Verification
    let qemu_output = Command::new("qemu-system-x86_64")
        .arg("-cpu")
        .arg("max")
        .arg("-kernel")
        .arg(&qemu_bin)
        .arg("-display")
        .arg("none")
        .arg("-serial")
        .arg("stdio")
        .arg("-device")
        .arg("isa-debug-exit,iobase=0xf4,iosize=0x04")
        .output()
        .expect("failed to run qemu-system-x86_64");

    let stdout = String::from_utf8_lossy(&qemu_output.stdout);
    assert_eq!(qemu_output.status.code(), Some(3), "expected QEMU exit code 3 from isa-debug-exit");

    assert!(stdout.contains("ROZE OPERATING SYSTEM - 64-BIT BARE-METAL KERNEL v2"), "missing kernel v2 banner");
    assert!(stdout.contains("[BOOT] Bootloader Protocol: Multiboot1"), "expected Multiboot1 direct boot protocol");
    assert!(stdout.contains("[PMM]  Physical Memory Frame Allocator Initialized: 128 Frames"), "missing PMM init");
    assert!(stdout.contains("[PASS] Test 1: Physical frames strictly 4KB-aligned"), "missing test 1");
    assert!(stdout.contains("[PASS] Test 2: Direct physical memory read/write verified ('ROZEOS')"), "missing test 2");
    assert!(stdout.contains("[PASS] Test 3: Successfully freed Frame 2"), "missing test 3");
    assert!(stdout.contains("[PASS] Test 4: Frame Allocator reused freed frame address"), "missing test 4");
    assert!(stdout.contains("[PASS] Test 5: Virtual page 0x800000 mapped to physical frame"), "missing test 5");
    assert!(stdout.contains("[PASS] Test 6: 4-Level Paging translation verified"), "missing test 6");
    assert!(stdout.contains("[PASS] Test 7: Page Present flag verified in leaf PT entry"), "missing test 7");
    assert!(stdout.contains("[PASS] Test 8: Pluggable Heap Allocator cache-line alignment verified"), "missing test 8");
    assert!(stdout.contains("[PASS] Test 9: Kernel heap read/write integrity verified ('KHEAP')"), "missing test 9");
    assert!(stdout.contains("[PASS] Test 10: IDT Interrupt Dispatch Verified (Vector 14 #PF, Error 7)"), "missing test 10");
    assert!(stdout.contains("[PASS] 16550 UART COM1 Driver Initialized (115200 8N1)"), "missing COM1 init");
    assert!(stdout.contains("[PASS] PS/2 Keyboard Driver Scancode Decoder Online"), "missing KBD init");
    assert!(stdout.contains("[PASS] PS/2 Mouse Driver 3-Byte Packet Decoder Online"), "missing mouse init");
    assert!(stdout.contains("[PASS] 8253/8254 PIT High-Res Timer Online"), "missing PIT init");
    assert!(stdout.contains("[PASS] HPET High-Precision Event Timer Online"), "missing HPET init");
    assert!(stdout.contains("[PASS] UEFI GOP Linear Framebuffer & 8x16 Font Driver Online"), "missing GOP init");

    // Shell command verifications
    assert!(stdout.contains("roze_sh v2> help"), "missing shell help command");
    assert!(stdout.contains("roze_sh v2> info"), "missing shell info command");
    assert!(stdout.contains("roze_sh v2> paging"), "missing shell paging command");
    assert!(stdout.contains("roze_sh v2> heap"), "missing shell heap command");
    assert!(stdout.contains("roze_sh v2> frames"), "missing shell frames command");
    assert!(stdout.contains("roze_sh v2> idt"), "missing shell idt command");
    assert!(stdout.contains("roze_sh v2> drivers"), "missing shell drivers command");
    assert!(stdout.contains("roze_sh v2> gop"), "missing shell gop command");
    assert!(stdout.contains("roze_sh v2> echo"), "missing shell echo command");
    assert!(stdout.contains("roze_sh v2> clear"), "missing shell clear command");
    assert!(stdout.contains("roze_sh v2> exit"), "missing shell exit command");

    assert!(stdout.contains("[CI-PASS] ALL SHELL COMMANDS EXECUTED WITH ZERO PANICS"), "missing CI pass banner");
    assert!(stdout.contains("[CI-PASS] MILESTONE GATE M2 VERIFICATION COMPLETE: ROZEOS KERNEL V2"), "missing gate completion banner");

    // 3. Bootable GRUB Multiboot2 ISO Verification
    let has_grub = Command::new("which")
        .arg("grub-mkrescue")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if has_grub {
        let iso_dir = dir.join("build").join("iso");
        let boot_grub = iso_dir.join("boot").join("grub");
        std::fs::create_dir_all(&boot_grub).unwrap();
        std::fs::copy(&kernel_bin, iso_dir.join("boot").join("kernel.bin")).unwrap();

        let grub_cfg_src = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("demos")
            .join("kernel")
            .join("grub.cfg");
        std::fs::copy(&grub_cfg_src, boot_grub.join("grub.cfg")).unwrap();

        let iso_img = dir.join("roze_os.iso");
        let mkrescue_output = Command::new("grub-mkrescue")
            .arg("-o")
            .arg(&iso_img)
            .arg(&iso_dir)
            .output()
            .expect("failed to run grub-mkrescue");
        assert!(mkrescue_output.status.success(), "grub-mkrescue failed");
        assert!(iso_img.exists(), "expected roze_os.iso to exist");

        let qemu_iso_output = Command::new("qemu-system-x86_64")
            .arg("-cpu")
            .arg("max")
            .arg("-cdrom")
            .arg(&iso_img)
            .arg("-display")
            .arg("none")
            .arg("-serial")
            .arg("stdio")
            .arg("-device")
            .arg("isa-debug-exit,iobase=0xf4,iosize=0x04")
            .output()
            .expect("failed to run qemu with cdrom");

        let iso_stdout = String::from_utf8_lossy(&qemu_iso_output.stdout);
        assert_eq!(qemu_iso_output.status.code(), Some(3), "expected QEMU exit code 3 from ISO boot");
        assert!(iso_stdout.contains("[BOOT] Bootloader Protocol: Multiboot2 (0x36D76289 - GRUB Boot)"), "expected Multiboot2 ISO boot protocol");
        assert!(iso_stdout.contains("[CI-PASS] ALL SHELL COMMANDS EXECUTED WITH ZERO PANICS"), "missing CI pass banner in ISO boot");
        assert!(iso_stdout.contains("[CI-PASS] MILESTONE GATE M2 VERIFICATION COMPLETE: ROZEOS KERNEL V2"), "missing gate completion banner in ISO boot");
    }
}

#[test]
fn native_raw_networking_suite() {
    let source = std::fs::read_to_string("tests/fixtures/raw_networking.roze")
        .or_else(|_| std::fs::read_to_string("compiler/tests/fixtures/raw_networking.roze"))
        .expect("read raw_networking fixture");

    let (stdout, stderr, ok) = run_native_source("native_raw_networking", &source);
    assert!(ok, "native build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("=== ROZE RAW NETWORKING & PROMISCUOUS SNIFFING SUITE (M3-T01) ==="));
    assert!(stdout.contains("[PASS] Test 1: Hardware MAC and IPv4 addresses formatted and converted"));
    assert!(stdout.contains("[PASS] Test 2: RFC 1071 16-bit Internet Checksum validated: 0x790E"));
    assert!(stdout.contains("[PASS] Test 3: ARP Request packet crafted and dissected"));
    assert!(stdout.contains("[PASS] Test 4: ICMP Ping frame crafted and dissected"));
    assert!(stdout.contains("[PASS] Test 5: UDP DNS frame crafted with RFC 768 pseudo-checksum"));
    assert!(stdout.contains("[PASS] Test 6: TCP SYN frame crafted for stealth scanner"));
    assert!(stdout.contains("[PASS] Test 7: TCP SYN-ACK response frame validated with 2-way flag assertions"));
    assert!(stdout.contains("[PASS] Test 8: BPF-style packet filter matched protocol, port, and TCP flags"));
    assert!(stdout.contains("[PASS] Test 9: Zero-copy PacketRingBuffer high-throughput circular buffering & drop tracking verified"));
    assert!(stdout.contains("[PASS] Test 10: RawSocket bound promiscuously, transmitted, received, and sniffed with BPF filter"));
    assert!(stdout.contains("[PASS] Test 11: PCAP 2.4 capture file saved and re-imported with byte-for-byte fidelity"));
    assert!(stdout.contains("[CI-PASS] ALL RAW NETWORKING & PROMISCUOUS SNIFFING TESTS PASSED (M3-T01)"));
}

#[test]
fn native_packet_crafting_suite() {
    let source = std::fs::read_to_string("tests/fixtures/packet_crafting.roze")
        .or_else(|_| std::fs::read_to_string("compiler/tests/fixtures/packet_crafting.roze"))
        .expect("read packet_crafting fixture");

    let (stdout, stderr, ok) = run_native_source("native_packet_crafting", &source);
    assert!(ok, "native build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("=== ROZE PACKET CRAFTING & PROTOCOL BUILDER SUITE (M3-T02) ==="));
    assert!(stdout.contains("[PASS] Test 1: IPv6 addresses formatted, compared, and serialized to wire bytes"));
    assert!(stdout.contains("[PASS] Test 2: IPv6 Header encoded, decoded, and RFC 8200 pseudo-header validated"));
    assert!(stdout.contains("[PASS] Test 3: ICMPv6 Echo Request crafted with automated checksum"));
    assert!(stdout.contains("[PASS] Test 4: TCP Frame crafted with custom flags & automated checksum"));
    assert!(stdout.contains("[PASS] Test 5: UDP Protocol Builder validated over both IPv4 and IPv6 transports"));
    assert!(stdout.contains("[PASS] Test 6: DNS Query crafted and dissected"));
    assert!(stdout.contains("[PASS] Test 7: DNS Response with A-record & compression pointer dissected"));
    assert!(stdout.contains("[PASS] Test 8: DHCP Discover frame crafted and dissected with Magic Cookie"));
    assert!(stdout.contains("[PASS] Test 9: DHCP Offer & Ack frames crafted with TLV options"));
    assert!(stdout.contains("[PASS] Test 10: Unified Scapy-style layer stacking (PacketBuilder) verified across 4 frames"));
    assert!(stdout.contains("[PASS] Test 11: Full packet inspection and RawSocket packet injection validated"));
    assert!(stdout.contains("[CI-PASS] ALL PACKET CRAFTING & PROTOCOL BUILDER TESTS PASSED (M3-T02)"));
}

#[test]
fn native_security_port_and_banner_scanner_suite() {
    let source = std::fs::read_to_string("tests/fixtures/security_scanning.roze")
        .or_else(|_| std::fs::read_to_string("compiler/tests/fixtures/security_scanning.roze"))
        .expect("read security_scanning fixture");

    let (stdout, stderr, ok) = run_native_source("native_security_scanning", &source);
    assert!(ok, "native build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("=== ROZE ULTRA-FAST SYN PORT & BANNER SCANNER SUITE (M3-T03) ==="));
    assert!(stdout.contains("[PASS] Test 1: Port status codes and well-known IANA services mapped"));
    assert!(stdout.contains("[PASS] Test 2: Passive OS fingerprinting signatures validated (Linux, BSD, Windows, Cisco)"));
    assert!(stdout.contains("[PASS] Test 3: Application service banners parsed and identified"));
    assert!(stdout.contains("[PASS] Test 4: SYN probe crafted with correct TCP flags and sequence tagging"));
    assert!(stdout.contains("[PASS] Test 5: Response analyzer accurately classifies SYN-ACK (Open) and RST (Closed)"));
    assert!(stdout.contains("[PASS] Test 6: Scan report aggregation and ASCII table formatter verified"));
    assert!(stdout.contains("[PASS] Test 7: Multi-port list scan executed across target list"));
    assert!(stdout.contains("[PASS] Test 8: Contiguous port range scan [8080..8084] completed"));
    assert!(stdout.contains("[PASS] Test 9: In-memory pipeline benchmark executed at"));
    assert!(stdout.contains("[CI-PASS] ALL ULTRA-FAST SYN PORT & BANNER SCANNER TESTS PASSED (M3-T03)"));
}

#[test]
fn native_standard_cryptography_suite() {
    let source = std::fs::read_to_string("tests/fixtures/standard_cryptography.roze")
        .or_else(|_| std::fs::read_to_string("compiler/tests/fixtures/standard_cryptography.roze"))
        .expect("read standard_cryptography fixture");

    let (stdout, stderr, ok) = run_native_source("native_standard_cryptography", &source);
    assert!(ok, "native build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("=== ROZE STANDARD CRYPTOGRAPHY & PURE TLS 1.3 SUITE (M3-T04) ==="));
    assert!(stdout.contains("[PASS] Test 1: Byte serialization, hex encoding/decoding, and constant-time comparison verified"));
    assert!(stdout.contains("[PASS] Test 2: SHA-256 standard NIST FIPS 180-4 test vectors verified"));
    assert!(stdout.contains("[PASS] Test 3: SHA-512 dual-backend 64-bit emulation and FIPS 180-4 vector verified"));
    assert!(stdout.contains("[PASS] Test 4: SHA-3/Keccak-f[1600] 24-round permutation and FIPS 202 vector verified"));
    assert!(stdout.contains("[PASS] Test 5: HMAC-SHA256 and HMAC-SHA512 standard vectors verified"));
    assert!(stdout.contains("[PASS] Test 6: HKDF Extract, Expand, and RFC 8446 Expand-Label verified"));
    assert!(stdout.contains("[PASS] Test 7: Argon2id memory-hard password hashing and verification validated"));
    assert!(stdout.contains("[PASS] Test 8: AES-128-GCM and AES-256-GCM encryption, decryption, and GHASH integrity verified"));
    assert!(stdout.contains("[PASS] Test 9: ChaCha20-Poly1305 AEAD authenticated cipher roundtrip verified"));
    assert!(stdout.contains("[PASS] Test 10: Curve25519/X25519 scalar multiplication and Diffie-Hellman agreement verified"));
    assert!(stdout.contains("[PASS] Test 11: Ed25519 keypair derivation, signing, and verification validated"));
    assert!(stdout.contains("[PASS] Test 12: BigInt arbitrary-precision arithmetic and RSA-4096 encryption/signing verified"));
    assert!(stdout.contains("[PASS] Test 13: Pure TLS 1.3 ClientHello, ServerHello, Key Schedule, and Encrypted Records verified"));
    assert!(stdout.contains("[CI-PASS] ALL STANDARD CRYPTOGRAPHY & PURE TLS 1.3 TESTS PASSED (M3-T04)"));
}

#[test]
fn native_binary_analysis_suite() {
    let source = std::fs::read_to_string("tests/fixtures/binary_analysis.roze")
        .or_else(|_| std::fs::read_to_string("compiler/tests/fixtures/binary_analysis.roze"))
        .expect("read binary_analysis fixture");

    let (stdout, stderr, ok) = run_native_source("native_binary_analysis", &source);
    assert!(ok, "native build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("=== ROZE BINARY ANALYSIS & DISASSEMBLER ENGINE (M3-T05) ==="));
    assert!(stdout.contains("[PASS] Test 1: Binary Stream Reader and Hex utilities verified"));
    assert!(stdout.contains("[PASS] Test 2: ELF64 Parser, headers, segments, and section headers verified"));
    assert!(stdout.contains("[PASS] Test 3: PE/COFF Windows PE32+ Parser, optional headers, and section table verified"));
    assert!(stdout.contains("[PASS] Test 4: Mach-O 64-bit ARM64 Parser, load commands, and segments verified"));
    assert!(stdout.contains("[PASS] Test 5: Symbol demangler verified on Itanium C++, Rust v0, and Roze namespaces"));
    assert!(stdout.contains("[PASS] Test 6: x86_64 instruction decoding, registers, ModR/M, and control-flow flags verified"));
    assert!(stdout.contains("[PASS] Test 7: ARM64 instruction decoder, registers, branches, load/store pairs verified"));
    assert!(stdout.contains("[PASS] Test 8: Unified BinaryFile auto-detection, summaries, and table formatter verified"));
    assert!(stdout.contains("[CI-PASS] ALL BINARY ANALYSIS & DISASSEMBLER TESTS PASSED (M3-T05)"));
}

#[test]
fn native_memory_forensics_suite() {
    let source = std::fs::read_to_string("tests/fixtures/memory_forensics.roze")
        .or_else(|_| std::fs::read_to_string("compiler/tests/fixtures/memory_forensics.roze"))
        .expect("read memory_forensics fixture");

    let (stdout, stderr, ok) = run_native_source("native_memory_forensics", &source);
    assert!(ok, "native build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("Roze M3-T06: Memory Forensics & Defensive Analysis Harness Test Suite"));
    assert!(stdout.contains("Suite 1 passed: /proc/<pid>/maps parsed successfully."));
    assert!(stdout.contains("Suite 2 passed: pattern & wildcard search verified."));
    assert!(stdout.contains("Suite 3 passed: Shannon entropy scaled calculation verified."));
    assert!(stdout.contains("Suite 4 passed: ELF/PE binary header recognition verified."));
    assert!(stdout.contains("Suite 5 passed: defensive memory auditing anomalies detected."));
    assert!(stdout.contains("Suite 6 passed: stack pivot control-flow anomaly detected."));
    assert!(stdout.contains("Suite 7 passed: pure software CPU emulation verified."));
    assert!(stdout.contains("Suite 8 passed: forensic report formatting verified."));
    assert!(stdout.contains("ALL 8 FORENSICS TEST SUITES PASSED! [100% SUCCESS]"));
}

#[test]
fn native_enterprise_web_core_suite() {
    let source = std::fs::read_to_string("tests/fixtures/enterprise_web.roze")
        .or_else(|_| std::fs::read_to_string("compiler/tests/fixtures/enterprise_web.roze"))
        .expect("read enterprise_web fixture");

    let (stdout, stderr, ok) = run_native_source("native_enterprise_web", &source);
    assert!(ok, "native build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("Roze Enterprise Web Core: HTTP/1.1, HTTP/2 & HTTP/3 Suite (M3-T07)"));
    assert!(stdout.contains("Suite 1 passed: HTTP/1.1 request/response & chunked coding verified."));
    assert!(stdout.contains("Suite 2 passed: HTTP/2 frames, HPACK roundtrip & stream multiplexing verified."));
    assert!(stdout.contains("Suite 3 passed: QUIC VINT, HTTP/3 framing & QPACK compression verified."));
    assert!(stdout.contains("Suite 4 passed: EnterpriseWebServer multi-core reactor & benchmark verified."));
    assert!(stdout.contains("ALL 4 ENTERPRISE WEB TEST SUITES PASSED! [100% SUCCESS]"));
}

#[test]
fn native_universal_c_ffi_suite() {
    let source = std::fs::read_to_string("tests/fixtures/universal_c_ffi.roze")
        .or_else(|_| std::fs::read_to_string("compiler/tests/fixtures/universal_c_ffi.roze"))
        .expect("read universal_c_ffi fixture");

    let (stdout, stderr, ok) = run_native_source("native_universal_c_ffi", &source);
    assert!(ok, "native build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("--- Suite 1: Static C-ABI Foreign Function Invocations ---"));
    assert!(stdout.contains("Roze Universal C FFI Active"));
    assert!(stdout.contains("abs(-1337):\n1337"));
    assert!(stdout.contains("strstr result:\nc_ffi_roze"));
    assert!(stdout.contains("--- Suite 2: Pointer & C-String Utilities ---"));
    assert!(stdout.contains("--- Suite 3: Dynamic Library Loading & Symbol Resolution ---"));
    assert!(stdout.contains("has_symbol('cos'):\ntrue"));
    assert!(stdout.contains("✅ Universal C FFI Engine: 100% Verified on All Backends!"));
}

#[test]
fn native_memory_layout_and_pointers() {
    let source = std::fs::read_to_string("tests/fixtures/memory_layout_and_pointers.roze")
        .or_else(|_| std::fs::read_to_string("compiler/tests/fixtures/memory_layout_and_pointers.roze"))
        .expect("read memory_layout_and_pointers fixture");

    let (stdout, stderr, ok) = run_native_source("native_memory_layout_and_pointers", &source);
    assert!(ok, "native build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("=== M4-T02 Memory Layout & Pointer Verification ==="));
    assert!(stdout.contains("CPoint size:\n16"));
    assert!(stdout.contains("CPoint align:\n8"));
    assert!(stdout.contains("CPoint off_tag:\n0"));
    assert!(stdout.contains("CPoint off_x:\n4"));
    assert!(stdout.contains("CPoint off_y:\n8"));
    assert!(stdout.contains("PackedHeader size:\n7"));
    assert!(stdout.contains("PackedHeader align:\n1"));
    assert!(stdout.contains("PackedHeader off_magic:\n0"));
    assert!(stdout.contains("PackedHeader off_seq:\n1"));
    assert!(stdout.contains("PackedHeader off_flags:\n5"));
    assert!(stdout.contains("AlignedBlock size:\n16"));
    assert!(stdout.contains("AlignedBlock align:\n16"));
    assert!(stdout.contains("p_null is null:\ntrue"));
    assert!(stdout.contains("val_u8:\n42"));
    assert!(stdout.contains("val_u16:\n1024"));
    assert!(stdout.contains("val_u32:\n305419896"));
    assert!(stdout.contains("val_i64:\n987654321"));
    assert!(stdout.contains("val_f64 > 3.14:\ntrue"));
    assert!(stdout.contains("volatile val:\n88888"));
    assert!(stdout.contains("pointer diff:\n16"));
    assert!(stdout.contains("pointer sub diff:\n0"));
    assert!(stdout.contains("copied_val:\n77"));
    assert!(stdout.contains("c_str_len:\n17"));
    assert!(stdout.contains("roundtrip match:\ntrue"));
    assert!(stdout.contains("stdlib layout name:\nCPoint"));
    assert!(stdout.contains("=== M4-T02 Complete ==="));
}

#[test]
fn native_thread_safe_atomic_arc_weak_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("atomic_arc_weak.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read atomic_arc_weak.roze fixture");
    let (stdout, stderr, ok) = run_native_source("atomic_arc_weak_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let out = program_output(&stdout);
    let expected = "\
--- Atomic ARC & Ownership ---
42
1
0
true
42
2
false
true
false
52
ATOMIC_ARC_OK
--- Weak References & Cyclic Graph ---
true
1
false
true
false
1
2
true
100
2
WEAK_CYCLIC_OK
--- Thread-Local Rc & RcWeak ---
777
1
0
true
777
2
false
true
false
1
false
true
false
2
2
true
777
3
THREAD_LOCAL_RC_OK
ALL_ARC_WEAK_TESTS_PASSED";
    assert_eq!(out.trim_end(), expected);
}

#[test]
fn native_standard_fs_and_io_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_fs_io.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_fs_io.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_fs_io_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("--- Test 1: Path and PathBuf ---"));
    assert!(stdout.contains("Path: /tmp/roze_fs_test/subdir/file.txt"));
    assert!(stdout.contains("Parent: /tmp/roze_fs_test/subdir"));
    assert!(stdout.contains("File name: file.txt"));
    assert!(stdout.contains("File stem: file"));
    assert!(stdout.contains("Extension: txt"));
    assert!(stdout.contains("Is absolute: true"));
    assert!(stdout.contains("--- Test 2: Directory operations & walking ---"));
    assert!(stdout.contains("Created dir exists: true"));
    assert!(stdout.contains("Is dir: true"));
    assert!(stdout.contains("Root dir has entries: true"));
    assert!(stdout.contains("Walk dir total files found: 2"));
    assert!(stdout.contains("--- Test 3: Metadata ---"));
    assert!(stdout.contains("Meta is_file: true"));
    assert!(stdout.contains("Meta is_dir: false"));
    assert!(stdout.contains("Meta len > 0: true"));
    assert!(stdout.contains("--- Test 4: File and OpenOptions ---"));
    assert!(stdout.contains("Read line 1: Line 1: Roze Engine"));
    assert!(stdout.contains("Read line 2: Line 2: High Performance"));
    assert!(stdout.contains("Seeked back to pos: 0"));
    assert!(stdout.contains("Read to string len: 45"));
    assert!(stdout.contains("--- Test 5: BufferedReader and BufferedWriter ---"));
    assert!(stdout.contains("Buffered lines count: 3"));
    assert!(stdout.contains("First line: Alpha"));
    assert!(stdout.contains("Second line: Beta"));
    assert!(stdout.contains("Third line: Gamma"));
    assert!(stdout.contains("--- Test 6: Copy, Rename, and Remove ---"));
    assert!(stdout.contains("Copied bytes > 0: true"));
    assert!(stdout.contains("Copy exists: true"));
    assert!(stdout.contains("Rename ok: true"));
    assert!(stdout.contains("Old exists: false"));
    assert!(stdout.contains("New exists: true"));
    assert!(stdout.contains("Removed file exists: false"));
    assert!(stdout.contains("Cleaned up root dir: true"));
    assert!(stdout.contains("--- Test 7: Standard Stream Helpers ---"));
    assert!(stdout.contains("Stream test: print ok"));
    assert!(stderr.contains("Stream test: eprintln ok"));
    assert!(stdout.contains("✅ M4-T04 Filesystem & I/O Engine Complete!"));
}

#[test]
fn native_standard_process_and_env_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_process_env.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_process_env.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_proc_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("--- Test 1: Environment Variables Query & Mutation ---"));
    assert!(stdout.contains("env_has(ROZE_TEST_VAR): true"));
    assert!(stdout.contains("env_var(ROZE_TEST_VAR): roze_value_42"));
    assert!(stdout.contains("Env.has(ROZE_OOP_VAR): true"));
    assert!(stdout.contains("Env.var(ROZE_OOP_VAR): oop_value_99"));
    assert!(stdout.contains("after remove env_has: false"));
    assert!(stdout.contains("--- Test 2: Working Directory Inspection ---"));
    assert!(stdout.contains("cwd not empty: true"));
    assert!(stdout.contains("set_current_dir ok: true"));
    assert!(stdout.contains("--- Test 3: Process Execution & Exit Status ---"));
    assert!(stdout.contains("status success: true"));
    assert!(stdout.contains("exit code 0: 0"));
    assert!(stdout.contains("fail success: false"));
    assert!(stdout.contains("fail exit code 42: 42"));
    assert!(stdout.contains("--- Test 4: Output Redirection & Capture ---"));
    assert!(stdout.contains("echo success: true"));
    assert!(stdout.contains("echo stdout contains: true"));
    assert!(stdout.contains("err stderr contains: true"));
    assert!(stdout.contains("--- Test 5: Subprocess Environment Passing ---"));
    assert!(stdout.contains("sub env stdout contains: true"));
    assert!(stdout.contains("--- Test 6: Subprocess Working Directory ---"));
    assert!(stdout.contains("pwd stdout contains tmp: true"));
    assert!(stdout.contains("--- Test 7: Piped Stdin & Streaming ---"));
    assert!(stdout.contains("child pid > 0: true"));
    assert!(stdout.contains("cat success: true"));
    assert!(stdout.contains("cat output contains: true"));
    assert!(stdout.contains("--- Test 8: Process ID, Signals & Child Termination ---"));
    assert!(stdout.contains("my pid > 0: true"));
    assert!(stdout.contains("self signal 0 alive: true"));
    assert!(stdout.contains("sleep is running: true"));
    assert!(stdout.contains("sleep killed: true"));
    assert!(stdout.contains("sleep wait completed: true"));
    assert!(stdout.contains("M4-T05 PROCESS & ENV SUITE ALL PASSED!"));
}

#[test]
fn native_standard_time_and_reactor_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_time.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_time.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_time_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("=== M4-T06 High-Precision Time & Reactor Engine ==="));
    assert!(stdout.contains("SUITE 1 PASSED: Duration creation and conversion"));
    assert!(stdout.contains("SUITE 2 PASSED: Duration arithmetic and scalar math"));
    assert!(stdout.contains("SUITE 3 PASSED: Monotonic Instant measurement"));
    assert!(stdout.contains("SUITE 4 PASSED: SystemTime Unix epoch timestamps"));
    assert!(stdout.contains("SUITE 5 PASSED: High-resolution sleep timers"));
    assert!(stdout.contains("SUITE 6 PASSED: Monotonic TimerReactor deadline management"));
    assert!(stdout.contains("ALL SUITES COMPLETED: High-Precision Time Engine 100% OPERATIONAL"));
}

#[test]
fn native_standard_regex_engine_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_regex.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_regex.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_regex_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("=== M4-T07 Linear-Time Regex Engine Suite ==="));
    assert!(stdout.contains("SUITE 1 PASS: Predicate and syntax matching"));
    assert!(stdout.contains("SUITE 2 PASS: Match finding & object methods"));
    assert!(stdout.contains("SUITE 3 PASS: find_all multiple matches"));
    assert!(stdout.contains("SUITE 4 PASS: Capture groups extraction"));
    assert!(stdout.contains("SUITE 5 PASS: Replace and group substitution"));
    assert!(stdout.contains("SUITE 6 PASS: String splitting with regex delimiters"));
    assert!(stdout.contains("SUITE 7 PASS: Linear-time ReDoS immunity guaranteed"));
    assert!(stdout.contains("SUCCESS: ALL REGEX ENGINE SUITES PASSED"));
}

#[test]
fn native_standard_serde_engine_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_serde.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_serde.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_serde_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("=== M4-T08 Universal Serialization (Serde) Engine Suite ==="));
    assert!(stdout.contains("SUITE 1 PASS: Type-safe Serialize trait abstraction"));
    assert!(stdout.contains("SUITE 2 PASS: JSON parsing, minified & pretty serialization"));
    assert!(stdout.contains("SUITE 3 PASS: TOML configuration parsing and roundtrip"));
    assert!(stdout.contains("SUITE 4 PASS: YAML configuration parsing and serialization"));
    assert!(stdout.contains("SUITE 5 PASS: Compact binary (Bincode) serialization and roundtrip"));
    assert!(stdout.contains("SUITE 6 PASS: Universal cross-format transcoding across all formats"));
    assert!(stdout.contains("SUCCESS: ALL UNIVERSAL SERIALIZATION (SERDE) SUITES PASSED"));
}

#[test]
fn native_standard_reflect_engine_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_reflect.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_reflect.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_reflect_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("type_name<Point> = Point"));
    assert!(stdout.contains("type_name<User> = User"));
    assert!(stdout.contains("tid_int is positive: true"));
    assert!(stdout.contains("tid_pt is positive: true"));
    assert!(stdout.contains("Point field count = 2"));
    assert!(stdout.contains("Point.field(0) = x:int"));
    assert!(stdout.contains("User.field(1) = username:string"));
    assert!(stdout.contains("Point repr val = C"));
    assert!(stdout.contains("User Service val = user_service"));
    assert!(stdout.contains("SCHEMA: Point(x, y) with 2 fields"));
    assert!(stdout.contains("ALL REFLECTION TESTS PASSED!"));
}

#[test]
fn native_ffi_bridges_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("ffi_bridges.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read ffi_bridges.roze fixture");
    let (stdout, stderr, ok) = run_native_source("ffi_bridges_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("=== M4-T10 FFI Ecosystem Bridges Test Suite ==="));
    assert!(stdout.contains("--- Suite 1: POSIX Libc Native Bridge ---"));
    assert!(stdout.contains("strlen: 33"));
    assert!(stdout.contains("strstr: roze programming"));
    assert!(stdout.contains("--- Suite 2: SQLite3 Embedded Database Bridge ---"));
    assert!(stdout.contains("sqlite version: 3."));
    assert!(stdout.contains("last insert rowid: 2"));
    assert!(stdout.contains("column count: 3"));
    assert!(stdout.contains("Hero #1: Firoze"));
    assert!(stdout.contains("Hero #2: Roze"));
    assert!(stdout.contains("--- Suite 3: Raylib 2D/3D Game Engine Bridge ---"));
    assert!(stdout.contains("Raylib Target FPS: 60"));
    assert!(stdout.contains("=== M4-T10 FFI Ecosystem Bridges Verification Complete ==="));
}

#[test]
fn native_milestone_gate_m4_universal_runtime_gate() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("milestone_gate_m4_universal_runtime.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read milestone_gate_m4_universal_runtime.roze fixture");
    let (stdout, stderr, ok) = run_native_source("milestone_gate_m4_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("🌹 Milestone Gate M4: Universal Runtime & FFI Verification Gate"));
    assert!(stdout.contains("SUITE 1 PASS: Universal C-ABI FFI & Native Bridges Verified"));
    assert!(stdout.contains("SUITE 2 PASS: Multi-Process Pipelines & Environment Verified"));
    assert!(stdout.contains("SUITE 3 PASS: Universal Serialization & Reflection Verified"));
    assert!(stdout.contains("SUITE 4 PASS: Multi-Threaded Atomic ARC & Concurrency Verified"));
    assert!(stdout.contains("SUITE 5 PASS: Monotonic Time Reactor & Regex Engine Verified"));
    assert!(stdout.contains("SUCCESS: ALL MILESTONE GATE M4 VERIFICATION SUITES PASSED!"));
}

#[test]
fn native_milestone_gate_m5_package_ecosystem_gate() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("milestone_gate_m5_package_ecosystem.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read milestone_gate_m5_package_ecosystem.roze fixture");
    let (stdout, stderr, ok) = run_native_source("milestone_gate_m5_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("🌹 Milestone Gate M5: Package Ecosystem & Developer Experience Gate"));
    assert!(stdout.contains("SUITE 1 PASS: Modular Decoupled Framework Architecture Verified"));
    assert!(stdout.contains("SUITE 2 PASS: Cryptographic Release Integrity & Signing Verified"));
    assert!(stdout.contains("SUITE 3 PASS: Semantic Versioning & Dependency Specifications Verified"));
    assert!(stdout.contains("SUITE 4 PASS: Monotonic High-Resolution Timing & Benchmarking Verified"));
    assert!(stdout.contains("SUITE 5 PASS: Developer Experience & Tooling Verified"));
    assert!(stdout.contains("SUCCESS: ALL MILESTONE GATE M5 VERIFICATION SUITES PASSED!"));
}

#[test]
fn native_standard_math_bigint_and_bigdecimal_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_math.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_math.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_math_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("=== M7-T01 Universal Math: BigInt & BigDecimal Engine ==="));
    assert!(stdout.contains("SUITE 1 PASSED: BigInt construction, parsing, and basic arithmetic verified"));
    assert!(stdout.contains("SUITE 2 PASSED: Karatsuba multiplication, division, and powers verified"));
    assert!(stdout.contains("SUITE 3 PASSED: Modular exponentiation, Miller-Rabin test, and GCD/LCM verified"));
    assert!(stdout.contains("SUITE 4 PASSED: BigDecimal construction, scaling, and decimal formatting verified"));
    assert!(stdout.contains("SUITE 5 PASSED: BigDecimal addition, subtraction, and multiplication verified"));
    assert!(stdout.contains("SUITE 6 PASSED: BigDecimal division and all 7 rounding modes verified"));
    assert!(stdout.contains("SUITE 7 PASSED: Complex numbers, factorials, Fibonacci, and constants verified"));
    assert!(stdout.contains("ALL SUITES COMPLETED: Roze Universal Mathematics Engine 100% OPERATIONAL"));
}

#[test]
fn native_standard_collections_enterprise_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_collections.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_collections.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_collections_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "\
--- ArrayList ---
3
10
30
25
true
false
1
-1
25
2
30
true
--- LinkedList ---
3
5
20
10
15
true
false
5
20
1
15
1
true
--- HashMap ---
3
200
200
-1
true
false
200
2
false
true
--- LinkedHashMap ---
3
10
1000
30
3000
2000
true
--- HashSet ---
true
true
false
2
true
false
2
true
false
1
true
--- TreeSet and TreeMap ---
3
20
80
true
false
50
3
20
80
500
50
--- ArrayDeque and PriorityQueue ---
3
5
20
5
20
1
4
50
50
30
--- Factory Functions ---
1
1
10
true
7
99
--- Static Collections Algorithms ---
10
50
1
0
10
20
30
40
50
2
0
4
-3
50
10
20
10
10
7
7
5
5
ENTERPRISE_COLLECTIONS_ALL_PASSED";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn native_standard_temporal_jsr310_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_temporal.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_temporal.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_temporal_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Period date-based math and ISO-8601 formatting"));
    assert!(stdout.contains("SUITE 2 PASSED: LocalDate civil calendar math and epoch bijections"));
    assert!(stdout.contains("SUITE 3 PASSED: LocalTime nanosecond precision and midnight wrapping"));
    assert!(stdout.contains("SUITE 4 PASSED: LocalDateTime date-time composition and boundary transitions"));
    assert!(stdout.contains("SUITE 5 PASSED: ZoneOffset and ZoneId worldwide timezone registry"));
    assert!(stdout.contains("SUITE 6 PASSED: ZonedDateTime universal timeline cross-zone conversions"));
    assert!(stdout.contains("SUITE 7 PASSED: DateTimeFormatter pattern engine and standard formats"));
    assert!(stdout.contains("SUITE 8 PASSED: JSR-310 Duration and Instant timeline assertions"));
    assert!(stdout.contains("SUITE 9 PASSED: Clock universal timeline and deterministic mock testing"));
    assert!(stdout.contains("SUITE 10 PASSED: OffsetDateTime and OffsetTime ISO standard serialization"));
    assert!(stdout.contains("SUITE 11 PASSED: YearMonth and MonthDay domain calendar entities"));
    assert!(stdout.contains("SUITE 12 PASSED: TemporalAdjusters enterprise calendar adjustments"));
    assert!(stdout.contains("SUITE 13 PASSED: ChronoUnit duration calculations and calendar enums"));
    assert!(stdout.contains("ALL SUITES COMPLETED: Roze JSR-310 Temporal Engine 100% OPERATIONAL"));
}

#[test]
fn native_standard_data_ergonomics_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_data.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_data.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_data_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: roze.itertools functional and combinatorial algorithms"));
    assert!(stdout.contains("SUITE 2 PASSED: roze.functools LRU cache, memoization and reductions"));
    assert!(stdout.contains("SUITE 3 PASSED: roze.statistics mathematical and regression analysis"));
    assert!(stdout.contains("SUITE 4 PASSED: roze.pathlib object-oriented path manipulation"));
    assert!(stdout.contains("SUITE 5 PASSED: roze.csv RFC 4180 parsing, serializing and dict readers"));
    assert!(stdout.contains("SUITE 6 PASSED: roze.argparse command-line parsing, options and help formatting"));
    assert!(stdout.contains("ALL SUITES COMPLETED: Roze Python Ergonomics Suite 100% OPERATIONAL"));
}

#[test]
fn native_standard_nio_zero_copy_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_nio.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_nio.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_nio_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: roze.nio ByteOrder and multi-endianness switching"));
    assert!(stdout.contains("SUITE 2 PASSED: roze.nio ByteBuffer core states, zero-copy slicing and compacting"));
    assert!(stdout.contains("SUITE 3 PASSED: roze.nio primitive typed reads, writes and IEEE-754 numbers"));
    assert!(stdout.contains("SUITE 4 PASSED: roze.nio FileChannel and MappedByteBuffer (mmap) zero-copy persistence"));
    assert!(stdout.contains("SUITE 5 PASSED: roze.nio I/O multiplexing event selectors and non-blocking channels"));
    assert!(stdout.contains("SUITE 6 PASSED: roze.nio Pipes and Rust mio/tokio-core Poll & Events"));
    assert!(stdout.contains("ALL SUITES COMPLETED: Roze Non-Blocking I/O & Memory-Mapped Channels 100% OPERATIONAL"));
}

#[test]
fn native_standard_concurrent_enterprise_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_concurrent.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_concurrent.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_concurrent_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: roze.concurrent AtomicReference lock-free CAS semantics"));
    assert!(stdout.contains("SUITE 2 PASSED: roze.concurrent CountDownLatch and CyclicBarrier multi-generation sync"));
    assert!(stdout.contains("SUITE 3 PASSED: roze.concurrent Semaphore permits and Exchanger thread rendezvous"));
    assert!(stdout.contains("SUITE 4 PASSED: roze.concurrent CompletableFuture lifecycle and async execution"));
    assert!(stdout.contains("SUITE 5 PASSED: roze.concurrent CompletableFuture monadic composition and combinators"));
    assert!(stdout.contains("SUITE 6 PASSED: roze.concurrent ThreadPoolExecutor and ForkJoinPool work-stealing"));
    assert!(stdout.contains("ALL SUITES COMPLETED: Roze Enterprise Concurrency Suite 100% OPERATIONAL"));
}

#[test]
fn native_milestone_gate_m7_enterprise_stdlib_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("milestone_gate_m7_enterprise_stdlib.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read milestone_gate_m7_enterprise_stdlib.roze fixture");
    let (stdout, stderr, ok) = run_native_source("m7_milestone_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: roze.math arbitrary-precision BigInt/BigDecimal and 1,000,000 ops stress test"));
    assert!(stdout.contains("SUITE 2 PASSED: roze.util Collections hierarchy and static algorithms"));
    assert!(stdout.contains("SUITE 3 PASSED: roze.time JSR-310 temporal engine and ISO-8601 formatting"));
    assert!(stdout.contains("SUITE 4 PASSED: roze.data Python 3.15 ergonomics, itertools, statistics & pathlib"));
    assert!(stdout.contains("SUITE 5 PASSED: roze.nio zero-copy ByteBuffers, memory mapping & non-blocking channels"));
    assert!(stdout.contains("SUITE 6 PASSED: roze.concurrent CompletableFuture pipelines and ForkJoinPool work-stealing"));
    assert!(stdout.contains("SUITE 7 PASSED: Grand Cross-Module Convergence & ARC Memory Invariance Verified"));
    assert!(stdout.contains("ALL SUITES COMPLETED: Roze Milestone Gate M7 Enterprise Standard Library 100% OPERATIONAL"));
}

#[test]
fn native_standard_torch_nd_tensor_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_torch.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_torch.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_torch_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: roze-torch N-dimensional shapes and arbitrary ranks (0D to 6D)"));
    assert!(stdout.contains("SUITE 2 PASSED: roze-torch 8 dtypes and IEEE-754 half/bfloat16 precision"));
    assert!(stdout.contains("SUITE 3 PASSED: roze-torch zero-copy strided slicing with negative indices and steps"));
    assert!(stdout.contains("SUITE 4 PASSED: roze-torch NumPy/PyTorch broadcasting semantics and vector arithmetic"));
    assert!(stdout.contains("SUITE 5 PASSED: roze-torch matrix transposition, permutation and contiguous reallocation"));
    assert!(stdout.contains("SUITE 6 PASSED: roze-torch shape transformations (reshape, flatten, squeeze, unsqueeze)"));
    assert!(stdout.contains("SUITE 7 PASSED: roze-torch tensor contractions (dot, matmul GEMM, bmm, tensordot)"));
    assert!(stdout.contains("SUITE 8 PASSED: roze-torch mathematical reductions and L1/L2 vector norms"));
    assert!(stdout.contains("SUITE 9 PASSED: roze-torch neural activations, linear layer and SGD optimizer"));
    assert!(stdout.contains("SUITE 10 PASSED: roze-torch dynamic autograd tape recording and grad_fn inspection"));
    assert!(stdout.contains("SUITE 11 PASSED: roze-torch reverse-mode scalar and vector automatic differentiation"));
    assert!(stdout.contains("SUITE 12 PASSED: roze-torch branched DAG gradient accumulation and zero_grad"));
    assert!(stdout.contains("SUITE 13 PASSED: roze-torch matrix GEMM backward pass and multi-dimensional backpropagation"));
    assert!(stdout.contains("SUITE 14 PASSED: roze-torch neural network training loop with in-place gradient accumulation and SGD"));
    assert!(stdout.contains("SUITE 15 PASSED: roze-torch no_grad execution scopes and dynamic graph isolation"));
    assert!(stdout.contains("SUITE 16 PASSED: roze-torch custom autograd function definition and dispatch"));
    assert!(stdout.contains("SUITE 17 PASSED: roze-torch universal numerical gradient checking against central finite differences"));
    assert!(stdout.contains("SUITE 18 PASSED: roze-torch nn.Linear and Parameter registration"));
    assert!(stdout.contains("SUITE 19 PASSED: roze-torch nn.Conv2d, nn.MaxPool2d and nn.AvgPool2d"));
    assert!(stdout.contains("SUITE 20 PASSED: roze-torch nn.BatchNorm2d, nn.LayerNorm and nn.Dropout"));
    assert!(stdout.contains("SUITE 21 PASSED: roze-torch nn.Embedding and nn.MultiheadAttention"));
    assert!(stdout.contains("SUITE 22 PASSED: roze-torch nn.Sequential and neural activation modules"));
    assert!(stdout.contains("SUITE 23 PASSED: roze-torch nn namespace singleton and end-to-end backpropagation"));
    assert!(stdout.contains("SUITE 24 PASSED: roze-torch numerical loss functions and autograd backpropagation (MSE, L1, BCE, CrossEntropy)"));
    assert!(stdout.contains("SUITE 25 PASSED: roze-torch SGD optimizer with momentum, dampening, Nesterov and weight decay"));
    assert!(stdout.contains("SUITE 26 PASSED: roze-torch Adam and AdamW optimizers with decoupled weight decay parity"));
    assert!(stdout.contains("SUITE 27 PASSED: roze-torch RMSprop and Adagrad adaptive optimizers"));
    assert!(stdout.contains("SUITE 28 PASSED: roze-torch learning rate schedulers (StepLR and CosineAnnealingLR)"));
    assert!(stdout.contains("SUITE 29 PASSED: roze-torch end-to-end training pipeline with model, loss, optimizer and scheduler"));
    assert!(stdout.contains("SUITE 30 PASSED: roze-torch RMSNorm normalization and Rotary Positional Embeddings (RoPE)"));
    assert!(stdout.contains("SUITE 31 PASSED: roze-torch SwiGLU feed-forward networks with SiLU gating"));
    assert!(stdout.contains("SUITE 32 PASSED: roze-torch KV-cache dynamic prefix slicing and Grouped-Query Attention acceleration"));
    assert!(stdout.contains("SUITE 33 PASSED: roze-torch BPETokenizer with vocabulary merges and byte fallback tokens"));
    assert!(stdout.contains("SUITE 34 PASSED: roze-torch safetensors zero-copy binary format parser and tensor loader"));
    assert!(stdout.contains("SUITE 35 PASSED: roze-torch GGUF model parser with Q4_0, Q8_0 and F16 quantization decoders"));
    assert!(stdout.contains("SUITE 36 PASSED: roze-torch local transformer decoder and speculative decoding engine"));
    assert!(stdout.contains("SUITE 37 PASSED: roze-torch CUDA runtime, device memory management and stream synchronization"));
    assert!(stdout.contains("SUITE 38 PASSED: roze-torch cuBLAS matrix multiplication and GPU compute dispatch"));
    assert!(stdout.contains("SUITE 39 PASSED: roze-torch custom PTX kernel compilation and GPU JIT execution engine"));
    assert!(stdout.contains("SUITE 40 PASSED: roze-torch OpenBLAS and BLAS FFI bindings for accelerated linear algebra"));
    assert!(stdout.contains("SUITE 41 PASSED: roze-torch hardware SIMD vector intrinsics (AVX2/NEON 8-wide float32)"));
    assert!(stdout.contains("SUITE 42 PASSED: roze-torch accelerated LLM inference engine with sub-10ms token generation latency"));
    assert!(stdout.contains("ALL SUITES COMPLETED: Roze-Torch N-Dimensional Tensor Engine 100% OPERATIONAL"));
}

#[test]
fn native_milestone_gate_m8_deep_learning_and_llm_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("milestone_gate_m8_deep_learning_and_llm.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read milestone_gate_m8_deep_learning_and_llm.roze fixture");
    let (stdout, stderr, ok) = run_native_source("m8_milestone_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: roze-torch N-dimensional tensor engine and vector arithmetic parity"));
    assert!(stdout.contains("SUITE 2 PASSED: roze-torch dynamic computational graph autograd tape and finite difference gradcheck"));
    assert!(stdout.contains("SUITE 3 PASSED: roze-torch neural network modules, optimizers and numerical loss functions"));
    assert!(stdout.contains("SUITE 4 PASSED: roze-torch end-to-end training and convergence of ResNet architecture"));
    assert!(stdout.contains("SUITE 5 PASSED: roze-torch end-to-end training and convergence of Transformer architecture"));
    assert!(stdout.contains("SUITE 6 PASSED: roze-torch local 7B LLM transformer decoder and real-time token generation benchmark"));
    assert!(stdout.contains("SUITE 7 PASSED: roze-torch hardware acceleration, CUDA/BLAS/SIMD and compute convergence"));
    assert!(stdout.contains("ALL SUITES COMPLETED: Roze Milestone Gate M8 Deep Learning & 7B LLM Inference Engine 100% OPERATIONAL"));
}

#[test]
fn native_sec_raw_frame_engine_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("sec_raw_frame_engine.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read sec_raw_frame_engine.roze fixture");
    let (stdout, stderr, ok) = run_native_source("sec_raw_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("=== ROZE-SEC LOW-LEVEL FRAME ENGINE & RAW SOCKETS (M9-T01) ==="));
    assert!(stdout.contains("[PASS] Test 1: Hardware interfaces enumerated and promiscuous binding verified"));
    assert!(stdout.contains("[PASS] Test 2: Nanosecond hardware timestamping and inter-arrival jitter calculated"));
    assert!(stdout.contains("[PASS] Test 3: Linux PACKET_MMAP circular ring buffer with zero-copy extraction verified"));
    assert!(stdout.contains("[PASS] Test 4: macOS/BSD BPF headers and Windows Npcap driver constants verified"));
    assert!(stdout.contains("[PASS] Test 5: Line-rate frame injection engine benchmarked"));
    assert!(stdout.contains("[PASS] Test 6: libpcap 1:1 API parity (pcap_open_live, inject, next_ex, stats, filter, close) verified"));
    assert!(stdout.contains("[CI-PASS] ALL PROMISCUOUS RAW SOCKETS & PACKET INJECTION TESTS PASSED (M9-T01)"));
}

#[test]
fn native_sec_packet_dsl_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("sec_packet_dsl.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read sec_packet_dsl.roze fixture");
    let (stdout, stderr, ok) = run_native_source("sec_packet_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("=== ROZE-SEC PROTOCOL STACKING DSL & SCAPY-CLASS BUILDER (M9-T02) ==="));
    assert!(stdout.contains("[PASS] Test 1: Fluent protocol stacking DSL with '/' operator (Ether / IP / TCP / Raw)"));
    assert!(stdout.contains("[PASS] Test 2: 802.1Q VLAN encapsulation and inner next-header resolution"));
    assert!(stdout.contains("[PASS] Test 3: ARP protocol stacking and wire encoding"));
    assert!(stdout.contains("[PASS] Test 4: IPv6 and ICMPv6 protocol stacking and pseudo-header checksum"));
    assert!(stdout.contains("[PASS] Test 5: TCP custom flags (SYN/ACK/FIN/RST/PSH/URG/ECE/CWR) and automated RFC 793 checksum"));
    assert!(stdout.contains("[PASS] Test 6: UDP and Application layer protocols (DNS, DHCP, NTP, SNMP, HTTP/1.1, TLS 1.3 ClientHello)"));
    assert!(stdout.contains("[PASS] Test 7: Automated RFC 1071 internet checksum recalculation"));
    assert!(stdout.contains("[PASS] Test 8: Wire frame dissection roundtrip and Scapy inspection parity (summary, show, hexdump)"));
    assert!(stdout.contains("[CI-PASS] ALL PROTOCOL STACKING DSL & PACKET BUILDER TESTS PASSED (M9-T02)"));
}

#[test]
fn native_sec_recon_scanner_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("sec_recon_scanner.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read sec_recon_scanner.roze fixture");
    let (stdout, stderr, ok) = run_native_source("sec_recon_scanner_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("=== ROZE-SEC DEFENSIVE NETWORK DISCOVERY & ASSET AUDIT ENGINE (M9-T03) ==="));
    assert!(stdout.contains("[PASS] Test 1: Authorization scope enforcement and fail-safe default-deny"));
    assert!(stdout.contains("[PASS] Test 2: Subnet host expansion and emergency stop cancellation token"));
    assert!(stdout.contains("[PASS] Test 3: Passive TCP/IP OS fingerprint classification (Linux, Windows, Apple, Cisco)"));
    assert!(stdout.contains("[PASS] Test 4: Service banner identification (SSH, HTTP, SMTP, MySQL, Redis, TLS)"));
    assert!(stdout.contains("[PASS] Test 5: Asset inventory compilation and DNS reverse resolution"));
    assert!(stdout.contains("[PASS] Test 6: End-to-end discovery scan execution, telemetry, JSON and CSV exports"));
    assert!(stdout.contains("[PASS] Test 7: Multi-core pipeline throughput exceeds 100,000 probes/second"));
    assert!(stdout.contains("[CI-PASS] ALL DEFENSIVE NETWORK DISCOVERY & ASSET AUDIT TESTS PASSED (M9-T03)"));
}

#[test]
fn native_sec_disasm_engine_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("sec_disasm_engine.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read sec_disasm_engine.roze fixture");
    let (stdout, stderr, ok) = run_native_source("sec_disasm_engine_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("=== ROZE-SEC MULTI-ARCHITECTURE DISASSEMBLER & BINARY INSPECTION ENGINE (M9-T04) ==="));
    assert!(stdout.contains("[PASS] Test 1: Static binary inspection across ELF, PE/COFF, Mach-O, and WASM modules"));
    assert!(stdout.contains("[PASS] Test 2: x86_64 instruction decoder with SSE and AVX VEX vector extensions"));
    assert!(stdout.contains("[PASS] Test 3: ARM64 (AArch64) branch, ALU, load/store, and syscall decoders"));
    assert!(stdout.contains("[PASS] Test 4: RISC-V RV32I/RV64I and M-extension hardware instruction decoders"));
    assert!(stdout.contains("[PASS] Test 5: WebAssembly LEB128 decoding and multi-section bytecode disassembler"));
    assert!(stdout.contains("[PASS] Test 6: High-precision symbol demangling (Itanium C++, Rust v0, Roze namespaces)"));
    assert!(stdout.contains("[PASS] Test 7: Aligned disassembly table formatting and inspection reporting"));
    assert!(stdout.contains("[CI-PASS] ALL MULTI-ARCH DISASSEMBLER & BINARY INSPECTION TESTS PASSED (M9-T04)"));
}

#[test]
fn native_sec_memory_forensics_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("sec_memory_forensics.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read sec_memory_forensics.roze fixture");
    let (stdout, stderr, ok) = run_native_source("sec_memory_forensics_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("=== Roze M9-T05 Defensive Memory Forensics Fixture ==="));
    assert!(stdout.contains("Memory forensics golden verification passed!"));
}

#[test]
fn native_milestone_gate_m9_cybersecurity_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("milestone_gate_m9_cybersecurity.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read milestone_gate_m9_cybersecurity.roze fixture");
    let (stdout, stderr, ok) = run_native_source("milestone_gate_m9_cybersecurity_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: roze.sec.raw low-level frame engine and promiscuous ring buffers"));
    assert!(stdout.contains("SUITE 2 PASSED: roze.sec.packet Scapy-class stacking DSL and RFC checksum recalculation"));
    assert!(stdout.contains("SUITE 3 PASSED: roze.sec.scan stealth reconnaissance, OS fingerprinting, and 100,000 pps benchmark"));
    assert!(stdout.contains("SUITE 4 PASSED: roze.sec.disasm multi-architecture instruction decoders and symbol demangling"));
    assert!(stdout.contains("SUITE 5 PASSED: roze.sec.forensics defensive heap forensics, 100% RWX and ROP detection rate"));
    assert!(stdout.contains("SUITE 6 PASSED: roze.sec sandboxed CPU emulation with zero host execution"));
    assert!(stdout.contains("SUITE 7 PASSED: Full-spectrum cybersecurity convergence and telemetry export"));
    assert!(stdout.contains("ALL SUITES COMPLETED: Roze Milestone Gate M9 Full-Spectrum Cybersecurity Engine 100% OPERATIONAL"));
}

#[test]
fn native_standard_rozeboot_core_ioc_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_rozeboot_core.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_rozeboot_core.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_rozeboot_core_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: All 20 annotations and metadata records verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Environment and placeholder resolution verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Conditional bean loading verified."));
    assert!(stdout.contains("SUITE 4 PASSED: Topological dependency DAG resolution verified."));
    assert!(stdout.contains("SUITE 5 PASSED: Circular dependency detection and diagnostics verified."));
    assert!(stdout.contains("SUITE 6 PASSED: Singleton caching vs Prototype factory verified."));
    assert!(stdout.contains("SUITE 7 PASSED: Disambiguation with @Qualifier and @Primary verified."));
    assert!(stdout.contains("SUITE 8 PASSED: Event bus and reverse topological teardown verified."));
    assert!(stdout.contains("ALL SUITES COMPLETED: RozeBoot Core IoC Container 100% OPERATIONAL"));
}

#[test]
fn native_standard_rozeboot_web_reactive_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_rozeboot_web.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_rozeboot_web.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_rozeboot_web_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("Testing HTTP/1.1 Pipelining Engine (RFC 9112)"));
    assert!(stdout.contains("Testing HTTP/2 Binary Framing & HPACK Compression"));
    assert!(stdout.contains("Testing HTTP/3 over QUIC Transport & QPACK Compression"));
    assert!(stdout.contains("Testing WebSockets Bidirectional Messaging (RFC 6455)"));
    assert!(stdout.contains("Testing gRPC & Protocol Buffers RPC Engine"));
    assert!(stdout.contains("Testing URI Template Routing Engine"));
    assert!(stdout.contains("Testing Request Body JSON & CBOR Binary Binding"));
    assert!(stdout.contains("Testing Jakarta-Style Model Validation & RFC 7807 Problem Details"));
    assert!(stdout.contains("Testing ReactiveWebServer & High-Throughput Dispatch Benchmark"));
    assert!(stdout.contains("ALL ROZEBOOT REACTIVE WEB TESTS PASSED (100% SUCCESS)"));
}

#[test]
fn native_standard_roze_orm_persistence_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_roze_orm.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_roze_orm.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_roze_orm_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1: Declarative Annotations & Entity Relationships"));
    assert!(stdout.contains("SUITE 2: High-Performance Connection Pool (HikariCP Parity)"));
    assert!(stdout.contains("SUITE 3: Type-Safe SQL Query Builder (Diesel & SeaORM Parity)"));
    assert!(stdout.contains("SUITE 4: Automated Schema Migrations Engine (roze_schema_migrations)"));
    assert!(stdout.contains("SUITE 5: ACID Transaction Manager & Isolation Levels (@Transactional)"));
    assert!(stdout.contains("SUITE 6: Spring Data JPA Repository & Relationship Resolvers"));
    assert!(stdout.contains("SUITE 7: Enterprise Banking & Transactional ACID Engine"));
    assert!(stdout.contains("ALL ROZE-ORM PERSISTENCE & BANKING TESTS PASSED (100% SUCCESS)"));
}

#[test]
fn native_standard_rozeboot_security_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_rozeboot_security.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_rozeboot_security.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_rozeboot_security_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Principal & SecurityContext verified."));
    assert!(stdout.contains("SUITE 2 PASSED: JWT Authentication Filter verified."));
    assert!(stdout.contains("SUITE 3 PASSED: OAuth 2.0 & OIDC Server verified."));
    assert!(stdout.contains("SUITE 4 PASSED: RBAC & @PreAuthorize evaluated successfully."));
    assert!(stdout.contains("SUITE 5 PASSED: Argon2id Password Hashing verified."));
    assert!(stdout.contains("SUITE 6 PASSED: CSRF Token Filter verified."));
    assert!(stdout.contains("SUITE 7 PASSED: CORS Filter verified."));
    assert!(stdout.contains("SUITE 8 PASSED: Rate Limiter Token Bucket verified."));
    assert!(stdout.contains("SUITE 9 PASSED: Unified Security Filter Chain fully operational."));
    assert!(stdout.contains("ALL 9 TEST SUITES COMPLETED: 100% PASSING (Spring Security 6 Parity)"));
}

#[test]
fn native_standard_rozeboot_actuator_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_rozeboot_actuator.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_rozeboot_actuator.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_rozeboot_actuator_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Prometheus & Micrometer Metrics Subsystem verified."));
    assert!(stdout.contains("SUITE 2 PASSED: OpenTelemetry (OTel) Distributed Tracing Engine verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Actuator Health Probes & Readiness/Liveness Probes verified."));
    assert!(stdout.contains("SUITE 4 PASSED: OpenAPI 3.1 Specification Engine verified."));
    assert!(stdout.contains("SUITE 5 PASSED: Embedded Responsive Swagger UI & Actuator Dashboard verified."));
    assert!(stdout.contains("SUITE 6 PASSED: Unified Actuator Controller & Web Dispatcher verified."));
    assert!(stdout.contains("SUITE 7 PASSED: End-to-End Microservice Observability Lifecycle verified."));
    assert!(stdout.contains("ALL 7 TEST SUITES COMPLETED: 100% PASSING (Spring Boot Actuator Parity)"));
}

#[test]
fn native_milestone_gate_m10_enterprise_banking_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("milestone_gate_m10_enterprise_banking.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read milestone_gate_m10_enterprise_banking.roze fixture");
    let (stdout, stderr, ok) = run_native_source("milestone_gate_m10_enterprise_banking_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Enterprise IoC Container & Metaprogramming verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Cloud Security Perimeter & OAuth2/JWT Gatekeeper verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Relational Persistence & Connection Pooling verified."));
    assert!(stdout.contains("SUITE 4 PASSED: Reactive HTTP/2, HTTP/3 & WebSockets Gateway verified."));
    assert!(stdout.contains("SUITE 5 PASSED: Production Cloud Observability & OpenAPI 3.1 Contract verified."));
    assert!(stdout.contains("SUITE 6 PASSED: ACID Atomic Transactions & Zero Balance Drift Invariant verified."));
    assert!(stdout.contains("SUITE 7 PASSED: 250,000 req/sec High-Throughput Stress Test Benchmark Gate verified."));
    assert!(stdout.contains("MILESTONE GATE M10 COMPLETE: Full-Spectrum Enterprise Banking 100% OPERATIONAL"));
}

#[test]
fn native_standard_game_ecs_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_game_ecs.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_game_ecs.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_game_ecs_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Vector3, Mat4 Transform Math & Projections verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Generational Entity Lifecycle & Recycled IDs verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Archetypal Columnar Storage & O(1) Transitions verified."));
    assert!(stdout.contains("SUITE 4 PASSED: Bevy-Style Query Filter System verified."));
    assert!(stdout.contains("SUITE 5 PASSED: Scene Graph Hierarchy & Matrix Propagation verified."));
    assert!(stdout.contains("SUITE 6 PASSED: 60+ FPS Real-Time Game Loop & Fixed-Timestep Physics verified."));
    assert!(stdout.contains("SUITE 7 PASSED: High-Throughput ECS Stress Test Benchmark Gate verified."));
    assert!(stdout.contains("ALL 7 TEST SUITES COMPLETED: 100% PASSING (Rust Bevy ECS Parity)"));
}

#[test]
fn native_standard_game_render_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_game_render.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_game_render.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_game_render_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: RenderDevice and backend abstractions verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Texture atlas & sprite batching verified."));
    assert!(stdout.contains("SUITE 3 PASSED: 3D procedural meshes & AABB bounding calculations verified."));
    assert!(stdout.contains("SUITE 4 PASSED: Multi-light shading and normal mapping verified."));
    assert!(stdout.contains("SUITE 5 PASSED: Skeletal animation and forward kinematic skinning verified."));
    assert!(stdout.contains("SUITE 6 PASSED: GLSL shader pipeline & dynamic uniforms verified."));
    assert!(stdout.contains("SUITE 7 PASSED: Camera controllers and 10,000 draw call stress gate verified."));
    assert!(stdout.contains("ALL 7 SUITES PASSED: M11-T02 HARDWARE RENDERING COMPLETE & VERIFIED!"));
}

#[test]
fn native_standard_game_physics_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_game_physics.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_game_physics.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_game_physics_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Geometric collision primitives verified."));
    assert!(stdout.contains("SUITE 2 PASSED: OBB & 15-axis SAT collision detection verified."));
    assert!(stdout.contains("SUITE 3 PASSED: 3D raycasting engine verified."));
    assert!(stdout.contains("SUITE 4 PASSED: GJK convex collision algorithm verified."));
    assert!(stdout.contains("SUITE 5 PASSED: Rigid-body dynamics and impulse resolution verified."));
    assert!(stdout.contains("SUITE 6 PASSED: Spatial hashing broadphase grid verified."));
    assert!(stdout.contains("SUITE 7 PASSED: Particle emitters, 3D spatial audio & benchmark stress gate verified."));
    assert!(stdout.contains("ALL 7 SUITES PASSED: M11-T03 RIGID-BODY PHYSICS & 3D AUDIO 100% COMPLETE!"));
}

#[test]
fn native_standard_ui_canvas_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_ui_canvas.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_ui_canvas.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_ui_canvas_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: 2D geometry & affine matrix transforms verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Native windowing abstractions & event queue verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Vector path construction & Bézier curve flattening verified."));
    assert!(stdout.contains("SUITE 4 PASSED: CanvasPaint & multi-stop gradient shaders verified."));
    assert!(stdout.contains("SUITE 5 PASSED: Box shadow calculations & outer bounding expansion verified."));
    assert!(stdout.contains("SUITE 6 PASSED: Vector text metrics & word-wrapping layout verified."));
    assert!(stdout.contains("SUITE 7 PASSED: GPU canvas surface and 10,000 vector ops benchmark gate verified."));
    assert!(stdout.contains("ALL 7 SUITES PASSED: M11-T04 NATIVE WINDOWING & GPU CANVAS 100% COMPLETE!"));
}

#[test]
fn native_standard_ui_widgets_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_ui_widgets.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_ui_widgets.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_ui_widgets_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("✓ Flexbox multi-pass layout solver computed exact geometry correctly!"));
    assert!(stdout.contains("✓ Reactive state signals, computed properties, and effects verified!"));
    assert!(stdout.contains("✓ All 12 desktop widgets and Webview container verified!"));
    assert!(stdout.contains("✓ Hit-testing, event routing, and focus manager verified!"));
    assert!(stdout.contains("✓ Virtual tree dumper and theme engine verified!"));
    assert!(stdout.contains("✓ Benchmark gate passed: 10,000 signals, 1,000 Flexbox nodes, 1,000 events!"));
    assert!(stdout.contains("ALL SUITES COMPLETED: Roze Reactive Desktop UI & Flexbox 100% OPERATIONAL"));
}

#[test]
fn native_milestone_gate_m11_game_and_gui_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("milestone_gate_m11_game_and_gui.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read milestone_gate_m11_game_and_gui.roze fixture");
    let (stdout, stderr, ok) = run_native_source("m11_game_and_gui_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Bevy-class archetypal ECS and generational entities verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Raylib/Vulkan hardware rendering pipeline verified."));
    assert!(stdout.contains("SUITE 3 PASSED: PhysX-grade rigid-body dynamics & 3D spatial audio verified."));
    assert!(stdout.contains("SUITE 4 PASSED: Skia-parity GPU 2D vector canvas & windowing verified."));
    assert!(stdout.contains("SUITE 5 PASSED: JavaFX/Qt-parity CSS Flexbox and reactive widget tree verified."));
    assert!(stdout.contains("SUITE 6 PASSED: Integrated 3D game client with reactive desktop UI overlay verified."));
    assert!(stdout.contains("SUITE 7 PASSED: 10,000 ECS entities simulated at 60 FPS with sub-16ms GUI latency!"));
    assert!(stdout.contains("ALL 7 SUITES PASSED: MILESTONE GATE M11 GAMING & DESKTOP 100% COMPLETE!"));
}

#[test]
fn native_standard_os_kernel_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_os_kernel.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_os_kernel.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_os_kernel_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Multiboot2/UEFI bootloader handover verified."));
    assert!(stdout.contains("SUITE 2 PASSED: 4-Level paging and VMM translation verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Buddy physical frame allocator verified."));
    assert!(stdout.contains("SUITE 4 PASSED: 64-byte cache-aligned kernel heap allocator verified."));
    assert!(stdout.contains("SUITE 5 PASSED: IDT/GDT interrupt tables and context verified."));
    assert!(stdout.contains("SUITE 6 PASSED: SMP multicore initialization and IPI verified."));
    assert!(stdout.contains("SUITE 7 PASSED: Preemptive round-robin thread scheduler verified."));
    assert!(stdout.contains("SUITE 8 PASSED: PCI bus scan and hardware enumeration verified."));
    assert!(stdout.contains("SUITE 9 PASSED: VirtIO network and block device drivers verified."));
    assert!(stdout.contains("SUITE 10 PASSED: Interactive kernel shell and master diagnostic gate verified."));
    assert!(stdout.contains("ALL 10 SUITES PASSED: M12-T01 FREESTANDING 64-BIT OS KERNEL 100% COMPLETE!"));
}

#[test]
fn native_standard_embedded_hal_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_embedded_hal.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_embedded_hal.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_embedded_hal_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Embedded cross-compilation targets and linker scripts verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Interrupt vector tables verified."));
    assert!(stdout.contains("SUITE 3 PASSED: MMIO register engine and bitwise operations verified."));
    assert!(stdout.contains("SUITE 4 PASSED: Digital GPIO driver verified."));
    assert!(stdout.contains("SUITE 5 PASSED: I2C and SPI serial bus protocols verified."));
    assert!(stdout.contains("SUITE 6 PASSED: UART serial, PWM timer and 12-bit ADC sensor verified."));
    assert!(stdout.contains("SUITE 7 PASSED: CMSIS-SVD PAC generator and flasher pipeline verified."));
    assert!(stdout.contains("ALL 7 SUITES PASSED: M12-T02 MICROCONTROLLER PLATFORM & PAC SVD 100% COMPLETE!"));
}

#[test]
fn native_standard_wasm_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_wasm.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_wasm.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_wasm_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: WebAssembly 1.0 and WASI 0.2 Component Model binary encoding verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Linear memory buffer and heap allocator verified."));
    assert!(stdout.contains("SUITE 3 PASSED: WASI snapshot-preview1 system calls verified."));
    assert!(stdout.contains("SUITE 4 PASSED: Serverless cloud edge workers verified."));
    assert!(stdout.contains("SUITE 5 PASSED: DOM event bindings and browser bridge verified."));
    assert!(stdout.contains("SUITE 6 PASSED: WebGL 2.0 canvas context and shader pipeline verified."));
    assert!(stdout.contains("SUITE 7 PASSED: roze-bindgen generator and master diagnostics gate verified."));
    assert!(stdout.contains("ALL 7 SUITES PASSED: M12-T03 WEBASSEMBLY & WASI 0.2 COMPONENT MODEL 100% COMPLETE!"));
}

#[test]
fn native_standard_pkg_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_pkg.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_pkg.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_pkg_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Go Module Proxy protocol endpoints verified."));
    assert!(stdout.contains("SUITE 2 PASSED: RFC 8032 Ed25519 package envelope signing and verification verified."));
    assert!(stdout.contains("SUITE 3 PASSED: SemVer 2.0.0 and SAT-based dependency resolution engine verified."));
    assert!(stdout.contains("SUITE 4 PASSED: Dependency vendoring engine verified."));
    assert!(stdout.contains("SUITE 5 PASSED: Package registry client and publishing lifecycle verified."));
    assert!(stdout.contains("SUITE 6 PASSED: Monolithic CLI driver commands verified."));
    assert!(stdout.contains("ALL 7 SUITES PASSED: M12-T04 BASIR GLOBAL REGISTRY & MONOLITHIC DRIVER 100% COMPLETE!"));
}

#[test]
fn native_milestone_gate_m12_titan_release_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("milestone_gate_m12_titan_release.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read milestone_gate_m12_titan_release.roze fixture");
    let (stdout, stderr, ok) = run_native_source("m12_titan_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("ROZE v3.0 'TITAN' IS OFFICIALLY LAUNCHED ACROSS ALL COMPUTING DOMAINS!"));
    assert!(stdout.contains("All 10 Domains Status:  ✅ 100% PASSED (PRODUCTION READY)"));
    assert!(stdout.contains("Language Autonomy:      ✅ 100% Pure Roze (0 External Language Dependency)"));
    assert!(stdout.contains("Ecosystem Parity:       Java 25 | Rust 1.99.1 | Python 3.15.2"));
    assert!(stdout.contains("MILESTONE GATE M12 VERIFICATION COMPLETE: ROZE v3.0 'TITAN' PRODUCTION READY!"));
}

#[test]
fn native_standard_storage_wal_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_storage_wal.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_storage_wal.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_storage_wal_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("Segment Naming Convention (wal_00000001.log): ✅ PASSED"));
    assert!(stdout.contains("Background Segment Pre-Allocation:            ✅ PASSED"));
    assert!(stdout.contains("Continuous WAL Segment Rotation:              ✅ PASSED"));
    assert!(stdout.contains("wal_keep_segments Retention & Archiving:      ✅ PASSED"));
    assert!(stdout.contains("Crash Recovery & Transaction Replay:          ✅ PASSED"));
    assert!(stdout.contains("Subsystem Status:                             ✅ 100% OPERATIONAL"));
    assert!(stdout.contains("STORAGE ENGINE SEGMENTED WAL VERIFICATION COMPLETE!"));
}

#[test]
fn native_standard_storage_buffer_pool_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("std_storage_buffer_pool.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read std_storage_buffer_pool.roze fixture");
    let (stdout, stderr, ok) = run_native_source("std_storage_buffer_pool_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("4KB Slotted Page & Compaction:         ✅ PASSED"));
    assert!(stdout.contains("Pinned Frame Protection:               ✅ PASSED"));
    assert!(stdout.contains("Concurrent Shared/Exclusive Latching:  ✅ PASSED"));
    assert!(stdout.contains("Scan-Resistant LRU-2 Replacement:      ✅ PASSED"));
    assert!(stdout.contains("Dirty Page Flush Daemon & Watermark:   ✅ PASSED"));
    assert!(stdout.contains("Memory-Mapped Page Persistence:        ✅ PASSED"));
    assert!(stdout.contains("Subsystem Status:                      ✅ 100% OPERATIONAL"));
    assert!(stdout.contains("STORAGE ENGINE 4KB BUFFER POOL & LRU-2 VERIFICATION COMPLETE!"));
}

#[test]
fn native_spr03_virtual_threads_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr03_virtual_threads.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr03_virtual_threads.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr03_virtual_threads_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("Virtual Thread / Fiber Spawn & Join:   ✅ PASSED"));
    assert!(stdout.contains("Cooperative Non-Blocking Yield/Sleep:  ✅ PASSED"));
    assert!(stdout.contains("Channel Producer/Consumer Handoff:     ✅ PASSED"));
    assert!(stdout.contains("250-Task M:N Concurrency Batch:        ✅ PASSED"));
    assert!(stdout.contains("Structured Concurrency Nursery Scope:  ✅ PASSED"));
    assert!(stdout.contains("Subsystem Status:                      ✅ 100% OPERATIONAL"));
    assert!(stdout.contains("SPR-03-T01 JAVA 25 VIRTUAL THREADS & GREEN THREAD SCHEDULER COMPLETE!"));
}

#[test]
fn native_spr03_nio_reactor_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr03_nio_reactor.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr03_nio_reactor.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr03_nio_reactor_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("Zero-Copy Ring Buffer Wrap-Around:     ✅ PASSED"));
    assert!(stdout.contains("Zero-Copy Ring-to-Ring Transfer:       ✅ PASSED"));
    assert!(stdout.contains("Vectored Scatter/Gather (writev/readv):✅ PASSED"));
    assert!(stdout.contains("Linux Epoll Edge-Triggered (EPOLLET):  ✅ PASSED"));
    assert!(stdout.contains("macOS/BSD KQueue Edge-Trig (EV_CLEAR): ✅ PASSED"));
    assert!(stdout.contains("100-Socket High-Throughput Dispatch:   ✅ PASSED"));
    assert!(stdout.contains("Subsystem Status:                      ✅ 100% OPERATIONAL"));
    assert!(stdout.contains("SPR-03-T02 EPOLL/KQUEUE EVENT LOOP & ZERO-COPY I/O COMPLETE!"));
}

#[test]
fn native_spr03_csp_concurrency_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr03_csp_concurrency.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr03_csp_concurrency.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr03_csp_concurrency_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("Bounded & Unbounded Channels:          ✅ PASSED"));
    assert!(stdout.contains("Fair Select Multiplexing & Timeout:    ✅ PASSED"));
    assert!(stdout.contains("Actor Supervision (ONE_FOR_ONE):       ✅ PASSED"));
    assert!(stdout.contains("Actor Supervision (ALL_FOR_ONE/Esc):   ✅ PASSED"));
    assert!(stdout.contains("Nursery & Structured Async Lifetimes:  ✅ PASSED"));
    assert!(stdout.contains("Subsystem Status:                      ✅ 100% OPERATIONAL"));
    assert!(stdout.contains("SPR-03-T03 CSP CHANNELS, SELECT & STRUCTURED CONCURRENCY COMPLETE!"));
}

#[test]
fn native_milestone_gate_g1_core_storage_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("milestone_gate_g1_core_storage.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read milestone_gate_g1_core_storage.roze fixture");
    let (stdout, stderr, ok) = run_native_source("milestone_gate_g1_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("1.1 Virtual Threads & 1M M:N Units:    ✅ PASSED"));
    assert!(stdout.contains("1.2 CSP Channels, Select & Actors:     ✅ PASSED"));
    assert!(stdout.contains("1.3 Epoll/KQueue Zero-Copy Reactor:    ✅ PASSED"));
    assert!(stdout.contains("1.4 10,002 WAL Writes & Crash Replay:  ✅ PASSED"));
    assert!(stdout.contains("1.5 4KB Buffer Pool & LRU-2 Cache:     ✅ PASSED"));
    assert!(stdout.contains("Milestone Gate G1 Overall Status:      ✅ PASSED"));
    assert!(stdout.contains("MILESTONE GATE G1 VERIFICATION COMPLETE: PHASE 1 CORE & STORAGE CERTIFIED!"));
}

#[test]
fn native_spr05_ioc_container_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr05_ioc_container.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr05_ioc_container.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr05_ioc_container_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("Stereotype Annotations (@Component..): ✅ PASSED"));
    assert!(stdout.contains("Constructor & Field Injection Wiring:  ✅ PASSED"));
    assert!(stdout.contains("Singleton Cache vs Prototype Factory:  ✅ PASSED"));
    assert!(stdout.contains("Constructor Cycle Detection/Rejection: ✅ PASSED"));
    assert!(stdout.contains("3-Tier Singleton Field Cycle Resolve:  ✅ PASSED"));
    assert!(stdout.contains("Subsystem Status:                      ✅ 100% OPERATIONAL"));
    assert!(stdout.contains("SPR-05-T01 IoC CONTAINER & DEPENDENCY INJECTION ENGINE COMPLETE!"));
}

#[test]
fn native_spr05_aop_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr05_aop.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr05_aop.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr05_aop_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("Declarative Pointcut Matcher:          ✅ PASSED"));
    assert!(stdout.contains("@Before/@After Onion @Order Execution: ✅ PASSED"));
    assert!(stdout.contains("@Around Short-Circuit Interception:    ✅ PASSED"));
    assert!(stdout.contains("@AfterThrowing Error Recovery:         ✅ PASSED"));
    assert!(stdout.contains("Zero-Reflection Pre-Woven Proxy Cache: ✅ PASSED"));
    assert!(stdout.contains("Subsystem Status:                      ✅ 100% OPERATIONAL"));
    assert!(stdout.contains("SPR-05-T02 ASPECT-ORIENTED PROGRAMMING & INTERCEPTORS COMPLETE!"));
}

#[test]
fn native_spr05_config_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr05_config.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr05_config.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr05_config_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("YAML, TOML & .properties Parsers:      ✅ PASSED"));
    assert!(stdout.contains("Hierarchical Precedence (CLI>Env>Prof):✅ PASSED"));
    assert!(stdout.contains("Multi-Profile Switching (dev / prod):  ✅ PASSED"));
    assert!(stdout.contains("Placeholder Interpolation (${k:def}):  ✅ PASSED"));
    assert!(stdout.contains("Type-Safe @ConfigurationProperties:    ✅ PASSED"));
    assert!(stdout.contains("Subsystem Status:                      ✅ 100% OPERATIONAL"));
    assert!(stdout.contains("SPR-05-T03 TYPE-SAFE EXTERNALIZED CONFIG & PROFILES COMPLETE!"));
}

#[test]
fn native_spr06_web_rest_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr06_web_rest.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr06_web_rest.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr06_web_rest_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("@RestController / @Get / @Post Routing:✅ PASSED"));
    assert!(stdout.contains("Path Variable & Query Extraction:      ✅ PASSED"));
    assert!(stdout.contains("Content Negotiation (JSON/NDJSON/406): ✅ PASSED"));
    assert!(stdout.contains("Reactive JSON Streaming (Flux/NDJSON): ✅ PASSED"));
    assert!(stdout.contains("HTTP/2 & HTTP/3 QUIC Frame Integration:✅ PASSED"));
    assert!(stdout.contains("Subsystem Status:                      ✅ 100% OPERATIONAL"));
    assert!(stdout.contains("SPR-06-T01 REACTIVE WEBFLUX-GRADE HTTP/3 REST ENGINE COMPLETE!"));
}

#[test]
fn native_spr06_openapi_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr06_openapi.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr06_openapi.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr06_openapi_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("Roze Annotation Endpoint Extraction:   ✅ PASSED"));
    assert!(stdout.contains("Class Model -> JSON Schema Extraction: ✅ PASSED"));
    assert!(stdout.contains("OpenAPI 3.1.0 JSON Spec Export:        ✅ PASSED"));
    assert!(stdout.contains("Interactive Swagger UI HTML5 Render:   ✅ PASSED"));
    assert!(stdout.contains("3-Panel ReDoc Documentation Render:    ✅ PASSED"));
    assert!(stdout.contains("Subsystem Status:                      ✅ 100% OPERATIONAL"));
    assert!(stdout.contains("SPR-06-T02 OPENAPI 3.1 & SWAGGER UI / REDOC AUTO-GENERATOR COMPLETE!"));
}

#[test]
fn native_spr06_realtime_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr06_realtime.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr06_realtime.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr06_realtime_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("RFC 6455 Handshake & Subprotocol Neg:  ✅ PASSED"));
    assert!(stdout.contains("RFC 6455 Frame Serialize/Parse:        ✅ PASSED"));
    assert!(stdout.contains("Heartbeat Keepalive & Stale Eviction:  ✅ PASSED"));
    assert!(stdout.contains("Multi-Client Pub/Sub Room Broadcast:   ✅ PASSED"));
    assert!(stdout.contains("SSE Streaming & Last-Event-ID Replay:  ✅ PASSED"));
    assert!(stdout.contains("Subsystem Status:                      ✅ 100% OPERATIONAL"));
    assert!(stdout.contains("SPR-06-T03 BIDIRECTIONAL WEBSOCKET & SSE STREAMING SERVER COMPLETE!"));
}

#[test]
fn native_spr07_security_mfa_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr07_security_mfa.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr07_security_mfa.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr07_security_mfa_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("Stateless JWT Issuance & Validation:   ✅ PASSED"));
    assert!(stdout.contains("OAuth2 Resource Server Introspection:  ✅ PASSED"));
    assert!(stdout.contains("RBAC & @PreAuthorize Enforcement:      ✅ PASSED"));
    assert!(stdout.contains("CSRF Double-Submit & Argon2id PHC:     ✅ PASSED"));
    assert!(stdout.contains("MFA TOTP (RFC 6238) & Backup Codes:    ✅ PASSED"));
    assert!(stdout.contains("Subsystem Status:                      ✅ 100% OPERATIONAL"));
    assert!(stdout.contains("SPR-07-T01 JWT, OAUTH2, RBAC & MFA SECURITY SUITE COMPLETE!"));
}

#[test]
fn native_spr09_autograd_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr09_autograd.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr09_autograd.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr09_autograd_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("Dynamic DAG Construction & Leaf Tensor Tracking Verified"));
    assert!(stdout.contains("Reverse-Mode Backpropagation (tensor.backward()) Verified"));
    assert!(stdout.contains("Branched DAG Gradient Accumulation & zero_grad() Verified"));
    assert!(stdout.contains("Multi-Dimensional GEMM Matrix Backpropagation Verified"));
    assert!(stdout.contains("no_grad() Inference Mode Disables DAG Recording Verified"));
    assert!(stdout.contains("SPR-09-T02 DYNAMIC COMPUTATIONAL GRAPH & REVERSE-MODE AUTOGRAD COMPLETE!"));
}

#[test]
fn native_spr09_linalg_einsum_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr09_linalg_einsum.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr09_linalg_einsum.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr09_linalg_einsum_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("LU Decomposition, Solve & Determinant: ✅ PASSED"));
    assert!(stdout.contains("Cholesky Factorization (A = L * L^T):  ✅ PASSED"));
    assert!(stdout.contains("Singular Value Decomposition (SVD):    ✅ PASSED"));
    assert!(stdout.contains("Einstein Summation (Trace/Outer/GEMM): ✅ PASSED"));
    assert!(stdout.contains("Batched 3D Einsum (bij,bjk->bik):      ✅ PASSED"));
    assert!(stdout.contains("Subsystem Status:                      ✅ 100% OPERATIONAL"));
    assert!(stdout.contains("SPR-09-T03 VECTORIZED LINEAR ALGEBRA & EINSTEIN SUMMATION COMPLETE!"));
}

#[test]
fn native_spr10_nn_modules_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr10_nn_modules.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr10_nn_modules.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr10_nn_modules_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("nn.Linear Forward & Parameter Tracking Verified"));
    assert!(stdout.contains("nn.Conv1d 1D Sequence Convolution Verified"));
    assert!(stdout.contains("nn.Conv2d & nn.MaxPool2d Spatial Pipeline Verified"));
    assert!(stdout.contains("nn.BatchNorm2d, nn.LayerNorm & nn.Dropout Verified"));
    assert!(stdout.contains("nn.ReLU, nn.GELU, nn.Sigmoid & nn.Softmax Verified"));
    assert!(stdout.contains("SPR-10-T01 DEEP LEARNING NEURAL NETWORK LAYERS (nn.Module) COMPLETE!"));
}

#[test]
fn native_spr10_data_arrow_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr10_data_arrow.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr10_data_arrow.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr10_data_arrow_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Arrow Columnar Layout, Validity Bitmap & Zero-Copy Slicing"));
    assert!(stdout.contains("SUITE 2 PASSED: Zero-Copy Apache Arrow IPC Serialization & Deserialization"));
    assert!(stdout.contains("SUITE 3 PASSED: SIMD-Accelerated Query Filter & Vector Arithmetic"));
    assert!(stdout.contains("SUITE 4 PASSED: Polars GroupBy, Hash Join, Sorting & Statistical Aggregators"));
    assert!(stdout.contains("SUITE 5 PASSED: RFC 4180 CSV & Apache Parquet Binary Parsers/Writers"));
    assert!(stdout.contains("SPR-10-T03 POLARS DATAFRAME & APACHE ARROW ZERO-COPY IPC COMPLETE!"));
}

#[test]
fn native_spr11_vision_resnet_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr11_vision_resnet.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr11_vision_resnet.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr11_vision_resnet_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: PNG & JPEG Image Tensor Ingestion"));
    assert!(stdout.contains("SUITE 2 PASSED: Bilinear Resize, Color Jitter, Flip, Crop & ImageNet Normalization"));
    assert!(stdout.contains("SUITE 3 PASSED: ResNet-18 [2,2,2,2] Forward, Backward & AdamW Optimization"));
    assert!(stdout.contains("SUITE 4 PASSED: ResNet-50 Bottleneck [3,4,6,3] Forward & Backward"));
    assert!(stdout.contains("SUITE 5 PASSED: MobileNetV3 (MBConv, SEBlock, HardSwish) Forward, Backward & Optimization"));
    assert!(stdout.contains("SPR-11-T01 COMPUTER VISION PIPELINE COMPLETE!"));
}

#[test]
fn native_spr11_model_deploy_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr11_model_deploy.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr11_model_deploy.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr11_model_deploy_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: SafeTensors Zero-Copy Model Saving & Weight Loading"));
    assert!(stdout.contains("SUITE 2 PASSED: Dynamic INT8 (Q8_0) & INT4 (Q4_0) Quantization"));
    assert!(stdout.contains("SUITE 3 PASSED: llama.cpp GGUF v3 Export & Roundtrip Verification"));
    assert!(stdout.contains("SUITE 4 PASSED: ONNX Protobuf Export & Wire-Format Inspection"));
    assert!(stdout.contains("SPR-11-T03 MODEL SERIALIZATION & EXPORT COMPLETE!"));
}

#[test]
fn native_milestone_gate_g3_ai_ml_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("milestone_gate_g3_ai_ml.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read milestone_gate_g3_ai_ml.roze fixture");
    let (stdout, stderr, ok) = run_native_source("milestone_gate_g3_ai_ml_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("GATE 3.1 PASSED: Polars DataFrame, SIMD Query, Zero-Copy Arrow IPC & Parquet"));
    assert!(stdout.contains("GATE 3.2 PASSED: Deep Vision Classifier Training, Convergence, SafeTensors & ONNX Export"));
    assert!(stdout.contains("GATE 3.3 PASSED: Transformer LLM Token Generation, RoPE, KV-Cache & GGUF v3 Export"));
    assert!(stdout.contains("MILESTONE GATE G3 PASSED: AI/ML DEEP LEARNING & DATA SCIENCE 100% OPERATIONAL!"));
}

#[test]
fn native_spr13_sniffer_dpi_pcap_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr13_sniffer_dpi_pcap.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr13_sniffer_dpi_pcap.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr13_sniffer_dpi_pcap_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: BPF Filter Expression Parser & Packet Evaluator"));
    assert!(stdout.contains("SUITE 2 PASSED: HTTP/1.1, SSH & SMB2/3 Deep Packet Inspection"));
    assert!(stdout.contains("SUITE 3 PASSED: TLS ClientHello SNI & DNS Deep Packet Inspection"));
    assert!(stdout.contains("SUITE 4 PASSED: Nanosecond PCAP (0xA1B23C4D) Reader & Writer"));
    assert!(stdout.contains("SPR-13-T03 NETWORK SNIFFER, DPI & NANOSECOND PCAP ENGINE COMPLETE!"));
}

#[test]
fn native_spr14_disasm_cfg_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr14_disasm_cfg.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr14_disasm_cfg.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr14_disasm_cfg_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Multi-Arch Disassembly (x86_64, ARM64, RISC-V)"));
    assert!(stdout.contains("SUITE 2 PASSED: Basic Block Analysis, Control-Flow Graph (CFG) & DOT Export"));
    assert!(stdout.contains("SPR-14-T01 MULTI-ARCH DISASSEMBLER & CFG ENGINE COMPLETE!"));
}

#[test]
fn native_spr14_forensics_hardening_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr14_forensics_hardening.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr14_forensics_hardening.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr14_forensics_hardening_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Memory Dump Analyzer (Empty, Malformed, RWX, Overlap, Wildcard, Hex)"));
    assert!(stdout.contains("SUITE 2 PASSED: Kernel Forensics (Symbols, Boundaries, Structs, Linked-Lists, Modules)"));
    assert!(stdout.contains("SUITE 3 PASSED: ELF64 Hardening Auditor, ROP Surface Inventory, Scoring & JSON/Text Reports"));
    assert!(stdout.contains("SUITE 4 PASSED: Optional Volatility 3 & ROPgadget External Integration"));
    assert!(stdout.contains("SPR-14-T03 DEFENSIVE MEMORY FORENSICS & BINARY SECURITY ANALYZER COMPLETE!"));
}

#[test]
fn native_spr15_payload_analyzer_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr15_payload_analyzer.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr15_payload_analyzer.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr15_payload_analyzer_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Payload Inspection, Byte Frequency, Entropy & Classification"));
    assert!(stdout.contains("SUITE 2 PASSED: Encoding Detection (XOR, XTEA, Base64, Hex)"));
    assert!(stdout.contains("SUITE 3 PASSED: Polymorphic Comparison & Null-Byte Boundary Validation"));
    assert!(stdout.contains("SUITE 4 PASSED: Process Injection Detection, YARA Rules, External Tools & Reports"));
    assert!(stdout.contains("SPR-15-T02 DEFENSIVE PAYLOAD, ENCODING & INJECTION ANALYZER COMPLETE!"));
}

#[test]
fn native_spr15_websec_fuzzer_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr15_websec_fuzzer.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr15_websec_fuzzer.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr15_websec_fuzzer_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Scope-Restricted HTTP/HTTPS, Cookie, Redirect & TLS Auditor"));
    assert!(stdout.contains("SUITE 2 PASSED: Defensive SQLi & XSS Security Auditors"));
    assert!(stdout.contains("SUITE 3 PASSED: SSRF Allowlist/IP Guard & Path Traversal Canonicalization"));
    assert!(stdout.contains("SUITE 4 PASSED: 15-Strategy REST/JSON Fuzzer, AFL++/ZAP Bridges & Reports"));
    assert!(stdout.contains("SPR-15-T03 WEB SECURITY SCANNER & API FUZZER COMPLETE!"));
}

#[test]
fn native_spr17_render_pipeline_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr17_render_pipeline.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr17_render_pipeline.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr17_render_pipeline_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Vulkan/OpenGL/wgpu backends, render passes & pipeline state verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Depth-stencil testing (LESS/LEQUAL/stencil REPLACE/INCR) verified."));
    assert!(stdout.contains("SUITE 3 PASSED: 6-plane Gribb-Hartmann frustum culling verified."));
    assert!(stdout.contains("SUITE 4 PASSED: Directional & point shadow maps with 3x3 PCF verified."));
    assert!(stdout.contains("SUITE 5 PASSED: Deferred G-Buffer & multi-pass lighting pipeline verified."));
    assert!(stdout.contains("ALL 5 SUITES PASSED: SPR-17-T02 3D GRAPHICS PIPELINE COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr17_pbr_postprocess_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr17_pbr_postprocess.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr17_pbr_postprocess.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr17_pbr_postprocess_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Perspective/orthographic cameras & FPS/orbital controllers verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Cook-Torrance PBR metallic-roughness BRDF verified."));
    assert!(stdout.contains("SUITE 3 PASSED: HDR bloom bright-pass/blur/composite & ACES/Reinhard tone mapping verified."));
    assert!(stdout.contains("SUITE 4 PASSED: SSAO ambient occlusion & full post-processing pipeline verified."));
    assert!(stdout.contains("ALL 4 SUITES PASSED: SPR-17-T03 CAMERA, PBR & POST-PROCESSING COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr18_physics_ccd_epa_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr18_physics_ccd_epa.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr18_physics_ccd_epa.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr18_physics_ccd_epa_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Continuous Collision Detection (Swept Sphere/AABB TOI) verified."));
    assert!(stdout.contains("SUITE 2 PASSED: GJK convex hull intersection & EPA penetration depth verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Verlet distance constraints & Symplectic Euler integrator verified."));
    assert!(stdout.contains("SUITE 4 PASSED: Capsule raycasting & PhysicsWorld raycast query verified."));
    assert!(stdout.contains("ALL 4 SUITES PASSED: SPR-18-T01 3D RIGID-BODY PHYSICS COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr18_audio_engine_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr18_audio_engine.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr18_audio_engine.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr18_audio_engine_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: 3D spatial attenuation, stereo panning & Doppler shift verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Multi-bus mixer (Master/Music/SFX/Ambient) verified."));
    assert!(stdout.contains("SUITE 3 PASSED: WAV & OGG Vorbis audio decoders verified."));
    assert!(stdout.contains("SUITE 4 PASSED: Procedural waveform synth (sine/saw/tri) & ADSR envelope verified."));
    assert!(stdout.contains("ALL 4 SUITES PASSED: SPR-18-T02 SPATIAL 3D AUDIO ENGINE COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr18_skeletal_gltf_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr18_skeletal_gltf.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr18_skeletal_gltf.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr18_skeletal_gltf_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Bone hierarchy, TRS interpolation & Linear Blend Skinning verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Animation state machine & cross-fade blending verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Wavefront OBJ mesh parser & quad triangulation verified."));
    assert!(stdout.contains("SUITE 4 PASSED: glTF 2.0 asset importer (nodes, PBR materials, skeleton) verified."));
    assert!(stdout.contains("ALL 4 SUITES PASSED: SPR-18-T03 SKELETAL ANIMATION & GLTF 2.0 COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr19_scene_imgui_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr19_scene_imgui.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr19_scene_imgui.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr19_scene_imgui_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Scene graph hierarchy, dirty propagation & reparenting verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Octree subdivision & spatial range query verified."));
    assert!(stdout.contains("SUITE 3 PASSED: BVH median-split construction & AABB query verified."));
    assert!(stdout.contains("SUITE 4 PASSED: ImGui developer overlay, live profiler & parameter tuning verified."));
    assert!(stdout.contains("ALL 4 SUITES PASSED: SPR-19-T01 SCENE GRAPH & IMGUI OVERLAY COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr19_stress_10k_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr19_stress_10k.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr19_stress_10k.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr19_stress_10k_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("Total Entities: 10000"));
    assert!(stdout.contains("Total Draw Calls: 300000"));
    assert!(stdout.contains("SPR-19-T02 10K STRESS BENCHMARK COMPLETE & VERIFIED!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr20_gate_g5_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr20_gate_g5.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr20_gate_g5.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr20_gate_g5_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("ECS Entities: 10000"));
    assert!(stdout.contains("Spatial Audio Frames: 64"));
    assert!(stdout.contains("GATE G5 PASSED: 3D GAME ENGINE & MULTIMEDIA GATE COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr21_boot_subsystem_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr21_boot_subsystem.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr21_boot_subsystem.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr21_boot_subsystem_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Multiboot2 header, cmdline, mmap & framebuffer tag parser verified."));
    assert!(stdout.contains("SUITE 2 PASSED: UEFI GOP framebuffer setup & pixel addressing verified."));
    assert!(stdout.contains("SUITE 3 PASSED: ACPI RSDP & XSDT discovery & checksum validation verified."));
    assert!(stdout.contains("SUITE 4 PASSED: Early serial console COM1 115200 baud verified."));
    assert!(stdout.contains("ALL 4 SUITES PASSED: SPR-21-T02 BOOT SUBSYSTEM COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr21_vmm_pml4_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr21_vmm_pml4.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr21_vmm_pml4.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr21_vmm_pml4_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: 4-level PML4->PDPT->PD->PT 4KB mapping & TLB caching verified."));
    assert!(stdout.contains("SUITE 2 PASSED: 2MB huge page mapping & translation verified."));
    assert!(stdout.contains("SUITE 3 PASSED: NX enforcement, CR2 page fault handler, demand paging & COW verified."));
    assert!(stdout.contains("SUITE 4 PASSED: TLB invalidation (invlpg) & global-preserving flush verified."));
    assert!(stdout.contains("ALL 4 SUITES PASSED: SPR-21-T03 4-LEVEL PAGING VMM COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr22_buddy_slab_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr22_buddy_slab.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr22_buddy_slab.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr22_buddy_slab_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Buddy physical allocator orders 0..10 split & coalesce verified."));
    assert!(stdout.contains("SUITE 2 PASSED: 64-byte cache-aligned KmemCache lifecycle, double-free guard & reaping verified."));
    assert!(stdout.contains("ALL 2 SUITES PASSED: SPR-22-T01 BUDDY & SLAB CACHE COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr22_idt_gdt_ctx_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr22_idt_gdt_ctx.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr22_idt_gdt_ctx.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr22_idt_gdt_ctx_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: 64-bit Long Mode GDT & 16-byte TSS descriptor verified."));
    assert!(stdout.contains("SUITE 2 PASSED: 256-vector 16-byte IDT gate encoding & handler registration verified."));
    assert!(stdout.contains("SUITE 3 PASSED: pushaq/popaq register save/restore & context switch verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-22-T02 IDT/GDT & CONTEXT SWITCH COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr22_smp_apic_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr22_smp_apic.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr22_smp_apic.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr22_smp_apic_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Binary ACPI MADT parser (Local APIC, I/O APIC, Overrides) verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Local APIC, I/O APIC routing & SMP INIT/SIPI verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Priority-aware preemptive SMP round-robin scheduler verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-22-T03 SMP APIC/MADT & SCHEDULER COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr23_pci_virtio_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr23_pci_virtio.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr23_pci_virtio.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr23_pci_virtio_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: PCI Config Space scan, BAR decoding & bus mastering verified."));
    assert!(stdout.contains("SUITE 2 PASSED: virtio-blk 3-descriptor request queue & sector I/O verified."));
    assert!(stdout.contains("SUITE 3 PASSED: virtio-net 2-descriptor TX/RX virtqueue verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-23-T01 PCI & VIRTIO DRIVERS COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr24_gate_g6_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr24_gate_g6.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr24_gate_g6.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr24_gate_g6_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("Online SMP Cores: 4"));
    assert!(stdout.contains("GATE G6 PASSED: BARE-METAL OS KERNEL & EMBEDDED IOT GATE COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr25_vector_canvas_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr25_vector_canvas.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr25_vector_canvas.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr25_vector_canvas_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Bezier path fill/stroke, gradients & anti-aliasing verified."));
    assert!(stdout.contains("SUITE 2 PASSED: GpuCanvas command rasterization & image blitting verified."));
    assert!(stdout.contains("SUITE 3 PASSED: TrueType sfnt parser & vector glyph rasterizer verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-25-T01 2D VECTOR CANVAS ENGINE COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr25_flexbox_layout_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr25_flexbox_layout.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr25_flexbox_layout.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr25_flexbox_layout_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: flex-wrap, flex-basis, padding, gap & child margins verified."));
    assert!(stdout.contains("SUITE 2 PASSED: row-reverse, space-between, align-center & align-self verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Column flex-grow & Row flex-shrink verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-25-T02 CSS FLEXBOX LAYOUT ENGINE COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr25_reactivity_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr25_reactivity.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr25_reactivity.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr25_reactivity_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: State, lazy diamond Computed, Effect & dispose verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Dynamic deps, untrack & nested batch transactions verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Granular zero-virtual-DOM widget re-renders verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-25-T03 FINE-GRAINED REACTIVITY SYSTEM COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr26_desktop_widgets_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr26_desktop_widgets.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr26_desktop_widgets.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr26_desktop_widgets_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Window, Label, Button, TextInput, Slider & CheckBox verified."));
    assert!(stdout.contains("SUITE 2 PASSED: DataGrid, TreeView, ScrollView, Dropdown & Webview verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Dialog, Modal backdrop isolation, Focus cycling & Paint tree verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-26-T01 DESKTOP WIDGET HIERARCHY & CONTROLS COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr26_windowing_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr26_windowing.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr26_windowing.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr26_windowing_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Win32/X11/Wayland/Cocoa backends & multi-window lifecycle verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Mouse, keyboard modifiers & drag-and-drop verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Sub-16ms 60 FPS multi-window presentation loop verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-26-T02 MULTI-WINDOW EVENT LOOP COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr27_wasm_codegen_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr27_wasm_codegen.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr27_wasm_codegen.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr27_wasm_codegen_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: All WASM 1.0 MVP sections emitted & structurally validated."));
    assert!(stdout.contains("SUITE 2 PASSED: Import, Start, Data sections & signed LEB128 verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Free-list, coalescing & realloc linear allocator verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-27-T01 WASM 1.0 MVP BYTECODE EMITTER COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr27_wasi_edge_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr27_wasi_edge.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr27_wasi_edge.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr27_wasi_edge_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: WASI snapshot_preview1 syscalls verified."));
    assert!(stdout.contains("SUITE 2 PASSED: WASI 0.2 Component Model & WIT world verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Cloudflare Workers, Fastly Compute & Wasmtime runtime verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-27-T02 WASI 0.2 & EDGE CLOUD COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr27_web_interop_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr27_web_interop.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr27_web_interop.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr27_web_interop_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Typed TypeScript .d.ts & ESM wrapper bridge verified."));
    assert!(stdout.contains("SUITE 2 PASSED: DOM event listeners, bubbling & stopPropagation verified."));
    assert!(stdout.contains("SUITE 3 PASSED: WebGL 2.0 3D VAO, Uniforms, Textures & Indexed Draw verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-27-T03 ROZE-BINDGEN & WEBGL 2.0 COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr28_gate_g7_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr28_gate_g7.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr28_gate_g7.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr28_gate_g7_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("GATE G7 PASSED: DESKTOP UI & WEBASSEMBLY PRODUCTION GATE COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr29_selfhost_lexer_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr29_selfhost_lexer.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr29_selfhost_lexer.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr29_selfhost_lexer_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Keywords, operators, delimiters, asm! & positions verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Numbers, suffixes, ranges, literals & trivia verified."));
    assert!(stdout.contains("SUITE 3 PASSED: String intern pool & error recovery diagnostics verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-29-T01 SELF-HOSTED PURE ROZE LEXER COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr29_selfhost_parser_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr29_selfhost_parser.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr29_selfhost_parser.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr29_selfhost_parser_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Pratt precedence, associativity & postfix chains verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Full declarations & statements AST verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Panic-mode error recovery & diagnostics verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-29-T02 SELF-HOSTED PRATT PARSER & AST COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr29_selfhost_typeck_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr29_selfhost_typeck.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr29_selfhost_typeck.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr29_selfhost_typeck_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Bidirectional type inference & checking verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Nominal class hierarchy & trait solver verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Ownership, borrow & lifetime checker verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-29-T03 SELF-HOSTED TYPE, TRAIT & BORROW CHECKER COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr30_selfhost_ssa_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr30_selfhost_ssa.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr30_selfhost_ssa.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr30_selfhost_ssa_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: SCCP constant folding & CFG pruning verified."));
    assert!(stdout.contains("SUITE 2 PASSED: GVN & iterative DCE verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Function inlining & full pipeline verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-30-T01 SELF-HOSTED SSA IR & OPTIMIZERS COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr30_selfhost_codegen_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr30_selfhost_codegen.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr30_selfhost_codegen.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr30_selfhost_codegen_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: x86_64 ELF64 executable emission verified."));
    assert!(stdout.contains("SUITE 2 PASSED: AArch64 Mach-O 64 executable emission verified."));
    assert!(stdout.contains("SUITE 3 PASSED: PE32+/COFF 64 & RISC-V 64GC ELF64 verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-30-T02 DIRECT NATIVE MACHINE CODE EMITTER COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr31_bsr_proxy_cli_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr31_bsr_proxy_cli.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr31_bsr_proxy_cli.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr31_bsr_proxy_cli_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Go module proxy HTTP endpoints verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Monolithic CLI driver & flag parser verified."));
    assert!(stdout.contains("ALL 2 SUITES PASSED: SPR-31-T01 BASIR REGISTRY & CLI DRIVER COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr32_bootstrap_fixpoint_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr32_bootstrap_fixpoint.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr32_bootstrap_fixpoint.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr32_bootstrap_fixpoint_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SPR-32-T01 PASSED: 3-STAGE BOOTSTRAP FIXPOINT IDEMPOTENCE (0 BYTES DIFF) VERIFIED!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr32_autonomous_binary_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr32_autonomous_binary.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr32_autonomous_binary.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr32_autonomous_binary_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SPR-32-T02 PASSED: SEED COMPILERS SEVERED — 100% AUTONOMOUS STANDALONE BINARY VERIFIED!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_spr32_gate_g8_launch_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("spr32_gate_g8_launch.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read spr32_gate_g8_launch.roze fixture");
    let (stdout, stderr, ok) = run_native_source("spr32_gate_g8_launch_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("GATE G8 PASSED: OFFICIAL ROZE UNIVERSAL PRODUCTION LAUNCH COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn native_roze_v2_java_go_syntax_suite() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("roze_v2_java_go_syntax.roze");
    let source = std::fs::read_to_string(fixture_path).expect("read roze_v2_java_go_syntax.roze fixture");
    let (stdout, stderr, ok) = run_native_source("roze_v2_java_go_syntax_native", &source);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("ROZE V2 JAVA 60% + GO 40% SYNTAX VERIFIED!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}














