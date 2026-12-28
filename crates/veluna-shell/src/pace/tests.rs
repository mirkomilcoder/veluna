use std::{
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
};

use windows::Win32::{
    System::Threading::{CREATE_NO_WINDOW, GetCurrentThread, GetThreadTimes},
    UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, GetForegroundWindow, SW_SHOW, SetForegroundWindow,
        ShowWindow, WS_EX_TOPMOST, WS_POPUP,
    },
};
use windows::core::w;

use super::{windows_side::Hands, *};

/// Another program, for as long as the test needs it: this one under another
/// name, started so that it does not count as a part of the test.
struct Other {
    exe: PathBuf,
}

impl Other {
    fn start(name: &str, work: &str, seconds: u64) -> Self {
        windows_side::be_plain();
        let exe = std::env::temp_dir().join(name);
        std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        let ended = Command::new("cmd")
            .args(["/c", "start", "", "/b"])
            .arg(&exe)
            .args(["pace::tests::other", "--exact", "--ignored"])
            .env("PACE_WORK", work)
            .env("PACE_SECONDS", seconds.to_string())
            .creation_flags(CREATE_NO_WINDOW.0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        assert!(ended.is_ok_and(|status| status.success()));
        std::thread::sleep(Duration::from_millis(700));
        Self { exe }
    }
}

impl Drop for Other {
    fn drop(&mut self) {
        let name = self.exe.file_name().unwrap().to_owned();
        let _ = Command::new("taskkill")
            .args(["/f", "/im"])
            .arg(name)
            .creation_flags(CREATE_NO_WINDOW.0)
            .output();
        // Its file can be written again only once it has ended.
        for _ in 0..100 {
            if std::fs::remove_file(&self.exe).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

fn spin(time: Duration) {
    let start = Instant::now();
    while start.elapsed() < time {
        std::hint::spin_loop();
    }
}

/// A fixed piece of work, so that waiting for the processor shows in its time.
fn work(rounds: u64) -> u64 {
    (0..rounds).fold(7u64, |a, b| {
        std::hint::black_box(a.rotate_left(5) ^ b).wrapping_mul(0x9E37_79B9_7F4A_7C15)
    })
}

#[test]
#[ignore = "the other program of these tests"]
fn other() {
    let Ok(kind) = std::env::var("PACE_WORK") else {
        return;
    };
    let seconds: u64 = std::env::var("PACE_SECONDS").unwrap().parse().unwrap();
    let end = Instant::now() + Duration::from_secs(seconds);
    if kind == "parent" {
        std::thread::sleep(Duration::from_millis(1500));
        let _ = Command::new("ping").args(["-n", "8", "127.0.0.1"]).status();
        return;
    }
    if kind == "disk" {
        flood(end);
        return;
    }
    // Memory that is full of something and then left alone.
    let _kept = kind
        .strip_prefix("hold ")
        .map(|mb| fill(mb.parse().unwrap()));
    let threads = if kind == "burn" {
        std::thread::available_parallelism().map_or(1, usize::from)
    } else {
        1
    };
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while Instant::now() < end {
                    if kind == "burn" {
                        spin(Duration::from_millis(50));
                    } else {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                }
            });
        }
    });
}

/// A file opened past Windows' cache, so that it is the disk that answers.
fn past_cache(path: &std::path::Path, write: bool) -> std::fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    // FILE_FLAG_NO_BUFFERING and, for writing, FILE_FLAG_WRITE_THROUGH.
    std::fs::OpenOptions::new()
        .read(true)
        .write(write)
        .create(write)
        .share_mode(7)
        .custom_flags(0x2000_0000 | if write { 0x8000_0000 } else { 0 })
        .open(path)
        .unwrap()
}

const BLOCK: usize = 64 * 1024;

/// Memory such a file accepts: from a page's edge on.
fn block(bytes: usize) -> (Vec<u8>, usize) {
    let buffer = vec![0x5Au8; bytes + 4096];
    let edge = buffer.as_ptr().align_offset(4096);
    (buffer, edge)
}

/// Eight writers at once that never pause, as a large copy or a backup.
fn flood(end: Instant) {
    use std::os::windows::fs::FileExt;
    std::thread::scope(|scope| {
        for writer in 0..8u64 {
            scope.spawn(move || {
                let path = std::env::temp_dir().join(format!("pace-flood-{writer}.bin"));
                let file = past_cache(&path, true);
                let (buffer, edge) = block(1 << 20);
                let mut turn = 0u64;
                while Instant::now() < end {
                    let _ = file.seek_write(&buffer[edge..edge + (1 << 20)], (turn % 128) << 20);
                    turn += 1;
                }
            });
        }
    });
}

/// `mb` megabytes that cannot be squeezed.
fn fill(mb: usize) -> Vec<u64> {
    let mut seed = u64::from(std::process::id()) | 1;
    let mut kept = Vec::with_capacity(mb << 17);
    kept.extend((0..mb << 17).map(|_| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    }));
    std::hint::black_box(kept)
}

/// Milliseconds to go through all of `memory` once.
fn walk(memory: &[u64]) -> f32 {
    let start = Instant::now();
    std::hint::black_box(
        memory
            .iter()
            .step_by(512)
            .fold(0u64, |a, b| a.wrapping_add(*b)),
    );
    start.elapsed().as_secs_f32() * 1000.0
}

fn free_mb() -> usize {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: Fills in a structure of ours whose size is set.
    unsafe { GlobalMemoryStatusEx(&mut status) }.unwrap();
    (status.ullAvailPhys >> 20) as usize
}

fn find(name: &str) -> (u32, u64) {
    windows_side::find(name).unwrap()
}

#[test]
fn a_look_tells_of_this_very_program() {
    let before = windows_side::look().unwrap();
    spin(Duration::from_millis(300));
    let after = windows_side::look().unwrap();
    let scene = windows_side::scene(&after, Some(std::process::id()));
    let (whole, all) = after.since(&before, &scene);
    let own = all.iter().find(|p| p.id.0 == std::process::id()).unwrap();
    assert_eq!(own.role, Role::Front);
    assert!(own.cpu > 0.0 && own.cpu <= 1.0, "{own:?}");
    assert!(own.memory > 0.0 && own.memory < 0.5, "{own:?}");
    assert!(
        (0.0..=1.0).contains(&whole.busy) && whole.free > 0.0,
        "{whole:?}"
    );
}

/// Everything set on another program is given back, by the one who set it and
/// by the guard.
#[test]
fn what_is_taken_is_given_back() {
    let _other = Other::start("pace-idle.exe", "idle", 20);
    let id = find("pace-idle.exe");
    let plain = windows_side::settings(id).unwrap();
    let mut hands = Hands::default();
    hands.hold(id, Hold::Last);
    let held = windows_side::settings(id).unwrap();
    assert_ne!(plain, held);
    hands.hold(id, Hold::Soft);
    assert_ne!(windows_side::settings(id).unwrap(), held);
    hands.hold(id, Hold::Free);
    assert_eq!(windows_side::settings(id).unwrap(), plain);
    // Veluna ends in the middle of it.
    hands.hold(id, Hold::Low);
    std::mem::forget(hands);
    assert_ne!(windows_side::settings(id).unwrap(), plain);
    restore();
    assert_eq!(windows_side::settings(id).unwrap(), plain);
}

/// A tab opened by a browser that was held back is not held back for good.
#[test]
fn a_child_does_not_keep_what_its_parent_was_lent() {
    let _parent = Other::start("pace-parent.exe", "parent", 20);
    let id = find("pace-parent.exe");
    let plain = windows_side::settings(id).unwrap();
    let mut hands = Hands::default();
    hands.hold(id, Hold::Last);
    let before = windows_side::look().unwrap();
    // Let go before the child is seen, which is the harder case.
    let child = loop {
        std::thread::sleep(Duration::from_millis(50));
        if let Some(child) = windows_side::find("ping.exe") {
            break child;
        }
    };
    hands.hold(id, Hold::Free);
    assert_ne!(windows_side::settings(child).unwrap(), plain);
    hands.free_children(&windows_side::look().unwrap(), &before);
    assert_eq!(windows_side::settings(child).unwrap(), plain);
}

fn percentile(sorted: &[f32], part: f32) -> f32 {
    sorted[((sorted.len() - 1) as f32 * part) as usize]
}

/// An app that draws sixty pictures a second, a third of the time each: how
/// long after its beat each was ready, in milliseconds.
fn frames(rounds: u64, time: Duration) -> Vec<f32> {
    let beat = Duration::from_micros(16_667);
    let start = Instant::now();
    let mut late = Vec::new();
    let mut due = start;
    while start.elapsed() < time {
        due += beat;
        let now = Instant::now();
        if due > now {
            std::thread::sleep(due - now);
        } else {
            // Missed beats are not made up for, as on a screen.
            due = now;
        }
        work(rounds);
        late.push((Instant::now() - due).as_secs_f32() * 1000.0);
    }
    late.sort_by(f32::total_cmp);
    late
}

/// Milliseconds a real program takes to start, do a little and end.
fn launch() -> f32 {
    let start = Instant::now();
    let ended = Command::new("powershell")
        .args(["-NoProfile", "-Command", "Get-Process | Out-Null"])
        .creation_flags(CREATE_NO_WINDOW.0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    assert!(ended.is_ok());
    start.elapsed().as_secs_f32() * 1000.0
}

fn processor_time() -> Duration {
    let mut times = [windows::Win32::Foundation::FILETIME::default(); 4];
    let [created, exit, kernel, user] = &mut times;
    // SAFETY: Fills in four times of ours.
    unsafe { GetThreadTimes(GetCurrentThread(), created, exit, kernel, user) }.unwrap();
    let of = |t: windows::Win32::Foundation::FILETIME| {
        (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
    };
    Duration::from_nanos((of(times[2]) + of(times[3])) * 100)
}

/// Runs [`Pace`] beside `body`; what it cost, as a share of one core.
fn beside<T>(on: bool, body: impl FnOnce() -> T) -> (T, f32, usize) {
    if !on {
        return (body(), 0.0, 0);
    }
    let (stop, stopped) = mpsc::channel::<()>();
    let front = std::process::id();
    let pace = std::thread::spawn(move || {
        crate::power::set_thread_efficiency(true);
        let started = Instant::now();
        let mut pace = Pace::new(Some(front));
        let mut most = 0;
        let mut wait = Duration::ZERO;
        while stopped
            .recv_timeout(wait)
            .is_err_and(|e| e == RecvTimeoutError::Timeout)
        {
            wait = pace.look();
            most = most.max(pace.held());
        }
        (
            processor_time().as_secs_f32() / started.elapsed().as_secs_f32(),
            most,
        )
    });
    // It has to see the load before it can judge.
    std::thread::sleep(Duration::from_millis(2500));
    let result = body();
    let _ = stop.send(());
    let (cost, most) = pace.join().unwrap();
    (result, cost, most)
}

/// The measurement: Microsoft's for its efficiency mode (one thread per core
/// that never yields, apps started meanwhile), and a picture's smoothness.
/// Without and with [`Pace`], in turns, so that nothing else favours one.
#[test]
#[ignore = "keeps the whole PC busy for two minutes"]
fn measure() {
    windows_side::be_plain();
    // SAFETY: A window of ours in front, so that Windows treats this as the
    // app the user is in; it is destroyed below.
    let window = unsafe {
        let window = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("STATIC"),
            w!("pace"),
            WS_POPUP,
            0,
            0,
            300,
            200,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        let _ = ShowWindow(window, SW_SHOW);
        let _ = SetForegroundWindow(window);
        window
    };
    std::thread::sleep(Duration::from_millis(300));
    // SAFETY: A plain question.
    let in_front = unsafe { GetForegroundWindow() } == window;
    let mut rounds = 100_000;
    loop {
        let start = Instant::now();
        work(rounds);
        if start.elapsed() > Duration::from_micros(5500) {
            break;
        }
        rounds = rounds * 11 / 10;
    }
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    println!("cores {cores}, window in front: {in_front}");
    let time = Duration::from_secs(6);
    launch();
    let mut calm = [launch(), launch(), launch()];
    calm.sort_by(f32::total_cmp);
    let still = frames(rounds, time);
    println!(
        "nothing else running: picture p50 {:.1} p95 {:.1} p99 {:.1} ms, launch {:.0} ms",
        percentile(&still, 0.5),
        percentile(&still, 0.95),
        percentile(&still, 0.99),
        calm[1]
    );
    let _burn = Other::start("pace-burn.exe", "burn", 200);
    let mut results = [
        (Vec::new(), Vec::new(), Vec::new()),
        (Vec::new(), Vec::new(), Vec::new()),
    ];
    for round in 0..6 {
        let on = round % 2 == 1;
        let before = windows_side::look().unwrap();
        let ((late, launches), cost, most) = beside(on, || {
            (frames(rounds, time), [launch(), launch(), launch()])
        });
        let after = windows_side::look().unwrap();
        let scene = windows_side::scene(&after, Some(std::process::id()));
        let share = after
            .since(&before, &scene)
            .1
            .iter()
            .find(|p| p.name == "pace-burn.exe")
            .map_or(0.0, |p| p.cpu);
        let result = &mut results[usize::from(on)];
        result.0.extend(late);
        result.1.extend(launches);
        result.2.push(share);
        if on {
            println!("held {most}, own cost {:.2} % of one core", cost * 100.0);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    for (name, (late, launches, share)) in ["without", "with"].iter().zip(&mut results) {
        late.sort_by(f32::total_cmp);
        launches.sort_by(f32::total_cmp);
        let missed = late.iter().filter(|&&ms| ms > 16.7).count() as f32 / late.len() as f32;
        println!(
            "{name}: picture p50 {:.1} p95 {:.1} p99 {:.1} ms, late {:.1} %, launch median {:.0} worst {:.0} ms, background job had {:.0} % of the processor",
            percentile(late, 0.5),
            percentile(late, 0.95),
            percentile(late, 0.99),
            missed * 100.0,
            launches[launches.len() / 2],
            launches[launches.len() - 1],
            share.iter().sum::<f32>() / share.len() as f32 * 100.0
        );
    }
    // And what it costs when there is nothing to do.
    drop(_burn);
    let (_, cost, _) = beside(true, || std::thread::sleep(Duration::from_secs(20)));
    println!("calm: own cost {:.3} % of one core", cost * 100.0);
    // SAFETY: Our own window.
    unsafe {
        let _ = DestroyWindow(window);
    }
}

/// Little memory left, taken by programs that lie idle: what opening an app,
/// new memory and the app's own memory cost.
#[test]
#[ignore = "fills the PC's memory"]
fn measure_memory() {
    windows_side::be_plain();
    launch();
    let own = fill(300);
    let mut results = [[const { Vec::new() }; 3], [const { Vec::new() }; 3]];
    for round in 0..8 {
        let on = round % 2 == 1;
        let ((), _, held) = beside(on, || {
            // Three idle programs that leave half a gigabyte.
            let each = free_mb().saturating_sub(150) / 3;
            let names = ["pace-a.exe", "pace-b.exe", "pace-c.exe"];
            let _idle = names.map(|name| Other::start(name, &format!("hold {each}"), 60));
            let filled = Instant::now();
            while free_mb() > 700 && filled.elapsed() < Duration::from_secs(25) {
                std::thread::sleep(Duration::from_millis(200));
            }
            std::thread::sleep(Duration::from_secs(4));
            let result = &mut results[usize::from(on)];
            result[0].extend([launch(), launch()]);
            let start = Instant::now();
            let new = fill(1200);
            result[1].push(start.elapsed().as_secs_f32() * 1000.0);
            result[2].push(walk(&own));
            drop(new);
            result[0].extend([launch(), launch()]);
        });
        println!("memory round {round}: held {held}");
        std::thread::sleep(Duration::from_secs(2));
    }
    for (name, result) in ["without", "with"].iter().zip(&mut results) {
        let [launches, new, own] = result.each_mut().map(|values| {
            values.sort_by(f32::total_cmp);
            (values[values.len() / 2], values[values.len() - 1])
        });
        println!(
            "memory: {name}: launch median {:.0} worst {:.0} ms, 1.2 GB of new memory {:.0} worst {:.0} ms, own memory again {:.0} worst {:.0} ms",
            launches.0, launches.1, new.0, new.1, own.0, own.1
        );
    }
}

/// A backup writes without pause while the app in front reads its files.
#[test]
#[ignore = "keeps the disk busy for a minute"]
fn measure_disk() {
    use std::os::windows::fs::FileExt;
    windows_side::be_plain();
    let path = std::env::temp_dir().join("pace-own.bin");
    std::fs::write(&path, vec![1u8; 256 << 20]).unwrap();
    let file = past_cache(&path, false);
    let (mut buffer, edge) = block(BLOCK);
    let mut place = 7u64;
    let mut read = |time: Duration| {
        let start = Instant::now();
        let mut times = Vec::new();
        while start.elapsed() < time {
            place = place
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let one = Instant::now();
            file.seek_read(
                &mut buffer[edge..edge + BLOCK],
                (place >> 40) % 4096 * BLOCK as u64,
            )
            .unwrap();
            times.push(one.elapsed().as_secs_f32() * 1000.0);
        }
        times
    };
    let mut alone = read(Duration::from_secs(3));
    alone.sort_by(f32::total_cmp);
    println!(
        "disk: alone: a read p50 {:.2} p95 {:.2} ms",
        percentile(&alone, 0.5),
        percentile(&alone, 0.95)
    );
    let _flood = Other::start("pace-flood.exe", "disk", 120);
    let mut results = [Vec::new(), Vec::new()];
    for round in 0..6 {
        let on = round % 2 == 1;
        let before = windows_side::look().unwrap();
        let ((), _, held) = beside(on, || {
            // It reads from before it is judged, as an app would.
            read(Duration::from_millis(1500));
            results[usize::from(on)].extend(read(Duration::from_secs(5)));
        });
        let after = windows_side::look().unwrap();
        let scene = windows_side::scene(&after, Some(std::process::id()));
        let written = after
            .since(&before, &scene)
            .1
            .iter()
            .find(|p| p.name == "pace-flood.exe")
            .map_or(0.0, |p| p.disk);
        println!(
            "disk round {round}: held {held}, background {:.0} MB/s",
            written / 1_000_000.0
        );
        std::thread::sleep(Duration::from_millis(500));
    }
    for (name, times) in ["without", "with"].iter().zip(&mut results) {
        let speed = times.len() as f32 * BLOCK as f32 / 15_000_000.0;
        times.sort_by(f32::total_cmp);
        println!(
            "disk: {name}: a read p50 {:.2} p95 {:.2} p99 {:.2} ms, {speed:.0} MB/s",
            percentile(times, 0.5),
            percentile(times, 0.95),
            percentile(times, 0.99)
        );
    }
    drop(file);
    let _ = std::fs::remove_file(path);
}
