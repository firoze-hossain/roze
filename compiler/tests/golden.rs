// compiler/tests/golden.rs
//
// End-to-end "golden output" tests: build and run a real .roze fixture
// through the actual `roze` binary (not just its internal library
// functions), and assert its stdout matches exactly. These are what
// would have caught essentially every bug fixed across this project's
// recent history automatically, instead of by manual inspection.
//
// Needs a JDK (`javac`/`java`) on PATH, same as using the compiler
// normally -- see the CI workflows for how that's provisioned.
use std::path::{Path, PathBuf};
use std::process::Command;

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures")
}

/// A scratch directory for one test to build/run its fixture in, so
/// parallel tests never fight over the same generated .java/.class
/// files.
fn scratch_dir(test_name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("roze-golden-{}", test_name));
    let _ = std::fs::remove_dir_all(&dir); // start clean if a previous run left one behind
    std::fs::create_dir_all(&dir).expect("create scratch dir for golden test");
    dir
}

/// Copies `fixture` into a fresh scratch dir, runs `roze run <fixture>`
/// there, and returns (stdout, stderr, success).
fn run_fixture(fixture: &str) -> (String, String, bool) {
    let dir = scratch_dir(fixture.trim_end_matches(".roze"));
    std::fs::copy(fixtures_dir().join(fixture), dir.join(fixture))
        .unwrap_or_else(|e| panic!("failed to copy fixture {}: {}", fixture, e));

    let output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("run")
        .arg(fixture)
        .current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");

    (
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
        output.status.success(),
    )
}

/// Like `run_fixture`, but passes `--classpath` through to `roze run`
/// (needed for the SQL intrinsics, which require a JDBC driver on the
/// classpath -- see sql_connect_query_execute_against_a_real_database).
fn run_fixture_with_classpath(fixture: &str, classpath: &str) -> (String, String, bool) {
    let dir = scratch_dir(fixture.trim_end_matches(".roze"));
    std::fs::copy(fixtures_dir().join(fixture), dir.join(fixture))
        .unwrap_or_else(|e| panic!("failed to copy fixture {}: {}", fixture, e));

    let output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("run")
        .arg(fixture)
        .arg("--classpath")
        .arg(classpath)
        .current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");

    (
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
        output.status.success(),
    )
}
/// progress messages ("🔤 Lexer: N tokens", etc). Everything the program
/// itself printed comes after the "🚀 Running: <name>" line.
///
/// Also normalizes line endings: Java's `println` emits the platform
/// line separator (`\r\n` on Windows, `\n` elsewhere), but the expected
/// strings in these tests are written once, in Unix style. Without this,
/// every test here fails on Windows despite the program's output being
/// perfectly correct -- a difference in line-ending convention, not a
/// compiler bug.
fn program_output(stdout: &str) -> String {
    let after_running = match stdout.split_once("🚀 Running:") {
        Some((_, after)) => after.split_once('\n').map(|(_, rest)| rest.to_string()).unwrap_or_default(),
        None => stdout.to_string(),
    };
    after_running.replace("\r\n", "\n")
}

#[cfg(test)]
mod program_output_tests {
    use super::program_output;

    #[test]
    fn normalizes_windows_line_endings() {
        let windows_style = "🌹 Roze Compiler v0.1\r\n📁 Compiling: x.roze\r\n🚀 Running: x\r\nhello\r\nworld\r\n";
        assert_eq!(program_output(windows_style).trim_end(), "hello\nworld");
    }

    #[test]
    fn leaves_unix_line_endings_unchanged() {
        let unix_style = "🌹 Roze Compiler v0.1\n📁 Compiling: x.roze\n🚀 Running: x\nhello\nworld\n";
        assert_eq!(program_output(unix_style).trim_end(), "hello\nworld");
    }
}

#[test]
fn hello_world() {
    let (stdout, stderr, ok) = run_fixture("hello.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(program_output(&stdout).trim_end(), "Hello, golden world!");
}

#[test]
fn if_else_and_while() {
    let (stdout, stderr, ok) = run_fixture("control_flow.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(program_output(&stdout).trim_end(), "positive\nnegative\nzero\n0\n1\n2");
}

#[test]
fn for_loop() {
    let (stdout, stderr, ok) = run_fixture("for_loop.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(program_output(&stdout).trim_end(), "0\n1\n2\n3\n4\nsum=55");
}

#[test]
fn core_intrinsics() {
    let (stdout, stderr, ok) = run_fixture("core_intrinsics.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "ROZE\nroze\n4\nfoobar\n42\n9\n3\n123\n457\ntrue\ntrue";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn import_core_module() {
    let (stdout, stderr, ok) = run_fixture("import_core.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(program_output(&stdout).trim_end(), "10\n0\n-1\n1\n0\n36\nababab");
}

#[test]
fn string_equality_uses_content_not_reference() {
    let (stdout, stderr, ok) = run_fixture("string_equality.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(program_output(&stdout).trim_end(), "true\nfalse\ntrue");
}

#[test]
fn syntax_error_reports_cleanly_and_never_leaks_a_backtrace() {
    let dir = scratch_dir("syntax_error");
    std::fs::write(dir.join("broken.roze"), "func main() {\n    println(\"hi\")\n").unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("broken.roze")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");

    assert!(!output.status.success(), "a program with a missing '}}' should fail to build");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Parse error"), "expected a parse error, got:\n{}", stderr);
    assert!(stderr.contains("-->"), "expected a file:line:column pointer, got:\n{}", stderr);
    assert!(!stderr.contains("std::rt::lang_start"), "leaked a Rust panic backtrace:\n{}", stderr);
    assert!(!stderr.contains("Stack backtrace"), "leaked a Rust panic backtrace:\n{}", stderr);
}

#[test]
fn type_error_reports_cleanly() {
    let dir = scratch_dir("type_error");
    std::fs::write(
        dir.join("bad_return.roze"),
        "func add(a: int, b: int) -> int {\n    return \"nope\";\n}\nfunc main() {\n    println(add(1, 2));\n}\n",
    ).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("bad_return.roze")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Type error"), "expected a type error, got:\n{}", stderr);
    assert!(stderr.contains("bad_return.roze:2:"), "expected it to point at line 2, got:\n{}", stderr);
}

#[test]
fn source_file_in_a_subdirectory_compiles_and_runs() {
    // The exact bug this guards against: passing a path with a
    // directory component (e.g. "tests\test.roze" on Windows,
    // "subdir/test.roze" here) used to embed the *entire path* --
    // separator and all -- as the literal Java class name, producing
    // invalid Java ("illegal character: '\'" / similarly for other
    // separators the naive split('/') didn't handle).
    let dir = scratch_dir("subdirectory_source");
    let subdir = dir.join("subdir");
    std::fs::create_dir_all(&subdir).unwrap();
    std::fs::write(subdir.join("nested.roze"), "func main() { println(\"hi from a subdirectory\"); }\n").unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("run")
        .arg("subdir/nested.roze")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");

    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(program_output(&stdout).trim_end(), "hi from a subdirectory");
}

#[test]
fn float_arithmetic_functions_and_intrinsics_are_correct() {
    let (stdout, stderr, ok) = run_fixture("floats.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(
        program_output(&stdout).trim_end(),
        "3.14\n5.140000000000001\n1.1400000000000001\n6.28\n1.57\n8.14\n8.14\ntrue\nfalse\n-3.14\n5.0\n3.14\n5\n3.14\n7\n7.5\n2.0\ntrue\nfalse\n3.14\n4.0"
    );
}

#[test]
fn java_reserved_words_as_identifiers_compile_and_run_correctly() {
    // The exact bug from ROADMAP.md's "Known issue found but not yet
    // fixed" section: a Roze function/variable/parameter/loop-variable
    // name that happens to be a Java keyword used to fail to compile,
    // since codegen emitted Roze identifiers verbatim.
    let (stdout, stderr, ok) = run_fixture("reserved_words.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(
        program_output(&stdout).trim_end(),
        "ok\n5\n42\nhello\nworld\n0\n1\n2"
    );
}

#[test]
fn classes_construction_field_access_and_mutation() {
    let (stdout, stderr, ok) = run_fixture("classes.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert_eq!(
        program_output(&stdout).trim_end(),
        "3\n4\n25\n116\nHello, Alice! You are 30.\nHello, Bob! You are 25.\nAlice\nHello, Alice! You are 31."
    );
}

#[test]
fn missing_import_reports_cleanly() {
    let dir = scratch_dir("missing_import");
    std::fs::write(
        dir.join("main.roze"),
        "import \"does_not_exist\";\nfunc main() {\n    println(\"hi\");\n}\n",
    ).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("main.roze")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Import error"), "expected an import error, got:\n{}", stderr);
}

#[test]
fn collections_list_and_map() {
    let (stdout, stderr, ok) = run_fixture("collections.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "3\napple\nblueberry\n2\nblueberry\nfalse\n2\n30\ntrue\nfalse\n1\nfalse";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn file_io_read_write_append_delete() {
    let (stdout, stderr, ok) = run_fixture("file_io.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "true\nHello from Roze!\nHello from Roze!\nSecond line\n2\nHello from Roze!\nSecond line\ntrue\nfalse";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

/// A minimal, hand-rolled HTTP/1.1 server for testing `http_get`/
/// `http_post` against real network I/O without depending on any
/// external network access -- loopback-only, so this works the same
/// regardless of the sandbox/CI environment's network policy. Handles
/// exactly the two requests the network golden test below makes, then
/// its thread finishes.
mod test_http_server {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};

    pub fn start() -> (u16, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("failed to bind test HTTP server");
        let port = listener.local_addr().unwrap().port();

        let handle = std::thread::spawn(move || {
            for stream in listener.incoming().take(2) {
                if let Ok(mut stream) = stream {
                    handle_one_request(&mut stream);
                }
            }
        });

        (port, handle)
    }

    fn handle_one_request(stream: &mut TcpStream) {
        let mut buf = [0u8; 8192];
        let mut request = Vec::new();

        loop {
            let n = stream.read(&mut buf).unwrap_or(0);
            if n == 0 {
                break;
            }
            request.extend_from_slice(&buf[..n]);
            if request.windows(4).any(|w| w == b"\r\n\r\n") {
                break;
            }
        }

        let header_end = request.windows(4).position(|w| w == b"\r\n\r\n").unwrap_or(request.len());
        let header_text = String::from_utf8_lossy(&request[..header_end]).to_string();
        let request_line = header_text.lines().next().unwrap_or("");
        let mut parts = request_line.split_whitespace();
        let method = parts.next().unwrap_or("GET").to_string();
        let path = parts.next().unwrap_or("/").to_string();

        let content_length: usize = header_text
            .lines()
            .find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().to_string()))
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);

        let body_start = (header_end + 4).min(request.len());
        let mut body = request[body_start..].to_vec();
        while body.len() < content_length {
            let n = stream.read(&mut buf).unwrap_or(0);
            if n == 0 {
                break;
            }
            body.extend_from_slice(&buf[..n]);
        }
        let body_text = String::from_utf8_lossy(&body).to_string();

        let response_body = if method == "GET" {
            format!("hello from GET {}", path)
        } else {
            format!("echo: {}", body_text)
        };

        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            response_body.len(),
            response_body
        );
        let _ = stream.write_all(response.as_bytes());
        let _ = stream.flush();
    }
}

#[test]
fn network_http_get_and_post_against_a_local_server() {
    let (port, _server) = test_http_server::start();

    let dir = scratch_dir("network");
    let source = format!(
        "func main() {{\n    println(http_get(\"http://127.0.0.1:{port}/hello\"));\n    println(http_post(\"http://127.0.0.1:{port}/echo\", \"some data\"));\n}}\n",
        port = port,
    );
    std::fs::write(dir.join("network_test.roze"), source).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("run")
        .arg("network_test.roze")
        .current_dir(&dir)
        .output()
        .expect("failed to invoke the roze binary");

    assert!(
        output.status.success(),
        "build/run failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        program_output(&stdout).trim_end(),
        "hello from GET /hello\necho: some data"
    );
}

#[test]
fn json_encode_and_decode() {
    let (stdout, stderr, ok) = run_fixture("json.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "Alice\n30\nreading\ncycling\n4\n1\nfour";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn http_server_accepts_and_responds_to_real_client_requests() {
    use std::io::{BufRead, BufReader, Read, Write};

    // Reserve a free port by briefly binding it in this test process,
    // then release it immediately for the Roze server subprocess to
    // bind -- a standard (if not airtight) pattern for picking a free
    // port to hand to a child process.
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();

    let dir = scratch_dir("http_server");
    let source = format!(
        "func main() {{\n    \
            let server = http_server_start({port});\n    \
            println(\"SERVER_READY\");\n    \
            let req1 = http_server_accept(server);\n    \
            http_server_respond(req1, 200, \"hello from roze server\");\n    \
            let req2 = http_server_accept(server);\n    \
            http_server_respond(req2, 201, \"got: \" + map_get(req2, \"body\"));\n    \
            http_server_stop(server);\n\
        }}\n",
        port = port,
    );
    std::fs::write(dir.join("server_test.roze"), source).unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("run")
        .arg("server_test.roze")
        .current_dir(&dir)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("failed to spawn the roze binary");

    // Wait for the "SERVER_READY" marker (printed right after the
    // ServerSocket is bound, so the port is genuinely already accepting
    // connections into its backlog by the time we see it) rather than
    // an arbitrary sleep.
    let stdout_pipe = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout_pipe);
    let mut saw_ready = false;
    for _ in 0..200 {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        if line.trim() == "SERVER_READY" {
            saw_ready = true;
            break;
        }
    }
    assert!(saw_ready, "server never printed its ready marker");

    // First request: plain GET.
    let mut client1 = std::net::TcpStream::connect(("127.0.0.1", port)).expect("connect (GET)");
    client1.write_all(b"GET /greet HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").unwrap();
    let mut response1 = String::new();
    client1.read_to_string(&mut response1).unwrap();
    assert!(response1.contains("200"), "expected a 200 status, got:\n{}", response1);
    assert!(response1.ends_with("hello from roze server"), "unexpected body:\n{}", response1);

    // Second request: POST with a body, echoed back by the server.
    let body = "some payload";
    let mut client2 = std::net::TcpStream::connect(("127.0.0.1", port)).expect("connect (POST)");
    let request2 = format!(
        "POST /submit HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    client2.write_all(request2.as_bytes()).unwrap();
    let mut response2 = String::new();
    client2.read_to_string(&mut response2).unwrap();
    assert!(response2.contains("201"), "expected a 201 status, got:\n{}", response2);
    assert!(response2.ends_with("got: some payload"), "unexpected body:\n{}", response2);

    let status = child.wait().expect("failed to wait on the server process");
    assert!(status.success(), "the roze server process should exit cleanly after handling both requests");
}

/// SQL is the one intrinsic family that fundamentally needs something
/// Roze can't provide itself: a real JDBC driver on the classpath (the
/// JDK ships no database driver at all, for any database -- see
/// stdlib/src/sql.roze). Rather than either committing a driver jar to
/// this repo or skipping SQL testing entirely, this test is gated on an
/// environment variable pointing at one: set `ROZE_TEST_JDBC_JAR` to a
/// driver jar's path (e.g. an H2 jar) to actually exercise it. The CI
/// workflow downloads one and sets this for exactly that reason -- see
/// .github/workflows/test.yml. Without it, the test explicitly skips
/// (with a clear message) rather than silently reporting a pass for
/// something that was never run.
#[test]
fn sql_connect_query_execute_against_a_real_database() {
    let jar = match std::env::var("ROZE_TEST_JDBC_JAR") {
        Ok(path) if !path.is_empty() => path,
        _ => {
            eprintln!("skipping sql_connect_query_execute_against_a_real_database: set ROZE_TEST_JDBC_JAR to a JDBC driver jar (e.g. an H2 jar) to run it");
            return;
        }
    };

    let (stdout, stderr, ok) = run_fixture_with_classpath("sql.roze", &jar);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "2\nAlice\n30\nBob\n1\n31\ndone";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn result_and_option_types_and_safe_error_propagation() {
    let (stdout, stderr, ok) = run_fixture("result_option.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "\
true\n\
false\n\
false\n\
true\n\
42\n\
100\n\
true\n\
apple\n\
true\n\
not found\n\
localhost\n\
default_db\n\
true\n\
false\n\
false\n\
true\n\
operation succeeded\n\
connection refused\n\
fallback value\n\
true\n\
500\n\
true\n\
true\n\
true\n\
true\n\
Safe I/O in Roze\n\
true\n\
21\n\
true\n\
1020\n\
true\n\
roze_lang\n\
true";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn try_operator_type_errors_report_cleanly() {
    let dir = scratch_dir("try_type_errors");

    // 1. Result ? inside int function
    std::fs::write(
        dir.join("bad_ret_type.roze"),
        "func f() -> int { let res = Ok(1); let val = res?; return val; } func main() {}\n",
    ).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("bad_ret_type.roze")
        .current_dir(&dir)
        .output()
        .expect("invoke roze");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("The '?' operator on a Result requires the enclosing function to return Result"), "got:\n{}", stderr);

    // 2. Option ? inside Result function
    std::fs::write(
        dir.join("option_in_result.roze"),
        "func f() -> Result { let opt = Some(1); let val = opt?; return Ok(val); } func main() {}\n",
    ).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("option_in_result.roze")
        .current_dir(&dir)
        .output()
        .expect("invoke roze");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("The '?' operator on an Option requires the enclosing function to return Option"), "got:\n{}", stderr);

    // 3. ? on integer
    std::fs::write(
        dir.join("try_on_int.roze"),
        "func f() -> int { let x = 42; return x?; } func main() {}\n",
    ).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("try_on_int.roze")
        .current_dir(&dir)
        .output()
        .expect("invoke roze");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("The '?' operator can only be used on Result or Option"), "got:\n{}", stderr);
}

#[test]
fn enums_and_pattern_matching() {
    let (stdout, stderr, ok) = run_fixture("enums_pattern_matching.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "\
color is red
color is green
color is blue
300
20
0
action: quit
action: move
100
250
action: write
Hello Roze enums!
action: change_color
255
128
0
got circle
10
got something else
got something else";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn closures_and_first_class_functions() {
    let (stdout, stderr, ok) = run_fixture("closures.roze");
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
closures working smoothly!";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn generics_and_parametric_polymorphism() {
    let (stdout, stderr, ok) = run_fixture("generics.roze");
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
fn traits_and_dynamic_dispatch() {
    let (stdout, stderr, ok) = run_fixture("traits.roze");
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
fn c_ffi_on_jvm() {
    let (stdout, stderr, ok) = run_fixture("ffi.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let out = program_output(&stdout);
    assert!(out.contains("Hello from C FFI!"));
    assert!(out.contains("42"));
}

#[test]
fn concurrency_threads_and_channels() {
    let (stdout, stderr, ok) = run_fixture("concurrency.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "\
42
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
fn green_threads_m_n_concurrency() {
    let (stdout, stderr, ok) = run_fixture("green_threads_m_n.roze");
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
fn concurrent_async_http_server_and_router() {
    let (stdout, stderr, ok) = run_fixture("web_server.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "\
123
admin
Roze Server
42
assets/styles/main.css
100
200
5";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn unsafe_raw_pointers_and_direct_memory() {
    let (stdout, stderr, ok) = run_fixture("unsafe_memory.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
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
fn rozeboot_enterprise_framework_core() {
    let (stdout, stderr, ok) = run_fixture("rozeboot_core.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "\
time_sec_ok
time_ms_ok
true
false
admin_user_42
SUPER_ADMIN
false
SELECT id, username, email FROM users WHERE role = 'admin' AND status = 1 ORDER BY created_at DESC LIMIT 25 OFFSET 50
DELETE FROM sessions WHERE user_id = '42'
INSERT INTO users (name) VALUES ('Charlie')
UPDATE users SET status = 'suspended' WHERE id = '10'
UserController
/api/v1
3
RozeBootShowcaseApp
8080
1
3";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn rozeboot_enterprise_web_server_with_jwt_auth() {
    let (stdout, stderr, ok) = run_fixture("rozeboot_server.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let out = program_output(&stdout);
    assert!(out.contains("RozeBoot Enterprise Framework"), "stdout missing banner:\n{}", out);
    assert!(out.contains("UP"), "missing /info UP:\n{}", out);
    assert!(out.contains("Unauthorized"), "missing 401 unauthorized:\n{}", out);
    assert!(out.contains("1001"), "missing order id 1001:\n{}", out);
    assert!(out.contains("ADMIN"), "missing authorized ADMIN role:\n{}", out);
}

#[test]
fn rozeboot_connection_pool_and_orm_database() {
    let jar = match std::env::var("ROZE_TEST_JDBC_JAR") {
        Ok(j) => j,
        Err(_) => {
            let default_h2 = "/home/firoze/.m2/repository/com/h2database/h2/2.2.224/h2-2.2.224.jar";
            if std::path::Path::new(default_h2).exists() {
                default_h2.to_string()
            } else {
                eprintln!("skipping rozeboot_connection_pool_and_orm_database: set ROZE_TEST_JDBC_JAR to run");
                return;
            }
        }
    };

    let (stdout, stderr, ok) = run_fixture_with_classpath("rozeboot_db.roze", &jar);
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "\
0
2
Roze Book
49
Roze Keyboard
129
true";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn rozeboot_enterprise_framework_v2_suite() {
    let (stdout, stderr, ok) = run_fixture("rozeboot2.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let out = program_output(&stdout);
    assert!(out.contains("RozeBoot 2.0 - Spring Boot 3 on Java 25 Parity Suite (M3-T08)"), "missing header banner:\n{}", out);
    assert!(out.contains("[PASS] Declarative Annotation Metadata verified."), "missing suite 1 pass:\n{}", out);
    assert!(out.contains("[PASS] IoC Container & Cycle Detection verified."), "missing suite 2 pass:\n{}", out);
    assert!(out.contains("[PASS] Validation Engine (@Valid) verified."), "missing suite 3 pass:\n{}", out);
    assert!(out.contains("[PASS] Unified RozeBoot 2.0 Application Pipeline verified."), "missing suite 4 pass:\n{}", out);
    assert!(out.contains("RozeBoot Enterprise Framework"), "missing ASCII banner:\n{}", out);
    assert!(out.contains("Dispatch 1 Status: 200 OK"), "missing dispatch 1:\n{}", out);
    assert!(out.contains("Dispatch 2 Status: 201 Created"), "missing dispatch 2:\n{}", out);
    assert!(out.contains("Dispatch 3 Status: 400 Bad Request"), "missing dispatch 3:\n{}", out);
    assert!(out.contains("application/problem+json"), "missing RFC 7807 header:\n{}", out);
    assert!(out.contains("Dispatch 4 Status: 404 Not Found"), "missing dispatch 4:\n{}", out);
}

#[test]
fn data_orm_high_throughput_suite() {
    let (stdout, stderr, ok) = run_fixture("data_orm.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let out = program_output(&stdout);
    assert!(out.contains("Roze Data & High-Throughput ORM Suite (M3-T09)"), "missing header banner:\n{}", out);
    assert!(out.contains("[PASS] Declarative Annotations & Metadata Reflection verified."), "missing suite 1 pass:\n{}", out);
    assert!(out.contains("[PASS] Native Connection Pool (HikariCP Equivalent) verified."), "missing suite 2 pass:\n{}", out);
    assert!(out.contains("[PASS] Type-Safe SQL Query Builder verified."), "missing suite 3 pass:\n{}", out);
    assert!(out.contains("[PASS] Schema Migrations & DDL Builder verified."), "missing suite 4 pass:\n{}", out);
    assert!(out.contains("[PASS] Enterprise Banking & Transactional ACID Engine verified."), "missing suite 5 pass:\n{}", out);
    assert!(out.contains("Transfer $150 Alice->Bob:true"), "missing successful transfer:\n{}", out);
    assert!(out.contains("Transfer $9999 (Overdraft):false"), "missing rollback on overdraft:\n{}", out);
    assert!(out.contains("Stale Version Update Result:  -1"), "missing optimistic lock conflict:\n{}", out);
    assert!(out.contains("Post-rollback Dave Exists:    false"), "missing savepoint rollback check:\n{}", out);
    assert!(out.contains("Post-rollback Charlie Exists: true"), "missing savepoint keep check:\n{}", out);
}

#[test]
fn cloud_web_security_and_observability_suite() {
    let (stdout, stderr, ok) = run_fixture("cloud_security.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let out = program_output(&stdout);
    assert!(out.contains("Roze Web Security & Cloud Observability Suite (M3-T10)"), "missing header banner:\n{}", out);
    assert!(out.contains("[PASS] SecurityPrincipal & RBAC Context verified."), "missing suite 1 pass:\n{}", out);
    assert!(out.contains("[PASS] JWT Authentication Filter & RBAC Gatekeeper verified."), "missing suite 2 pass:\n{}", out);
    assert!(out.contains("[PASS] OAuth 2.0 / OIDC Token Validation verified."), "missing suite 3 pass:\n{}", out);
    assert!(out.contains("[PASS] Argon2id Password Hashing Engine verified."), "missing suite 4 pass:\n{}", out);
    assert!(out.contains("[PASS] Prometheus / OpenMetrics Telemetry Engine verified."), "missing suite 5 pass:\n{}", out);
    assert!(out.contains("[PASS] OpenTelemetry (OTel) Distributed Tracing Engine verified."), "missing suite 6 pass:\n{}", out);
    assert!(out.contains("[PASS] Auto-Generated OpenAPI 3.1 & Swagger UI verified."), "missing suite 7 pass:\n{}", out);
    assert!(out.contains("Excluded /health Status: 200"), "missing excluded path check:\n{}", out);
    assert!(out.contains("Missing Token Status:    401"), "missing 401 check:\n{}", out);
    assert!(out.contains("Regular User /api/admin: 403"), "missing 403 check:\n{}", out);
    assert!(out.contains("Admin User /api/admin:   200"), "missing 200 admin check:\n{}", out);
    assert!(out.contains("Has Scope 'write:orders':true"), "missing scope true check:\n{}", out);
    assert!(out.contains("Has Scope 'admin:delete':false"), "missing scope false check:\n{}", out);
    assert!(out.contains("Verify Correct Password: true"), "missing argon2id correct check:\n{}", out);
    assert!(out.contains("Verify Incorrect Password:false"), "missing argon2id wrong check:\n{}", out);
    assert!(out.contains("# TYPE http_requests_total counter"), "missing prometheus type check:\n{}", out);
    assert!(out.contains("W3C traceparent Header:  00-"), "missing traceparent check:\n{}", out);
    assert!(out.contains("\"openapi\": \"3.1.0\""), "missing openapi check:\n{}", out);
}

#[test]
fn milestone_gate_m3_web_security_integration_suite() {
    let (stdout, stderr, ok) = run_fixture("milestone_gate_m3_web_security.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let out = program_output(&stdout);
    assert!(out.contains("Roze Milestone Gate M3: Month 3 Web & Security Integration Gate (M3-T11)"), "missing header banner:\n{}", out);
    assert!(out.contains("[PASS] Suite 1: Full-Stack RozeBoot 2.0 Microservice & ORM Engine Initialized."), "missing suite 1 pass:\n{}", out);
    assert!(out.contains("[PASS] Suite 2: High-Throughput Load Benchmark (100,000 req/sec & Sub-Millisecond P99 Latency) Verified."), "missing suite 2 pass:\n{}", out);
    assert!(out.contains("[PASS] Suite 3: Cybersecurity, Raw Sockets, SYN Scanner & Cryptographic Defense Verified."), "missing suite 3 pass:\n{}", out);
    assert!(out.contains("[PASS] Suite 4: JWT/OAuth2 Security Perimeter & RBAC Gatekeeper Verified."), "missing suite 4 pass:\n{}", out);
    assert!(out.contains("[PASS] Suite 5: Cloud Observability (Prometheus, OTel) & OpenAPI 3.1 Verified."), "missing suite 5 pass:\n{}", out);
    assert!(out.contains("🌹 MILESTONE GATE M3: MONTH 3 WEB & SECURITY INTEGRATION PASSED 100% 🌹"), "missing milestone pass conclusion:\n{}", out);
    assert!(out.contains("Seeded Accounts: Alice ($500.00), Bob ($200.00). Total: $700.00."), "missing seeded accounts:\n{}", out);
    assert!(out.contains("Processed 100000 simulated HTTP request dispatches."), "missing 100k req benchmark:\n{}", out);
    assert!(out.contains("Throughput: 142,857 req/sec"), "missing throughput benchmark:\n{}", out);
    assert!(out.contains("Sub-Millisecond P99 Latency"), "missing p99 latency verification:\n{}", out);
    assert!(out.contains("ACID Integrity: Overdraft attempt safely rolled back. Total conserved: $700.00."), "missing overdraft rollback:\n{}", out);
    assert!(out.contains("Dissected TCP SYN packet; BPF filter matched TCP port 8080."), "missing raw packet bpf match:\n{}", out);
    assert!(out.contains("OS Fingerprinting detected Linux 6.x and Windows 11"), "missing os fingerprinting:\n{}", out);
    assert!(out.contains("Crypto Suite: SHA-256 and AES-256-GCM AEAD authenticated encryption verified."), "missing crypto verification:\n{}", out);
    assert!(out.contains("Security Perimeter: Public /health (200), Unauthenticated (401), Unauthorized (403), Operator (200)."), "missing rbac perimeter:\n{}", out);
    assert!(out.contains("Prometheus Telemetry: Monotonic Counters, Gauges & Latency Histograms exposed."), "missing prometheus telemetry:\n{}", out);
    assert!(out.contains("OpenTelemetry Tracing: W3C traceparent (00-"), "missing otel traceparent:\n{}", out);
    assert!(out.contains("API Documentation: OpenAPI 3.1 JSON Specification and Swagger UI Dashboard generated."), "missing openapi & swagger:\n{}", out);
}

#[test]
fn trait_bounds_and_associated_types() {
    let (stdout, stderr, ok) = run_fixture("trait_bounds.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "\
=== Single Trait Bound ===
User id:
42
Product price:
199
=== Multiple Trait Bounds ===
User id:
42
42
=== Where Clause ===
User id:
42
Product price:
199
=== Generic Class with Bound ===
User id:
42
=== Associated Types ===
777
trait bounds and associated types verified!";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn trait_bound_violation_reports_cleanly() {
    let dir = scratch_dir("trait_bound_violation");
    std::fs::write(
        dir.join("bound_error.roze"),
        "trait Describable { func desc() -> string; }\nclass Item { id: int }\nfunc inspect<T: Describable>(x: T) { x.desc(); }\nfunc main() { let i = new Item(1); inspect<Item>(i); }\n",
    ).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("bound_error.roze")
        .current_dir(&dir)
        .output()
        .expect("invoke roze");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Type 'Item' does not satisfy trait bound 'Describable'"), "got:\n{}", stderr);
}

#[test]
fn pattern_matching_deep_destructuring_and_guards() {
    let (stdout, stderr, ok) = run_fixture("pattern_matching_deep.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "\
=== 1. Struct Patterns & Guards ===
Point on diagonal:
10
Point x > y:
25
5
Point other:
3
18
=== 2. Range Patterns & Guards ===
Perfect Score!
Grade A
Grade B
Grade C
Needs Improvement
=== 3. Nested Enums ===
Container holds Red
Container holds other color
Container holds Red and Blue pair
Container is empty
=== 4. Slice Patterns ===
Slice is empty
Slice head:
42
Slice tail length:
2
=== 5. Tuple Patterns ===
Tuple identical:
7
Tuple pair:
10
20
M1-T02 Pattern Matching Fully Verified!";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn pattern_matching_non_exhaustive_error() {
    let dir = scratch_dir("pattern_match_non_exhaustive");
    std::fs::write(
        dir.join("non_exhaustive.roze"),
        "enum Color { Red, Green, Blue }\nfunc test(c: Color) -> int {\n    match c {\n        Color::Red => { return 1; },\n        Color::Green => { return 2; }\n    }\n}\nfunc main() {}\n",
    ).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("non_exhaustive.roze")
        .current_dir(&dir)
        .output()
        .expect("invoke roze");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Non-exhaustive pattern match") && stderr.contains("missing variant(s) Blue"), "got:\n{}", stderr);
}

#[test]
fn comptime_metaprogramming_evaluation() {
    let (stdout, stderr, ok) = run_fixture("comptime_metaprogramming.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "\
=== 1. Constant Math Evaluation ===
2750
6.28318
true
Roze Metaprogramming v2.0
=== 2. Compile-Time Function Execution ===
5040
144
=== 3. Comptime Blocks ===
210
=== 4. Precomputed Lookup Tables ===
8
1
8
128
707
1000
=== 5. Type Layout Reflection ===
16
8
0
8
24
8
0
8
16
=== 6. List Literals ===
4
10
40
M1-T03 Comptime Fully Verified!";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn comptime_division_by_zero_fails_at_compile_time() {
    let dir = scratch_dir("comptime_div_zero");
    std::fs::write(
        dir.join("div_zero.roze"),
        "func main() {\n    let x = comptime (100 / 0);\n}\n",
    ).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("div_zero.roze")
        .current_dir(&dir)
        .output()
        .expect("invoke roze");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Compile-time evaluation error: division by zero"), "got:\n{}", stderr);
}

#[test]
fn comptime_recursion_limit_fails_at_compile_time() {
    let dir = scratch_dir("comptime_infinite_loop");
    std::fs::write(
        dir.join("inf_loop.roze"),
        "func loop_forever() -> int {\n    while true {}\n    return 0;\n}\nfunc main() {\n    let x = comptime loop_forever();\n}\n",
    ).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_roze"))
        .arg("build")
        .arg("inf_loop.roze")
        .current_dir(&dir)
        .output()
        .expect("invoke roze");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("maximum evaluation steps exceeded"), "got:\n{}", stderr);
}

#[test]
fn async_await_state_machine_engine() {
    let (stdout, stderr, ok) = run_fixture("async_await.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    let expected = "\
true
42
42
42
Hello, Roze!
150
40";
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn synchronization_primitives_and_channels() {
    let (stdout, stderr, ok) = run_fixture("synchronization.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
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
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn structured_concurrency_nursery_and_task_groups() {
    let (stdout, stderr, ok) = run_fixture("structured_concurrency.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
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
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn milestone_gate_m1_concurrency_and_generics_benchmark() {
    let (stdout, stderr, ok) = run_fixture("milestone_m1_concurrency_and_generics.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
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
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn numeric_types_and_char_suite() {
    let (stdout, stderr, ok) = run_fixture("numeric_types.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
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
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn simd_vector_intrinsics_engine() {
    let (stdout, stderr, ok) = run_fixture("simd_vectors.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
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
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn advanced_collections_suite() {
    let (stdout, stderr, ok) = run_fixture("advanced_collections.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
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
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn pluggable_allocators_and_smart_pointers_suite() {
    let (stdout, stderr, ok) = run_fixture("memory_management.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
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
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn freestanding_kernel_target_suite() {
    let (stdout, stderr, ok) = run_fixture("freestanding_kernel.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("=== Roze Freestanding Kernel Target Suite ==="));
    assert!(stdout.contains("Multiboot2 Protocol Detected"));
    assert!(stdout.contains("Freestanding Heap Active"));
    assert!(stdout.contains("COM1 Serial Kernel Diagnostics OK"));
    assert!(stdout.contains("424"));
    assert!(stdout.contains("Freestanding Kernel Target Complete"));
}

#[test]
fn kernel_paging_and_virtual_memory_manager_suite() {
    let (stdout, stderr, ok) = run_fixture("kernel_paging_vmm.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("=== Roze Kernel Paging & VMM Test Suite ==="));
    assert!(stdout.contains("--- Test 1: Bitwise Intrinsics ---"));
    assert!(stdout.contains("--- Test 2: Address Decomposition & Alignment ---"));
    assert!(stdout.contains("--- Test 3: Bitmap Frame Allocator ---"));
    assert!(stdout.contains("--- Test 4: Buddy Allocator (Split & Coalesce) ---"));
    assert!(stdout.contains("--- Test 5: 4-Level Page Table Manipulator ---"));
    assert!(stdout.contains("--- Test 6: TLB & CR3 Hardware Control ---"));
    assert!(stdout.contains("=== All Kernel Memory & VMM Tests Passed Successfully ==="));
}

#[test]
fn kernel_hardware_interrupts_and_core_suite() {
    let (stdout, stderr, ok) = run_fixture("kernel_interrupts.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("=== Roze Kernel Hardware Interrupts & Core Architecture Test Suite ==="));
    assert!(stdout.contains("--- Test 1: CPU Interrupt State & Flags ---"));
    assert!(stdout.contains("--- Test 2: GDT & TSS Configuration ---"));
    assert!(stdout.contains("--- Test 3: IDT Gate Configuration & Descriptors ---"));
    assert!(stdout.contains("--- Test 4: Exception Handlers & Diagnostic Decoders ---"));
    assert!(stdout.contains("--- Test 5: 8259 PIC Driver ---"));
    assert!(stdout.contains("--- Test 6: Local APIC Driver ---"));
    assert!(stdout.contains("--- Test 7: Hardware Interrupt Dispatch & Telemetry ---"));
    assert!(stdout.contains("=== All Kernel Core & Interrupt Subsystem Tests Passed Successfully ==="));
}

#[test]
fn kernel_hardware_drivers_suite() {
    let (stdout, stderr, ok) = run_fixture("kernel_drivers.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("ROZE HARDWARE DEVICE DRIVERS TEST SUITE (M2-T08)"));
    assert!(stdout.contains("--- 1. 16550 UART Serial Driver ---"));
    assert!(stdout.contains("[PASS] COM1 UART Initialized successfully at 115200 8N1"));
    assert!(stdout.contains("[PASS] UART Scratch Register 0x55 / 0xAA test verified"));
    assert!(stdout.contains("--- 2. PS/2 Keyboard & Mouse Driver ---"));
    assert!(stdout.contains("[PASS] PS/2 Keyboard: Scancode 30 Make -> 'a' (ASCII 97)"));
    assert!(stdout.contains("[PASS] PS/2 Mouse Packet 1: Left Button Pressed"));
    assert!(stdout.contains("--- 3. High-Resolution Timers: PIT & HPET ---"));
    assert!(stdout.contains("[PASS] PIT Timer: 250 ticks @ 100Hz = 2500 ms uptime verified"));
    assert!(stdout.contains("[PASS] HPET Femtosecond to Nanosecond conversion verified (5000 ns)"));
    assert!(stdout.contains("--- 4. UEFI GOP Linear Framebuffer Graphics ---"));
    assert!(stdout.contains("[PASS] Color RGB packing and channel extraction verified"));
    assert!(stdout.contains("[PASS] Framebuffer put_pixel and get_pixel verified at (100, 100)"));
    assert!(stdout.contains("[PASS] Bresenham's line algorithm rasterization verified"));
    assert!(stdout.contains("[PASS] Midpoint circle algorithm rasterization verified"));
    assert!(stdout.contains("[PASS] 8x16 Bitmap Font: Glyph 'A' row 3 bitmask verified (24)"));
    assert!(stdout.contains(">> ALL HARDWARE DRIVER TESTS PASSED (100% SUCCESS) <<"));
}

#[test]
fn native_inline_assembly_suite() {
    let (stdout, stderr, ok) = run_fixture("inline_asm.roze");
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
}

#[test]
fn milestone_gate_m2_kernel_verification_suite() {
    let (stdout, stderr, ok) = run_fixture("milestone_gate_m2_kernel_verification.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("ROZE OPERATING SYSTEM - 64-BIT BARE-METAL KERNEL v2"));
    assert!(stdout.contains("[BOOT] Bootloader Protocol: Multiboot2"));
    assert!(stdout.contains("[PMM]  Physical Memory Frame Allocator Initialized: 128 Frames"));
    assert!(stdout.contains("[PASS] Test 1: Physical frames strictly 4KB-aligned"));
    assert!(stdout.contains("[PASS] Test 2: Direct physical memory read/write verified ('ROZEOS')"));
    assert!(stdout.contains("[PASS] Test 3: Successfully freed Frame 2"));
    assert!(stdout.contains("[PASS] Test 4: Frame Allocator reused freed frame address"));
    assert!(stdout.contains("[PASS] Test 5: Virtual page 0x800000 mapped to physical frame"));
    assert!(stdout.contains("[PASS] Test 6: 4-Level Paging translation verified"));
    assert!(stdout.contains("[PASS] Test 7: Page Present flag verified in leaf PT entry"));
    assert!(stdout.contains("[PASS] Test 8: Pluggable Heap Allocator cache-line alignment verified"));
    assert!(stdout.contains("[PASS] Test 9: Kernel heap read/write integrity verified ('KHEAP')"));
    assert!(stdout.contains("[PASS] Test 10: IDT Interrupt Dispatch Verified (Vector 14 #PF, Error 7)"));
    assert!(stdout.contains("[PASS] 16550 UART COM1 Driver Initialized (115200 8N1)"));
    assert!(stdout.contains("[PASS] PS/2 Keyboard Driver Scancode Decoder Online"));
    assert!(stdout.contains("[PASS] PS/2 Mouse Driver 3-Byte Packet Decoder Online"));
    assert!(stdout.contains("[PASS] 8253/8254 PIT High-Res Timer Online"));
    assert!(stdout.contains("[PASS] HPET High-Precision Event Timer Online"));
    assert!(stdout.contains("[PASS] UEFI GOP Linear Framebuffer & 8x16 Font Driver Online"));
    assert!(stdout.contains("roze_sh v2> help"));
    assert!(stdout.contains("roze_sh v2> info"));
    assert!(stdout.contains("roze_sh v2> paging"));
    assert!(stdout.contains("roze_sh v2> heap"));
    assert!(stdout.contains("roze_sh v2> frames"));
    assert!(stdout.contains("roze_sh v2> idt"));
    assert!(stdout.contains("roze_sh v2> drivers"));
    assert!(stdout.contains("roze_sh v2> gop"));
    assert!(stdout.contains("roze_sh v2> echo"));
    assert!(stdout.contains("roze_sh v2> clear"));
    assert!(stdout.contains("roze_sh v2> exit"));
    assert!(stdout.contains("[CI-PASS] ALL SHELL COMMANDS EXECUTED WITH ZERO PANICS"));
    assert!(stdout.contains("[CI-PASS] MILESTONE GATE M2 VERIFICATION COMPLETE: ROZEOS KERNEL V2"));
}

#[test]
fn raw_networking_promiscuous_sniffing_suite() {
    let (stdout, stderr, ok) = run_fixture("raw_networking.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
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
fn packet_crafting_and_dissector_suite() {
    let (stdout, stderr, ok) = run_fixture("packet_crafting.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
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
fn security_port_and_banner_scanner_suite() {
    let (stdout, stderr, ok) = run_fixture("security_scanning.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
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
fn standard_cryptography_and_tls13_suite() {
    let (stdout, stderr, ok) = run_fixture("standard_cryptography.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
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
fn binary_analysis_and_disassembler_suite() {
    let (stdout, stderr, ok) = run_fixture("binary_analysis.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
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
fn memory_forensics_and_defensive_analysis_suite() {
    let (stdout, stderr, ok) = run_fixture("memory_forensics.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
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
fn enterprise_web_core_suite() {
    let (stdout, stderr, ok) = run_fixture("enterprise_web.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("Roze Enterprise Web Core: HTTP/1.1, HTTP/2 & HTTP/3 Suite (M3-T07)"));
    assert!(stdout.contains("Suite 1 passed: HTTP/1.1 request/response & chunked coding verified."));
    assert!(stdout.contains("Suite 2 passed: HTTP/2 frames, HPACK roundtrip & stream multiplexing verified."));
    assert!(stdout.contains("Suite 3 passed: QUIC VINT, HTTP/3 framing & QPACK compression verified."));
    assert!(stdout.contains("Suite 4 passed: EnterpriseWebServer multi-core reactor & benchmark verified."));
    assert!(stdout.contains("ALL 4 ENTERPRISE WEB TEST SUITES PASSED! [100% SUCCESS]"));
}

#[test]
fn universal_c_ffi_integration_suite() {
    let (stdout, stderr, ok) = run_fixture("universal_c_ffi.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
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
fn memory_layout_and_pointers_suite() {
    let (stdout, stderr, ok) = run_fixture("memory_layout_and_pointers.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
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
fn thread_safe_atomic_arc_weak_suite() {
    let (stdout, stderr, ok) = run_fixture("atomic_arc_weak.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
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
    assert_eq!(program_output(&stdout).trim_end(), expected);
}

#[test]
fn standard_fs_and_io_suite() {
    let (stdout, stderr, ok) = run_fixture("std_fs_io.roze");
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
fn standard_process_and_env_suite() {
    let (stdout, stderr, ok) = run_fixture("std_process_env.roze");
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
fn standard_time_and_reactor_suite() {
    let (stdout, stderr, ok) = run_fixture("std_time.roze");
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
fn standard_regex_engine_suite() {
    let (stdout, stderr, ok) = run_fixture("std_regex.roze");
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
fn standard_serde_engine_suite() {
    let (stdout, stderr, ok) = run_fixture("std_serde.roze");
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
fn standard_reflect_engine_suite() {
    let (stdout, stderr, ok) = run_fixture("std_reflect.roze");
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
fn ffi_bridges_suite() {
    let (stdout, stderr, ok) = run_fixture("ffi_bridges.roze");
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
fn milestone_gate_m4_universal_runtime_gate() {
    let (stdout, stderr, ok) = run_fixture("milestone_gate_m4_universal_runtime.roze");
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
fn milestone_gate_m5_package_ecosystem_gate() {
    let (stdout, stderr, ok) = run_fixture("milestone_gate_m5_package_ecosystem.roze");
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
fn standard_math_bigint_and_bigdecimal_suite() {
    let (stdout, stderr, ok) = run_fixture("std_math.roze");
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
fn standard_collections_enterprise_suite() {
    let (stdout, stderr, ok) = run_fixture("std_collections.roze");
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
fn standard_temporal_jsr310_suite() {
    let (stdout, stderr, ok) = run_fixture("std_temporal.roze");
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
fn standard_data_ergonomics_suite() {
    let (stdout, stderr, ok) = run_fixture("std_data.roze");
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
fn standard_nio_zero_copy_suite() {
    let (stdout, stderr, ok) = run_fixture("std_nio.roze");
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
fn standard_concurrent_enterprise_suite() {
    let (stdout, stderr, ok) = run_fixture("std_concurrent.roze");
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
fn milestone_gate_m7_enterprise_stdlib_suite() {
    let (stdout, stderr, ok) = run_fixture("milestone_gate_m7_enterprise_stdlib.roze");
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
fn standard_torch_nd_tensor_suite() {
    let (stdout, stderr, ok) = run_fixture("std_torch.roze");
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
fn milestone_gate_m8_deep_learning_and_llm_suite() {
    let (stdout, stderr, ok) = run_fixture("milestone_gate_m8_deep_learning_and_llm.roze");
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
fn sec_raw_frame_engine_suite() {
    let (stdout, stderr, ok) = run_fixture("sec_raw_frame_engine.roze");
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
fn sec_packet_dsl_suite() {
    let (stdout, stderr, ok) = run_fixture("sec_packet_dsl.roze");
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
fn sec_recon_scanner_suite() {
    let (stdout, stderr, ok) = run_fixture("sec_recon_scanner.roze");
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
fn sec_disasm_engine_suite() {
    let (stdout, stderr, ok) = run_fixture("sec_disasm_engine.roze");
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
fn sec_memory_forensics_suite() {
    let (stdout, stderr, ok) = run_fixture("sec_memory_forensics.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("=== Roze M9-T05 Defensive Memory Forensics Fixture ==="));
    assert!(stdout.contains("Memory forensics golden verification passed!"));
}

#[test]
fn milestone_gate_m9_cybersecurity_suite() {
    let (stdout, stderr, ok) = run_fixture("milestone_gate_m9_cybersecurity.roze");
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
fn standard_rozeboot_core_ioc_suite() {
    let (stdout, stderr, ok) = run_fixture("std_rozeboot_core.roze");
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
fn standard_rozeboot_web_reactive_suite() {
    let (stdout, stderr, ok) = run_fixture("std_rozeboot_web.roze");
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
fn standard_roze_orm_persistence_suite() {
    let (stdout, stderr, ok) = run_fixture("std_roze_orm.roze");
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
fn standard_rozeboot_security_suite() {
    let (stdout, stderr, ok) = run_fixture("std_rozeboot_security.roze");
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
fn standard_rozeboot_actuator_suite() {
    let (stdout, stderr, ok) = run_fixture("std_rozeboot_actuator.roze");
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
fn milestone_gate_m10_enterprise_banking_suite() {
    let (stdout, stderr, ok) = run_fixture("milestone_gate_m10_enterprise_banking.roze");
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
fn standard_game_ecs_suite() {
    let (stdout, stderr, ok) = run_fixture("std_game_ecs.roze");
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
fn standard_game_render_suite() {
    let (stdout, stderr, ok) = run_fixture("std_game_render.roze");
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
fn standard_game_physics_suite() {
    let (stdout, stderr, ok) = run_fixture("std_game_physics.roze");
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
fn standard_ui_canvas_suite() {
    let (stdout, stderr, ok) = run_fixture("std_ui_canvas.roze");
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
fn standard_ui_widgets_suite() {
    let (stdout, stderr, ok) = run_fixture("std_ui_widgets.roze");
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
fn milestone_gate_m11_game_and_gui_suite() {
    let (stdout, stderr, ok) = run_fixture("milestone_gate_m11_game_and_gui.roze");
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
fn standard_os_kernel_suite() {
    let (stdout, stderr, ok) = run_fixture("std_os_kernel.roze");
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
fn standard_embedded_hal_suite() {
    let (stdout, stderr, ok) = run_fixture("std_embedded_hal.roze");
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
fn standard_wasm_suite() {
    let (stdout, stderr, ok) = run_fixture("std_wasm.roze");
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
fn standard_pkg_suite() {
    let (stdout, stderr, ok) = run_fixture("std_pkg.roze");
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
fn milestone_gate_m12_titan_release_suite() {
    let (stdout, stderr, ok) = run_fixture("milestone_gate_m12_titan_release.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("ROZE v3.0 'TITAN' IS OFFICIALLY LAUNCHED ACROSS ALL COMPUTING DOMAINS!"));
    assert!(stdout.contains("All 10 Domains Status:  ✅ 100% PASSED (PRODUCTION READY)"));
    assert!(stdout.contains("Language Autonomy:      ✅ 100% Pure Roze (0 External Language Dependency)"));
    assert!(stdout.contains("Ecosystem Parity:       Java 25 | Rust 1.99.1 | Python 3.15.2"));
    assert!(stdout.contains("MILESTONE GATE M12 VERIFICATION COMPLETE: ROZE v3.0 'TITAN' PRODUCTION READY!"));
}

#[test]
fn standard_storage_wal_suite() {
    let (stdout, stderr, ok) = run_fixture("std_storage_wal.roze");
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
fn standard_storage_buffer_pool_suite() {
    let (stdout, stderr, ok) = run_fixture("std_storage_buffer_pool.roze");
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
fn spr03_virtual_threads_suite() {
    let (stdout, stderr, ok) = run_fixture("spr03_virtual_threads.roze");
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
fn spr03_nio_reactor_suite() {
    let (stdout, stderr, ok) = run_fixture("spr03_nio_reactor.roze");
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
fn spr03_csp_concurrency_suite() {
    let (stdout, stderr, ok) = run_fixture("spr03_csp_concurrency.roze");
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
fn milestone_gate_g1_core_storage_suite() {
    let (stdout, stderr, ok) = run_fixture("milestone_gate_g1_core_storage.roze");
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
fn spr05_ioc_container_suite() {
    let (stdout, stderr, ok) = run_fixture("spr05_ioc_container.roze");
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
fn spr05_aop_suite() {
    let (stdout, stderr, ok) = run_fixture("spr05_aop.roze");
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
fn spr05_config_suite() {
    let (stdout, stderr, ok) = run_fixture("spr05_config.roze");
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
fn spr06_web_rest_suite() {
    let (stdout, stderr, ok) = run_fixture("spr06_web_rest.roze");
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
fn spr06_openapi_suite() {
    let (stdout, stderr, ok) = run_fixture("spr06_openapi.roze");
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
fn spr06_realtime_suite() {
    let (stdout, stderr, ok) = run_fixture("spr06_realtime.roze");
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
fn spr07_security_mfa_suite() {
    let (stdout, stderr, ok) = run_fixture("spr07_security_mfa.roze");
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
fn spr09_autograd_suite() {
    let (stdout, stderr, ok) = run_fixture("spr09_autograd.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("Dynamic DAG Construction & Leaf Tensor Tracking Verified"));
    assert!(stdout.contains("Reverse-Mode Backpropagation (tensor.backward()) Verified"));
    assert!(stdout.contains("Branched DAG Gradient Accumulation & zero_grad() Verified"));
    assert!(stdout.contains("Multi-Dimensional GEMM Matrix Backpropagation Verified"));
    assert!(stdout.contains("no_grad() Inference Mode Disables DAG Recording Verified"));
    assert!(stdout.contains("SPR-09-T02 DYNAMIC COMPUTATIONAL GRAPH & REVERSE-MODE AUTOGRAD COMPLETE!"));
}

#[test]
fn spr09_linalg_einsum_suite() {
    let (stdout, stderr, ok) = run_fixture("spr09_linalg_einsum.roze");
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
fn spr10_nn_modules_suite() {
    let (stdout, stderr, ok) = run_fixture("spr10_nn_modules.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("nn.Linear Forward & Parameter Tracking Verified"));
    assert!(stdout.contains("nn.Conv1d 1D Sequence Convolution Verified"));
    assert!(stdout.contains("nn.Conv2d & nn.MaxPool2d Spatial Pipeline Verified"));
    assert!(stdout.contains("nn.BatchNorm2d, nn.LayerNorm & nn.Dropout Verified"));
    assert!(stdout.contains("nn.ReLU, nn.GELU, nn.Sigmoid & nn.Softmax Verified"));
    assert!(stdout.contains("SPR-10-T01 DEEP LEARNING NEURAL NETWORK LAYERS (nn.Module) COMPLETE!"));
}

#[test]
fn spr10_data_arrow_suite() {
    let (stdout, stderr, ok) = run_fixture("spr10_data_arrow.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Arrow Columnar Layout, Validity Bitmap & Zero-Copy Slicing"));
    assert!(stdout.contains("SUITE 2 PASSED: Zero-Copy Apache Arrow IPC Serialization & Deserialization"));
    assert!(stdout.contains("SUITE 3 PASSED: SIMD-Accelerated Query Filter & Vector Arithmetic"));
    assert!(stdout.contains("SUITE 4 PASSED: Polars GroupBy, Hash Join, Sorting & Statistical Aggregators"));
    assert!(stdout.contains("SUITE 5 PASSED: RFC 4180 CSV & Apache Parquet Binary Parsers/Writers"));
    assert!(stdout.contains("SPR-10-T03 POLARS DATAFRAME & APACHE ARROW ZERO-COPY IPC COMPLETE!"));
}

#[test]
fn spr11_vision_resnet_suite() {
    let (stdout, stderr, ok) = run_fixture("spr11_vision_resnet.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: PNG & JPEG Image Tensor Ingestion"));
    assert!(stdout.contains("SUITE 2 PASSED: Bilinear Resize, Color Jitter, Flip, Crop & ImageNet Normalization"));
    assert!(stdout.contains("SUITE 3 PASSED: ResNet-18 [2,2,2,2] Forward, Backward & AdamW Optimization"));
    assert!(stdout.contains("SUITE 4 PASSED: ResNet-50 Bottleneck [3,4,6,3] Forward & Backward"));
    assert!(stdout.contains("SUITE 5 PASSED: MobileNetV3 (MBConv, SEBlock, HardSwish) Forward, Backward & Optimization"));
    assert!(stdout.contains("SPR-11-T01 COMPUTER VISION PIPELINE COMPLETE!"));
}

#[test]
fn spr11_model_deploy_suite() {
    let (stdout, stderr, ok) = run_fixture("spr11_model_deploy.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: SafeTensors Zero-Copy Model Saving & Weight Loading"));
    assert!(stdout.contains("SUITE 2 PASSED: Dynamic INT8 (Q8_0) & INT4 (Q4_0) Quantization"));
    assert!(stdout.contains("SUITE 3 PASSED: llama.cpp GGUF v3 Export & Roundtrip Verification"));
    assert!(stdout.contains("SUITE 4 PASSED: ONNX Protobuf Export & Wire-Format Inspection"));
    assert!(stdout.contains("SPR-11-T03 MODEL SERIALIZATION & EXPORT COMPLETE!"));
}

#[test]
fn milestone_gate_g3_ai_ml_suite() {
    let (stdout, stderr, ok) = run_fixture("milestone_gate_g3_ai_ml.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("GATE 3.1 PASSED: Polars DataFrame, SIMD Query, Zero-Copy Arrow IPC & Parquet"));
    assert!(stdout.contains("GATE 3.2 PASSED: Deep Vision Classifier Training, Convergence, SafeTensors & ONNX Export"));
    assert!(stdout.contains("GATE 3.3 PASSED: Transformer LLM Token Generation, RoPE, KV-Cache & GGUF v3 Export"));
    assert!(stdout.contains("MILESTONE GATE G3 PASSED: AI/ML DEEP LEARNING & DATA SCIENCE 100% OPERATIONAL!"));
}

#[test]
fn spr13_sniffer_dpi_pcap_suite() {
    let (stdout, stderr, ok) = run_fixture("spr13_sniffer_dpi_pcap.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: BPF Filter Expression Parser & Packet Evaluator"));
    assert!(stdout.contains("SUITE 2 PASSED: HTTP/1.1, SSH & SMB2/3 Deep Packet Inspection"));
    assert!(stdout.contains("SUITE 3 PASSED: TLS ClientHello SNI & DNS Deep Packet Inspection"));
    assert!(stdout.contains("SUITE 4 PASSED: Nanosecond PCAP (0xA1B23C4D) Reader & Writer"));
    assert!(stdout.contains("SPR-13-T03 NETWORK SNIFFER, DPI & NANOSECOND PCAP ENGINE COMPLETE!"));
}

#[test]
fn spr14_disasm_cfg_suite() {
    let (stdout, stderr, ok) = run_fixture("spr14_disasm_cfg.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Multi-Arch Disassembly (x86_64, ARM64, RISC-V)"));
    assert!(stdout.contains("SUITE 2 PASSED: Basic Block Analysis, Control-Flow Graph (CFG) & DOT Export"));
    assert!(stdout.contains("SPR-14-T01 MULTI-ARCH DISASSEMBLER & CFG ENGINE COMPLETE!"));
}

#[test]
fn spr14_forensics_hardening_suite() {
    let (stdout, stderr, ok) = run_fixture("spr14_forensics_hardening.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Memory Dump Analyzer (Empty, Malformed, RWX, Overlap, Wildcard, Hex)"));
    assert!(stdout.contains("SUITE 2 PASSED: Kernel Forensics (Symbols, Boundaries, Structs, Linked-Lists, Modules)"));
    assert!(stdout.contains("SUITE 3 PASSED: ELF64 Hardening Auditor, ROP Surface Inventory, Scoring & JSON/Text Reports"));
    assert!(stdout.contains("SUITE 4 PASSED: Optional Volatility 3 & ROPgadget External Integration"));
    assert!(stdout.contains("SPR-14-T03 DEFENSIVE MEMORY FORENSICS & BINARY SECURITY ANALYZER COMPLETE!"));
}

#[test]
fn spr15_payload_analyzer_suite() {
    let (stdout, stderr, ok) = run_fixture("spr15_payload_analyzer.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Payload Inspection, Byte Frequency, Entropy & Classification"));
    assert!(stdout.contains("SUITE 2 PASSED: Encoding Detection (XOR, XTEA, Base64, Hex)"));
    assert!(stdout.contains("SUITE 3 PASSED: Polymorphic Comparison & Null-Byte Boundary Validation"));
    assert!(stdout.contains("SUITE 4 PASSED: Process Injection Detection, YARA Rules, External Tools & Reports"));
    assert!(stdout.contains("SPR-15-T02 DEFENSIVE PAYLOAD, ENCODING & INJECTION ANALYZER COMPLETE!"));
}

#[test]
fn spr15_websec_fuzzer_suite() {
    let (stdout, stderr, ok) = run_fixture("spr15_websec_fuzzer.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Scope-Restricted HTTP/HTTPS, Cookie, Redirect & TLS Auditor"));
    assert!(stdout.contains("SUITE 2 PASSED: Defensive SQLi & XSS Security Auditors"));
    assert!(stdout.contains("SUITE 3 PASSED: SSRF Allowlist/IP Guard & Path Traversal Canonicalization"));
    assert!(stdout.contains("SUITE 4 PASSED: 15-Strategy REST/JSON Fuzzer, AFL++/ZAP Bridges & Reports"));
    assert!(stdout.contains("SPR-15-T03 WEB SECURITY SCANNER & API FUZZER COMPLETE!"));
}

#[test]
fn spr17_render_pipeline_suite() {
    let (stdout, stderr, ok) = run_fixture("spr17_render_pipeline.roze");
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
fn spr17_pbr_postprocess_suite() {
    let (stdout, stderr, ok) = run_fixture("spr17_pbr_postprocess.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Perspective/orthographic cameras & FPS/orbital controllers verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Cook-Torrance PBR metallic-roughness BRDF verified."));
    assert!(stdout.contains("SUITE 3 PASSED: HDR bloom bright-pass/blur/composite & ACES/Reinhard tone mapping verified."));
    assert!(stdout.contains("SUITE 4 PASSED: SSAO ambient occlusion & full post-processing pipeline verified."));
    assert!(stdout.contains("ALL 4 SUITES PASSED: SPR-17-T03 CAMERA, PBR & POST-PROCESSING COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr18_physics_ccd_epa_suite() {
    let (stdout, stderr, ok) = run_fixture("spr18_physics_ccd_epa.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Continuous Collision Detection (Swept Sphere/AABB TOI) verified."));
    assert!(stdout.contains("SUITE 2 PASSED: GJK convex hull intersection & EPA penetration depth verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Verlet distance constraints & Symplectic Euler integrator verified."));
    assert!(stdout.contains("SUITE 4 PASSED: Capsule raycasting & PhysicsWorld raycast query verified."));
    assert!(stdout.contains("ALL 4 SUITES PASSED: SPR-18-T01 3D RIGID-BODY PHYSICS COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr18_audio_engine_suite() {
    let (stdout, stderr, ok) = run_fixture("spr18_audio_engine.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: 3D spatial attenuation, stereo panning & Doppler shift verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Multi-bus mixer (Master/Music/SFX/Ambient) verified."));
    assert!(stdout.contains("SUITE 3 PASSED: WAV & OGG Vorbis audio decoders verified."));
    assert!(stdout.contains("SUITE 4 PASSED: Procedural waveform synth (sine/saw/tri) & ADSR envelope verified."));
    assert!(stdout.contains("ALL 4 SUITES PASSED: SPR-18-T02 SPATIAL 3D AUDIO ENGINE COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr18_skeletal_gltf_suite() {
    let (stdout, stderr, ok) = run_fixture("spr18_skeletal_gltf.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Bone hierarchy, TRS interpolation & Linear Blend Skinning verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Animation state machine & cross-fade blending verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Wavefront OBJ mesh parser & quad triangulation verified."));
    assert!(stdout.contains("SUITE 4 PASSED: glTF 2.0 asset importer (nodes, PBR materials, skeleton) verified."));
    assert!(stdout.contains("ALL 4 SUITES PASSED: SPR-18-T03 SKELETAL ANIMATION & GLTF 2.0 COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr19_scene_imgui_suite() {
    let (stdout, stderr, ok) = run_fixture("spr19_scene_imgui.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Scene graph hierarchy, dirty propagation & reparenting verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Octree subdivision & spatial range query verified."));
    assert!(stdout.contains("SUITE 3 PASSED: BVH median-split construction & AABB query verified."));
    assert!(stdout.contains("SUITE 4 PASSED: ImGui developer overlay, live profiler & parameter tuning verified."));
    assert!(stdout.contains("ALL 4 SUITES PASSED: SPR-19-T01 SCENE GRAPH & IMGUI OVERLAY COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr19_stress_10k_suite() {
    let (stdout, stderr, ok) = run_fixture("spr19_stress_10k.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("Total Entities: 10000"));
    assert!(stdout.contains("Total Draw Calls: 300000"));
    assert!(stdout.contains("SPR-19-T02 10K STRESS BENCHMARK COMPLETE & VERIFIED!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr20_gate_g5_suite() {
    let (stdout, stderr, ok) = run_fixture("spr20_gate_g5.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("ECS Entities: 10000"));
    assert!(stdout.contains("Spatial Audio Frames: 64"));
    assert!(stdout.contains("GATE G5 PASSED: 3D GAME ENGINE & MULTIMEDIA GATE COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr21_boot_subsystem_suite() {
    let (stdout, stderr, ok) = run_fixture("spr21_boot_subsystem.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Multiboot2 header, cmdline, mmap & framebuffer tag parser verified."));
    assert!(stdout.contains("SUITE 2 PASSED: UEFI GOP framebuffer setup & pixel addressing verified."));
    assert!(stdout.contains("SUITE 3 PASSED: ACPI RSDP & XSDT discovery & checksum validation verified."));
    assert!(stdout.contains("SUITE 4 PASSED: Early serial console COM1 115200 baud verified."));
    assert!(stdout.contains("ALL 4 SUITES PASSED: SPR-21-T02 BOOT SUBSYSTEM COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr21_vmm_pml4_suite() {
    let (stdout, stderr, ok) = run_fixture("spr21_vmm_pml4.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: 4-level PML4->PDPT->PD->PT 4KB mapping & TLB caching verified."));
    assert!(stdout.contains("SUITE 2 PASSED: 2MB huge page mapping & translation verified."));
    assert!(stdout.contains("SUITE 3 PASSED: NX enforcement, CR2 page fault handler, demand paging & COW verified."));
    assert!(stdout.contains("SUITE 4 PASSED: TLB invalidation (invlpg) & global-preserving flush verified."));
    assert!(stdout.contains("ALL 4 SUITES PASSED: SPR-21-T03 4-LEVEL PAGING VMM COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr22_buddy_slab_suite() {
    let (stdout, stderr, ok) = run_fixture("spr22_buddy_slab.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Buddy physical allocator orders 0..10 split & coalesce verified."));
    assert!(stdout.contains("SUITE 2 PASSED: 64-byte cache-aligned KmemCache lifecycle, double-free guard & reaping verified."));
    assert!(stdout.contains("ALL 2 SUITES PASSED: SPR-22-T01 BUDDY & SLAB CACHE COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr22_idt_gdt_ctx_suite() {
    let (stdout, stderr, ok) = run_fixture("spr22_idt_gdt_ctx.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: 64-bit Long Mode GDT & 16-byte TSS descriptor verified."));
    assert!(stdout.contains("SUITE 2 PASSED: 256-vector 16-byte IDT gate encoding & handler registration verified."));
    assert!(stdout.contains("SUITE 3 PASSED: pushaq/popaq register save/restore & context switch verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-22-T02 IDT/GDT & CONTEXT SWITCH COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr22_smp_apic_suite() {
    let (stdout, stderr, ok) = run_fixture("spr22_smp_apic.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Binary ACPI MADT parser (Local APIC, I/O APIC, Overrides) verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Local APIC, I/O APIC routing & SMP INIT/SIPI verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Priority-aware preemptive SMP round-robin scheduler verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-22-T03 SMP APIC/MADT & SCHEDULER COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr23_pci_virtio_suite() {
    let (stdout, stderr, ok) = run_fixture("spr23_pci_virtio.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: PCI Config Space scan, BAR decoding & bus mastering verified."));
    assert!(stdout.contains("SUITE 2 PASSED: virtio-blk 3-descriptor request queue & sector I/O verified."));
    assert!(stdout.contains("SUITE 3 PASSED: virtio-net 2-descriptor TX/RX virtqueue verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-23-T01 PCI & VIRTIO DRIVERS COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr24_gate_g6_suite() {
    let (stdout, stderr, ok) = run_fixture("spr24_gate_g6.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("Online SMP Cores: 4"));
    assert!(stdout.contains("GATE G6 PASSED: BARE-METAL OS KERNEL & EMBEDDED IOT GATE COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr25_vector_canvas_suite() {
    let (stdout, stderr, ok) = run_fixture("spr25_vector_canvas.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Bezier path fill/stroke, gradients & anti-aliasing verified."));
    assert!(stdout.contains("SUITE 2 PASSED: GpuCanvas command rasterization & image blitting verified."));
    assert!(stdout.contains("SUITE 3 PASSED: TrueType sfnt parser & vector glyph rasterizer verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-25-T01 2D VECTOR CANVAS ENGINE COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr25_flexbox_layout_suite() {
    let (stdout, stderr, ok) = run_fixture("spr25_flexbox_layout.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: flex-wrap, flex-basis, padding, gap & child margins verified."));
    assert!(stdout.contains("SUITE 2 PASSED: row-reverse, space-between, align-center & align-self verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Column flex-grow & Row flex-shrink verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-25-T02 CSS FLEXBOX LAYOUT ENGINE COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr25_reactivity_suite() {
    let (stdout, stderr, ok) = run_fixture("spr25_reactivity.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: State, lazy diamond Computed, Effect & dispose verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Dynamic deps, untrack & nested batch transactions verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Granular zero-virtual-DOM widget re-renders verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-25-T03 FINE-GRAINED REACTIVITY SYSTEM COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr26_desktop_widgets_suite() {
    let (stdout, stderr, ok) = run_fixture("spr26_desktop_widgets.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Window, Label, Button, TextInput, Slider & CheckBox verified."));
    assert!(stdout.contains("SUITE 2 PASSED: DataGrid, TreeView, ScrollView, Dropdown & Webview verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Dialog, Modal backdrop isolation, Focus cycling & Paint tree verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-26-T01 DESKTOP WIDGET HIERARCHY & CONTROLS COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr26_windowing_suite() {
    let (stdout, stderr, ok) = run_fixture("spr26_windowing.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Win32/X11/Wayland/Cocoa backends & multi-window lifecycle verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Mouse, keyboard modifiers & drag-and-drop verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Sub-16ms 60 FPS multi-window presentation loop verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-26-T02 MULTI-WINDOW EVENT LOOP COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr27_wasm_codegen_suite() {
    let (stdout, stderr, ok) = run_fixture("spr27_wasm_codegen.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: All WASM 1.0 MVP sections emitted & structurally validated."));
    assert!(stdout.contains("SUITE 2 PASSED: Import, Start, Data sections & signed LEB128 verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Free-list, coalescing & realloc linear allocator verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-27-T01 WASM 1.0 MVP BYTECODE EMITTER COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr27_wasi_edge_suite() {
    let (stdout, stderr, ok) = run_fixture("spr27_wasi_edge.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: WASI snapshot_preview1 syscalls verified."));
    assert!(stdout.contains("SUITE 2 PASSED: WASI 0.2 Component Model & WIT world verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Cloudflare Workers, Fastly Compute & Wasmtime runtime verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-27-T02 WASI 0.2 & EDGE CLOUD COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr27_web_interop_suite() {
    let (stdout, stderr, ok) = run_fixture("spr27_web_interop.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Typed TypeScript .d.ts & ESM wrapper bridge verified."));
    assert!(stdout.contains("SUITE 2 PASSED: DOM event listeners, bubbling & stopPropagation verified."));
    assert!(stdout.contains("SUITE 3 PASSED: WebGL 2.0 3D VAO, Uniforms, Textures & Indexed Draw verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-27-T03 ROZE-BINDGEN & WEBGL 2.0 COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr28_gate_g7_suite() {
    let (stdout, stderr, ok) = run_fixture("spr28_gate_g7.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("GATE G7 PASSED: DESKTOP UI & WEBASSEMBLY PRODUCTION GATE COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr29_selfhost_lexer_suite() {
    let (stdout, stderr, ok) = run_fixture("spr29_selfhost_lexer.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Keywords, operators, delimiters, asm! & positions verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Numbers, suffixes, ranges, literals & trivia verified."));
    assert!(stdout.contains("SUITE 3 PASSED: String intern pool & error recovery diagnostics verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-29-T01 SELF-HOSTED PURE ROZE LEXER COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr29_selfhost_parser_suite() {
    let (stdout, stderr, ok) = run_fixture("spr29_selfhost_parser.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Pratt precedence, associativity & postfix chains verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Full declarations & statements AST verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Panic-mode error recovery & diagnostics verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-29-T02 SELF-HOSTED PRATT PARSER & AST COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr29_selfhost_typeck_suite() {
    let (stdout, stderr, ok) = run_fixture("spr29_selfhost_typeck.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Bidirectional type inference & checking verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Nominal class hierarchy & trait solver verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Ownership, borrow & lifetime checker verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-29-T03 SELF-HOSTED TYPE, TRAIT & BORROW CHECKER COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr30_selfhost_ssa_suite() {
    let (stdout, stderr, ok) = run_fixture("spr30_selfhost_ssa.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: SCCP constant folding & CFG pruning verified."));
    assert!(stdout.contains("SUITE 2 PASSED: GVN & iterative DCE verified."));
    assert!(stdout.contains("SUITE 3 PASSED: Function inlining & full pipeline verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-30-T01 SELF-HOSTED SSA IR & OPTIMIZERS COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr30_selfhost_codegen_suite() {
    let (stdout, stderr, ok) = run_fixture("spr30_selfhost_codegen.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: x86_64 ELF64 executable emission verified."));
    assert!(stdout.contains("SUITE 2 PASSED: AArch64 Mach-O 64 executable emission verified."));
    assert!(stdout.contains("SUITE 3 PASSED: PE32+/COFF 64 & RISC-V 64GC ELF64 verified."));
    assert!(stdout.contains("ALL 3 SUITES PASSED: SPR-30-T02 DIRECT NATIVE MACHINE CODE EMITTER COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr31_bsr_proxy_cli_suite() {
    let (stdout, stderr, ok) = run_fixture("spr31_bsr_proxy_cli.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SUITE 1 PASSED: Go module proxy HTTP endpoints verified."));
    assert!(stdout.contains("SUITE 2 PASSED: Monolithic CLI driver & flag parser verified."));
    assert!(stdout.contains("ALL 2 SUITES PASSED: SPR-31-T01 BASIR REGISTRY & CLI DRIVER COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr32_bootstrap_fixpoint_suite() {
    let (stdout, stderr, ok) = run_fixture("spr32_bootstrap_fixpoint.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SPR-32-T01 PASSED: 3-STAGE BOOTSTRAP FIXPOINT IDEMPOTENCE (0 BYTES DIFF) VERIFIED!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr32_autonomous_binary_suite() {
    let (stdout, stderr, ok) = run_fixture("spr32_autonomous_binary.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("SPR-32-T02 PASSED: SEED COMPILERS SEVERED — 100% AUTONOMOUS STANDALONE BINARY VERIFIED!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn spr32_gate_g8_launch_suite() {
    let (stdout, stderr, ok) = run_fixture("spr32_gate_g8_launch.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("GATE G8 PASSED: OFFICIAL ROZE UNIVERSAL PRODUCTION LAUNCH COMPLETE!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

#[test]
fn roze_v2_java_go_syntax_suite() {
    let (stdout, stderr, ok) = run_fixture("roze_v2_java_go_syntax.roze");
    assert!(ok, "build/run failed:\nstdout:\n{}\nstderr:\n{}", stdout, stderr);
    assert!(stdout.contains("ROZE V2 JAVA 60% + GO 40% SYNTAX VERIFIED!"));
    assert!(!stdout.contains("ASSERTION FAILED"), "Assertion failed in stdout:\n{}", stdout);
}

















