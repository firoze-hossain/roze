# 🌹 Roze v2.0 Production Cookbook (Java 60% + Go 40%)

Practical, production-grade recipes demonstrating Roze's versatility across multiple software domains.

---

## Recipe 1: High-Performance HTTP Microservice
```roze
import "web";

func main() {
    port := 8080;
    server := http_server_start(port);
    println("🚀 Server running on http://localhost:8080");

    while (true) {
        req := http_server_accept(server);
        path := map_get(req, "path");

        if path == "/health" {
            http_server_respond(req, 200, "{\"status\": \"healthy\", \"version\": \"1.0.0\"}");
        } else if path == "/api/hello" {
            http_server_respond(req, 200, "{\"message\": \"Hello from Roze!\"}");
        } else {
            http_server_respond(req, 404, "{\"error\": \"not found\"}");
        }
    }
}
```

---

## Recipe 2: Safe Memory & FFI Interoperability
```roze
extern "C" func getpid() int;
extern "C" func gettimeofday(tv rawpointer, tz rawpointer) int;

func main() {
    pid := getpid();
    println("Process PID: " + pid);

    unsafe {
        buffer := alloc(16);
        defer free_ptr(buffer);
        gettimeofday(buffer, null);
        println("High-resolution clock retrieved safely via FFI.");
    }
}
```

---

## Recipe 3: Java 25 `switch`, `record`, & `interface`
```roze
record Point(x int, y int);

interface Shape {
    func area() int;
}

class Rect implements Shape {
    w int;
    h int;
}

impl Shape for Rect {
    func area() int {
        return this.w * this.h;
    }
}

func describe(code int) {
    switch (code) {
        case 200 -> println("OK");
        case 404 -> println("Not Found");
        default -> println("Status: " + code);
    }
}

func main() {
    p := new Point(10, 20);
    r := new Rect(6, 7);
    println("Point x=" + p.x + ", Rect area=" + r.area());
    describe(200);
}
```

---

## Recipe 4: Concurrent Pipeline with Channels
```roze
import "concurrency";

func worker(id int, jobs Channel, results Channel) {
    while (true) {
        task_id := channel_recv(jobs);
        if (task_id < 0) { break; } // Poison pill
        computation := task_id * task_id;
        channel_send(results, computation);
    }
}

func main() {
    jobs := channel_new();
    results := channel_new();

    // Spawn 4 worker goroutines
    for (var i int = 0; i < 4; i = i + 1) {
        go worker(i, jobs, results);
    }

    // Submit 10 tasks
    for (var j int = 1; j <= 10; j = j + 1) {
        channel_send(jobs, j);
    }

    // Collect results
    for (var r int = 1; r <= 10; r = r + 1) {
        res := channel_recv(results);
        println("Result received: " + res);
    }
}
```

---

## Recipe 5: Bare-Metal x86_64 Kernel
```roze
// Multiboot2 FreeStanding Kernel Entry
func kernel_main() {
    vga_clear();
    vga_set_color(14, 0); // Yellow on Black
    vga_print("🌹 ROZE BARE-METAL KERNEL INITIALIZED\n");
    vga_print("Memory Map & CPU Multiprocessing Active.\n");

    while true {
        // Idle halt loop
    }
}
```
