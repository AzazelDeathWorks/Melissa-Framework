//! Linux loopback server and real, encrypted, read-only CLI task baseline.
//! Standalone: rustc --edition=2024 -O resources.rs -o /tmp/studio-resources
//! Run with the path of the compiled Melissa binary. No model or browser needed.
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Default)]
struct Stats {
    peak: u64,
    rss: u64,
    threads: u64,
    ticks: u64,
    read: u64,
    written: u64,
}
fn field(s: &str, key: &str) -> Option<u64> {
    s.lines().find_map(|line| {
        line.strip_prefix(key)?
            .split_ascii_whitespace()
            .next()?
            .parse()
            .ok()
    })
}
impl Stats {
    fn update(&mut self, pid: u32) {
        let path = format!("/proc/{pid}");
        if let Ok(s) = fs::read_to_string(format!("{path}/status")) {
            self.peak = self.peak.max(field(&s, "VmHWM:").unwrap_or(0));
            self.rss = field(&s, "VmRSS:").unwrap_or(self.rss);
            self.threads = self.threads.max(field(&s, "Threads:").unwrap_or(0));
        }
        if let Ok(s) = fs::read_to_string(format!("{path}/io")) {
            self.read = self.read.max(field(&s, "rchar:").unwrap_or(0));
            self.written = self.written.max(field(&s, "wchar:").unwrap_or(0));
        }
        if let Ok(s) = fs::read_to_string(format!("{path}/stat")) {
            let mut values = s
                .rsplit_once(')')
                .unwrap()
                .1
                .split_ascii_whitespace()
                .skip(11);
            self.ticks = values.next().unwrap().parse::<u64>().unwrap()
                + values.next().unwrap().parse::<u64>().unwrap();
        }
    }
}
fn bound(name: &str, value: u64) {
    if let Ok(limit) = std::env::var(name) {
        assert!(
            value <= limit.parse::<u64>().expect("integer threshold"),
            "{name} exceeded ({value})"
        );
    }
}
fn run(binary: &Path, index: u32, rate: u64) {
    let root = std::env::temp_dir().join(format!("studio-{}-{index}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let root = Temp(root.canonicalize().unwrap());
    let home = root.0.join("home");
    let project = root.0.join("project");
    fs::create_dir(&project).unwrap();
    let start = Instant::now();
    let mut host = Command::new(binary)
        .arg("--home")
        .arg(&home)
        .args(["gui", "--no-open", "--workspace"])
        .arg(&project)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    let mut reader = BufReader::new(host.stdout.take().unwrap());
    reader.read_line(&mut line).unwrap();
    let start_us = start.elapsed().as_micros();
    if !line.contains("http://127.0.0.1:") {
        let _ = host.kill();
        let _ = host.wait();
        panic!("loopback launch failed")
    }
    if std::env::var_os("STUDIO_SEARCH_ONLY").is_some() {
        let result =
            std::panic::catch_unwind(|| measure_search(&host, &line, &project, index, rate));
        let _ = host.kill();
        let _ = host.wait();
        if let Err(e) = result {
            std::panic::resume_unwind(e)
        }
        return;
    }
    let mut idle = Stats::default();
    idle.update(host.id());
    let start_ticks = idle.ticks;
    thread::sleep(Duration::from_secs(2));
    assert!(
        host.try_wait().unwrap().is_none(),
        "server stopped before idle sample"
    );
    idle.update(host.id());
    let _ = host.kill();
    let _ = host.wait();
    assert!(idle.rss > 0);
    drop(reader);
    if std::env::var_os("STUDIO_IDLE_ONLY").is_some() {
        println!(
            "{index},{start_us},{},{},{},,,,,,",
            idle.rss,
            idle.threads,
            (idle.ticks - start_ticks) * 1000 / rate
        );
        return;
    }
    let data = "a".repeat(1024 * 1024 - 9);
    for i in 0..48 {
        let mut file = fs::File::create(project.join(format!("file{i:02}.txt"))).unwrap();
        writeln!(file, "{i:08}{data}").unwrap();
    }
    let start = Instant::now();
    let mut child = Command::new(binary)
        .arg("--home")
        .arg(home)
        .args(["--json", "task", "new", "--workspace"])
        .arg(&project)
        .args([
            "--goal",
            "Read-only resource measurement",
            "--profile",
            "melissa.code.implementer",
        ])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let mut busy = Stats::default();
    loop {
        busy.update(child.id());
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success());
            break;
        }
        thread::sleep(Duration::from_millis(4));
    }
    let elapsed = start.elapsed().as_millis();
    assert!(busy.peak > 0 && busy.read >= 48 * 1024 * 1024);
    println!(
        "{index},{start_us},{},{},{},{},{elapsed},{},{},{},{}",
        idle.rss,
        idle.threads,
        (idle.ticks - start_ticks) * 1000 / rate,
        busy.peak,
        busy.ticks * 1000 / rate,
        busy.threads,
        busy.read,
        busy.written
    );
    bound("STUDIO_MAX_IDLE_KIB", idle.rss);
    bound("STUDIO_MAX_TASK_KIB", busy.peak);
    bound("STUDIO_MAX_READ_CHARS", busy.read);
    bound("STUDIO_MAX_THREADS", idle.threads.max(busy.threads));
    bound(
        "STUDIO_MAX_IDLE_CPU_MS",
        (idle.ticks - start_ticks) * 1000 / rate,
    );
}
fn main() {
    let binary = std::env::args_os().nth(1).expect("Melissa binary path");
    let rate = Command::new("getconf").arg("CLK_TCK").output().unwrap();
    let rate = std::str::from_utf8(&rate.stdout)
        .unwrap()
        .trim()
        .parse::<u64>()
        .unwrap();
    if std::env::var_os("STUDIO_SEARCH_ONLY").is_some() {
        println!(
            "trial,pass,start_rss_kib,current_rss_kib,peak_kib,search_ms,cumulative_cpu_ms,cumulative_read_chars"
        );
    } else {
        println!(
            "trial,gui_ready_us,idle_rss_kib,idle_threads,idle_cpu_ms_per_2s,task_peak_kib,task_ms,task_cpu_ms,task_threads,task_read_chars,task_written_chars"
        );
    }
    let rounds =
        std::env::var("STUDIO_TRIALS").map_or(3, |s| s.parse::<u32>().expect("trial count"));
    assert!((1..=100).contains(&rounds));
    for i in 1..=rounds {
        run(Path::new(&binary), i, rate);
    }
}

/// Exercise the same loopback route used by Studio. The secret never appears
/// on the command line, in CSV, or in error messages.
fn measure_search(host: &std::process::Child, url: &str, root: &Path, index: u32, rate: u64) {
    use std::{io::Read, net::TcpStream};
    let token = url.split_once("#token=").unwrap().1.trim();
    let port = url
        .split_once("http://127.0.0.1:")
        .unwrap()
        .1
        .split('/')
        .next()
        .unwrap()
        .parse::<u16>()
        .unwrap();
    let data = "example text 01\n".repeat(65536);
    assert_eq!(data.len(), 1 << 20);
    for n in 0..24 {
        let mut file = fs::File::create(root.join(format!("note-{n}.txt"))).unwrap();
        file.write_all(data.as_bytes()).unwrap();
        if n == 17 {
            file.write_all(b"\nReleaseMarker\n").unwrap();
        }
    }
    let mut before = Stats::default();
    before.update(host.id());
    let mut after = Stats::default();
    for pass in 1..=2 {
        let mut socket = TcpStream::connect(("127.0.0.1", port)).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(45)))
            .unwrap();
        let payload = r#"{"query":"releasemarker"}"#;
        let started = Instant::now();
        write!(socket,"POST /api/workspace/search HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\nX-Melissa-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",payload.len()).unwrap();
        let mut response = String::new();
        socket.read_to_string(&mut response).unwrap();
        let ms = started.elapsed().as_millis();
        assert!(
            response.starts_with("HTTP/1.1 200")
                && response.contains("\"indexed_files\":24")
                && response.contains("\"excerpt\":\"ReleaseMarker\"")
                && response.contains("\"path\":\"note-17.txt\"")
        );
        if pass == 2 {
            assert!(response.contains("\"reindexed_files\":0"));
        }
        after.update(host.id());
        println!(
            "{index},{pass},{},{},{},{ms},{},{}",
            before.rss,
            after.rss,
            after.peak,
            (after.ticks - before.ticks) * 1000 / rate,
            after.read - before.read
        );
        bound("STUDIO_MAX_SEARCH_KIB", after.peak);
    }
}
