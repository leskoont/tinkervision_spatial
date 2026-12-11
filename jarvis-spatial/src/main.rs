#[cfg(not(target_os = "windows"))]
fn main() {
    eprintln!("This client runs on Windows.");
}

#[cfg(target_os = "windows")]
mod windows_app {
    use jarvis_spatial::{calibration, protocol, Action, Controller};
    use std::{
        io::{self, BufRead, Read, Write},
        process::{Command, Stdio},
        sync::mpsc::{sync_channel, TryRecvError},
        thread,
        time::{Duration, Instant, SystemTime, UNIX_EPOCH},
    };
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct MouseInput {
        dx: i32,
        dy: i32,
        data: u32,
        flags: u32,
        time: u32,
        extra: usize,
    }
    #[repr(C)]
    union InputData {
        mouse: MouseInput,
        _padding: [usize; 4],
    }
    #[repr(C)]
    struct Input {
        kind: u32,
        data: InputData,
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetAsyncKeyState(key: i32) -> i16;
        fn GetSystemMetrics(index: i32) -> i32;
        fn SetCursorPos(x: i32, y: i32) -> i32;
        fn SetProcessDPIAware() -> i32;
        fn SendInput(count: u32, inputs: *const Input, size: i32) -> u32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(
            attributes: *mut std::ffi::c_void,
            initial_owner: i32,
            name: *const u16,
        ) -> *mut std::ffi::c_void;
        fn GetLastError() -> u32;
        fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
    }
    struct SingleInstance(*mut std::ffi::c_void);
    impl SingleInstance {
        fn acquire() -> io::Result<Self> {
            let name: Vec<u16> = "Local\\JarvisSpatialController"
                .encode_utf16()
                .chain(Some(0))
                .collect();
            let handle = unsafe { CreateMutexW(std::ptr::null_mut(), 0, name.as_ptr()) };
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            if unsafe { GetLastError() } == 183 {
                unsafe { CloseHandle(handle) };
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "another controller is running",
                ));
            }
            Ok(Self(handle))
        }
    }
    impl Drop for SingleInstance {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }
    fn down(k: i32) -> bool {
        unsafe { GetAsyncKeyState(k) < 0 }
    }
    fn mouse(flags: u32, data: u32) -> bool {
        let i = Input {
            kind: 0,
            data: InputData {
                mouse: MouseInput {
                    dx: 0,
                    dy: 0,
                    data,
                    flags,
                    time: 0,
                    extra: 0,
                },
            },
        };
        unsafe { SendInput(1, &i, std::mem::size_of::<Input>() as i32) == 1 }
    }
    fn guard(probe: bool) {
        let mut held = false;
        for b in io::stdin().lock().bytes() {
            match b {
                Ok(b'P') => held = true,
                Ok(b'U') => held = false,
                Ok(_) => (),
                Err(_) => break,
            }
        }
        if probe {
            println!("{}", if held { "RELEASE" } else { "CLEAR" });
        } else if held {
            mouse(0x0004, 0);
        }
    }
    struct OwnedSsh(std::process::Child);
    impl OwnedSsh {
        fn ack(&mut self, generation: u64, state: &str) -> io::Result<()> {
            let input = self.0.stdin.as_mut().ok_or_else(|| {
                io::Error::new(io::ErrorKind::BrokenPipe, "SSH control channel unavailable")
            })?;
            writeln!(input, "ack {} {}", generation, state)?;
            input.flush()
        }
    }
    impl Drop for OwnedSsh {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    struct Executor {
        guard: std::process::Child,
        held: bool,
        dry: bool,
    }
    impl Executor {
        fn signal(&mut self, b: u8) -> io::Result<()> {
            let p =
                self.guard.stdin.as_mut().ok_or_else(|| {
                    io::Error::new(io::ErrorKind::BrokenPipe, "watchdog unavailable")
                })?;
            p.write_all(&[b])?;
            p.flush()
        }
        fn apply(&mut self, actions: Vec<Action>) -> io::Result<()> {
            for action in actions {
                match action {
                    Action::Move { x, y } => {
                        if !self.dry {
                            let w = unsafe { GetSystemMetrics(0) };
                            let h = unsafe { GetSystemMetrics(1) };
                            if w <= 0
                                || h <= 0
                                || unsafe {
                                    SetCursorPos(
                                        (x * (w - 1) as f32).round() as i32,
                                        (y * (h - 1) as f32).round() as i32,
                                    )
                                } == 0
                            {
                                return Err(io::Error::new(
                                    io::ErrorKind::Other,
                                    "cursor movement failed",
                                ));
                            }
                        }
                    }
                    Action::ButtonDown => {
                        if !self.dry {
                            self.signal(b'P')?;
                            self.held = true;
                            if !mouse(0x0002, 0) {
                                return Err(io::Error::new(
                                    io::ErrorKind::Other,
                                    "button down failed",
                                ));
                            }
                        }
                    }
                    Action::ButtonUp => {
                        if self.held {
                            if !self.dry && !mouse(0x0004, 0) {
                                return Err(io::Error::new(
                                    io::ErrorKind::Other,
                                    "button up failed",
                                ));
                            }
                            self.held = false;
                            self.signal(b'U')?
                        }
                    }
                    Action::Scroll(d) => {
                        if !self.dry && !mouse(0x0800, ((d * 120) as i32) as u32) {
                            return Err(io::Error::new(io::ErrorKind::Other, "scroll failed"));
                        }
                    }
                }
            }
            Ok(())
        }
    }
    impl Drop for Executor {
        fn drop(&mut self) {
            if self.held {
                if mouse(0x0004, 0) {
                    self.held = false;
                    let _ = self.signal(b'U');
                }
            }
            let _ = self.guard.stdin.take();
            let _ = self.guard.wait();
        }
    }
    pub fn run() -> io::Result<()> {
        if std::env::args().any(|x| x == "--guard-probe") {
            guard(true);
            return Ok(());
        }
        if std::env::args().any(|x| x == "--guard") {
            guard(false);
            return Ok(());
        }
        let args: Vec<String> = std::env::args().collect();
        if let Some(pair) = args.windows(2).find(|w| w[0] == "--replay") {
            if args.iter().any(|a| a == "--record") {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "record and replay cannot be combined",
                ));
            }
            let file = std::fs::File::open(&pair[1])?;
            let stats = jarvis_spatial::events::replay(
                io::BufReader::new(file),
                jarvis_spatial::Config {
                    timeout_ms: 500,
                    ..Default::default()
                },
            )?;
            println!("OFFLINE REPLAY вЂ” no system input: {stats:?}");
            return Ok(());
        }
        if args
            .last()
            .is_some_and(|a| a == "--record" || a == "--replay")
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "record/replay requires a path",
            ));
        }
        let dry = args.iter().any(|x| x == "--dry-run");
        // Avoid coordinate virtualization for the primary display.
        unsafe {
            SetProcessDPIAware();
        }
        let duration = if dry {
            args.windows(2)
                .find(|w| w[0] == "--seconds")
                .and_then(|w| w[1].parse::<u64>().ok())
                .map(Duration::from_secs)
        } else {
            None
        };
        if args.last().is_some_and(|arg| arg == "--config") {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "--config requires a path",
            ));
        }
        let config_text = if let Some(pair) = args.windows(2).find(|w| w[0] == "--config") {
            std::fs::read_to_string(&pair[1])?
        } else {
            String::new()
        };
        let mut cfg = calibration::parse(&config_text)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let _instance = SingleInstance::acquire()?;
        let mut recording = if let Some(pair) = args.windows(2).find(|w| w[0] == "--record") {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&pair[1])?;
            file.write_all(b"JARVIS_EVENTS_V1\n")?;
            Some(file)
        } else {
            None
        };
        let recording_start = Instant::now();
        let guard = Command::new(std::env::current_exe()?)
            .arg("--guard")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let mut exec = Executor {
            guard,
            held: false,
            dry,
        };
        let ssh_config =
            std::path::PathBuf::from(std::env::var_os("USERPROFILE").ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "USERPROFILE is missing")
            })?)
            .join(".ssh")
            .join("config")
            .to_string_lossy()
            .into_owned();
        let ssh_host = std::env::var("TINKER_SSH_HOST").unwrap_or_else(|_| "tinker".into());
        let remote_stream = std::env::var("TINKER_REMOTE_STREAM")
            .unwrap_or_else(|_| "jarvis-spatial/edge-native/target/release/hand_stream".into());
        let mut ssh = OwnedSsh(
            Command::new("ssh.exe")
                .args([
                    "-F",
                    &ssh_config,
                    "-T",
                    "-o",
                    "BatchMode=yes",
                    "-o",
                    "ConnectTimeout=8",
                    "-o",
                    "ServerAliveInterval=5",
                    "-o",
                    "ServerAliveCountMax=2",
                    &ssh_host,
                    &remote_stream,
                ])
                .stdout(Stdio::piped())
                .stdin(Stdio::piped())
                .stderr(Stdio::inherit())
                .spawn()?,
        );
        let stdout = ssh
            .0
            .stdout
            .take()
            .ok_or_else(|| io::Error::new(io::ErrorKind::Other, "SSH output unavailable"))?;
        ssh.ack(0, "disabled")?;
        let (tx, rx) = sync_channel(1);
        thread::spawn(move || {
            let mut reader = io::BufReader::new(stdout);
            loop {
                let mut line = String::new();
                match reader.by_ref().take(514).read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        if let Some(file) = recording.as_mut() {
                            if writeln!(
                                file,
                                "{}\t{}",
                                recording_start.elapsed().as_millis(),
                                line.trim_end()
                            )
                            .and_then(|_| file.flush())
                            .is_err()
                            {
                                eprintln!("Recording write failed; closing stream.");
                                break;
                            }
                            if file
                                .metadata()
                                .map(|m| m.len() > 16 * 1024 * 1024)
                                .unwrap_or(true)
                            {
                                eprintln!("Recording limit reached; closing stream.");
                                break;
                            }
                        }
                        let frame = protocol::parse(&line);
                        let _ = tx.try_send((Instant::now(), frame));
                    }
                }
            }
        });
        let mut controller =
            Controller::new(cfg).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let start = Instant::now();
        let mut last_seq = None;
        let mut clock_offset: Option<i128> = None;
        let (mut was_f9, mut was_esc) = (false, false);
        let mut last_generation: Option<u64> = None;
        println!(
            "JARVIS Spatial: disabled. Use Tinker Vision to enable; ESC/F9 stop.{}",
            if dry { " DRY RUN" } else { "" }
        );
        loop {
            if duration.is_some_and(|limit| start.elapsed() >= limit) {
                exec.apply(controller.reset())?;
                println!("Dry-run complete.");
                break;
            }
            if exec.guard.try_wait()?.is_some() {
                exec.apply(controller.reset())?;
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, "watchdog exited"));
            }
            let (f9, esc) = (down(0x78), down(0x1b));
            if (f9 && !was_f9) || (esc && !was_esc) {
                exec.apply(controller.reset())?;
                let _ = ssh.ack(last_generation.unwrap_or(0), "disabled");
                println!("Stopped.");
                break;
            }
            was_f9 = f9;
            was_esc = esc;
            let now = start.elapsed().as_millis().min(u64::MAX as u128) as u64;
            match rx.try_recv() {
                Ok((at, Ok(frame))) => {
                    if dry {
                        println!("frame {} hands {}", frame.sequence, frame.hands.len());
                    }
                    let wall_now = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map_err(|_| io::Error::new(io::ErrorKind::Other, "invalid system time"))?
                        .as_millis()
                        .min(u64::MAX as u128) as u64;
                    if !frame.control_requested && frame.hands.is_empty() {
                        let estimate = wall_now as i128 - frame.captured_ms as i128;
                        clock_offset = Some(
                            clock_offset
                                .map(|old| old.min(estimate))
                                .unwrap_or(estimate),
                        );
                    }
                    let captured_ms = (frame.captured_ms as i128 + clock_offset.unwrap_or(0))
                        .clamp(0, u64::MAX as i128) as u64;
                    if at.elapsed() > Duration::from_millis(cfg.timeout_ms)
                        || !protocol::timestamp_fresh(captured_ms, wall_now, cfg.timeout_ms, 1000)
                        || last_seq.is_some_and(|n| frame.sequence <= n)
                    {
                        exec.apply(controller.reset())?;
                        let _ = ssh.ack(last_generation.unwrap_or(0), "error");
                        println!("Stale or out-of-order data; control disabled");
                    } else {
                        last_seq = Some(frame.sequence);
                        if last_generation.is_some_and(|g| frame.control_generation < g) {
                            exec.apply(controller.reset())?;
                            let _ = ssh.ack(last_generation.unwrap_or(0), "error");
                            return Err(io::Error::new(
                                io::ErrorKind::InvalidData,
                                "control session restarted",
                            ));
                        }
                        if last_generation != Some(frame.control_generation) {
                            exec.apply(controller.reset())?;
                            cfg.leading = frame.leading;
                            if let Some(settings) = frame.settings {
                                settings
                                    .apply(&mut cfg)
                                    .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                                println!("Cursor settings applied from Tinker Vision.");
                            }
                            controller = Controller::new(cfg)
                                .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
                            let first = last_generation.is_none();
                            last_generation = Some(frame.control_generation);
                            if frame.control_requested && !first {
                                exec.apply(controller.set_enabled(true))?;
                                ssh.ack(
                                    frame.control_generation,
                                    if dry { "dry-run" } else { "enabled" },
                                )?;
                                println!(
                                    "Control enabled from Tinker Vision. Leading: {:?}",
                                    frame.leading
                                );
                            } else {
                                ssh.ack(frame.control_generation, "disabled")?;
                                println!("Control disabled. Leading: {:?}", frame.leading);
                            }
                        }
                        if !frame.control_requested && controller.is_enabled() {
                            exec.apply(controller.reset())?;
                            ssh.ack(frame.control_generation, "disabled")?;
                        }
                        let was = controller.is_enabled();
                        exec.apply(controller.frame(
                            now.saturating_sub(wall_now.saturating_sub(captured_ms)),
                            &frame.hands,
                        ))?;
                        if was && !controller.is_enabled() {
                            ssh.ack(frame.control_generation, "lost")?;
                            println!("Hand lost; control disabled.");
                        }
                    }
                }
                Ok((_, Err(_))) => {
                    exec.apply(controller.reset())?;
                    let _ = ssh.ack(last_generation.unwrap_or(0), "error");
                    println!("Invalid frame; control disabled.");
                }
                Err(TryRecvError::Empty) => (),
                Err(TryRecvError::Disconnected) => {
                    exec.apply(controller.reset())?;
                    println!("SSH stream closed; control disabled.");
                    return Err(io::Error::new(
                        io::ErrorKind::ConnectionAborted,
                        "SSH stream closed",
                    ));
                }
            }
            let was = controller.is_enabled();
            exec.apply(controller.tick(now))?;
            if was && !controller.is_enabled() {
                let _ = ssh.ack(last_generation.unwrap_or(0), "lost");
                println!("Timeout; control disabled.");
            }
            if let Some(status) = ssh.0.try_wait()? {
                exec.apply(controller.reset())?;
                println!("SSH exited: {status}");
                return Err(io::Error::new(
                    io::ErrorKind::ConnectionAborted,
                    "SSH exited",
                ));
            }
            thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    }
    pub fn run_reconnecting() -> io::Result<()> {
        loop {
            match run() {
                Ok(()) => return Ok(()),
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::ConnectionAborted
                            | io::ErrorKind::BrokenPipe
                            | io::ErrorKind::InvalidData
                    ) =>
                {
                    if std::env::args().any(|a| a == "--record" || a == "--replay") {
                        return Err(e);
                    }
                    eprintln!("Connection lost ({e}); control disabled, retrying in 2 seconds. Esc/F9 stops.");
                    let deadline = Instant::now() + Duration::from_secs(2);
                    while Instant::now() < deadline {
                        if down(0x1b) || down(0x78) {
                            return Ok(());
                        }
                        thread::sleep(Duration::from_millis(50));
                    }
                }
                Err(e) => return Err(e),
            }
        }
    }
}
#[cfg(target_os = "windows")]
fn main() {
    if let Err(e) = windows_app::run_reconnecting() {
        eprintln!("ERROR: {e}");
        std::process::exit(1)
    }
}
