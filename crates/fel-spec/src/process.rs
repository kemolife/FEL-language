use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

/// A command that prints more than this to one of its outputs is stopped.
pub(crate) const MAX_OUTPUT: u64 = 16 * 1024 * 1024;

pub(crate) enum End {
    Exit(ExitStatus),
    OutOfTime,
    TooMuchOutput,
}

pub(crate) struct Output {
    pub end: End,
    /// At most `MAX_OUTPUT` bytes of each.
    pub stdout: String,
    pub stderr: String,
}

/// Runs a command with a limit on its time and its output. Input and output go
/// through files in `dir`, because a full pipe would block the child. Two commands
/// must not use the same `dir` at the same time.
pub(crate) fn run(
    cmd: &mut Command,
    dir: &Path,
    input: &str,
    limit: Duration,
) -> Result<Output, String> {
    let program = cmd.get_program().to_string_lossy().into_owned();
    let io = |e: std::io::Error| format!("cannot run {program}: {e}");
    let path = |name: &str| dir.join(name);
    fs::write(path("stdin"), input).map_err(io)?;
    let mut child = cmd
        .stdin(File::open(path("stdin")).map_err(io)?)
        .stdout(Stdio::from(File::create(path("stdout")).map_err(io)?))
        .stderr(Stdio::from(File::create(path("stderr")).map_err(io)?))
        .spawn()
        .map_err(io)?;
    let too_big = |name: &str| fs::metadata(path(name)).is_ok_and(|m| m.len() > MAX_OUTPUT);
    let start = Instant::now();
    let end = loop {
        let status = child.try_wait().map_err(io)?;
        let stop = if too_big("stdout") || too_big("stderr") {
            End::TooMuchOutput
        } else if let Some(status) = status {
            break End::Exit(status);
        } else if start.elapsed() > limit {
            End::OutOfTime
        } else {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        };
        if status.is_none() {
            kill_tree(&mut child);
        }
        break stop;
    };
    let read = |name: &str| {
        let mut bytes = Vec::new();
        let file = File::open(path(name)).map_err(io)?;
        file.take(MAX_OUTPUT).read_to_end(&mut bytes).map_err(io)?;
        Ok::<_, String>(String::from_utf8_lossy(&bytes).into_owned())
    };
    Ok(Output {
        end,
        stdout: read("stdout")?,
        stderr: read("stderr")?,
    })
}

/// Stops a child and everything it started, such as the `rustc` of a `cargo`.
///
/// The child stays in our process group, so that Ctrl-C still reaches it. That is
/// why this looks for descendants instead of killing a group.
fn kill_tree(child: &mut Child) {
    #[cfg(unix)]
    {
        // Stopped processes cannot start new ones while we look for the rest.
        let mut found = vec![child.id()];
        for _ in 0..10 {
            signal("STOP", &found);
            let all = with_descendants(child.id());
            if all.len() <= found.len() {
                break;
            }
            found = all;
        }
        signal("KILL", &found);
    }
    #[cfg(windows)]
    let _ = Command::new("taskkill")
        .args(["/T", "/F", "/PID", &child.id().to_string()])
        .output();
    let _ = child.kill();
    let _ = child.wait();
}

/// `kill` is built into the shell, so it works where the program is not installed.
#[cfg(unix)]
fn signal(name: &str, pids: &[u32]) {
    let _ = Command::new("sh")
        .args(["-c", "kill -s \"$@\"", "sh", name])
        .args(pids.iter().map(u32::to_string))
        .output();
}

#[cfg(unix)]
fn with_descendants(root: u32) -> Vec<u32> {
    let out = Command::new("ps")
        .args(["-A", "-o", "pid=", "-o", "ppid="])
        .output();
    let text = out.map_or(String::new(), |o| {
        String::from_utf8_lossy(&o.stdout).into_owned()
    });
    let processes: Vec<(u32, u32)> = text
        .lines()
        .filter_map(|l| {
            let mut numbers = l.split_whitespace().map(str::parse);
            Some((numbers.next()?.ok()?, numbers.next()?.ok()?))
        })
        .collect();
    let mut tree = vec![root];
    let mut next = 0;
    while let Some(parent) = tree.get(next).copied() {
        let children = processes.iter().filter(|(_, p)| *p == parent);
        tree.extend(children.map(|(pid, _)| *pid));
        next += 1;
    }
    tree
}
