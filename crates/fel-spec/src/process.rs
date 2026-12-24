use std::fs::{self, File};
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

pub(crate) struct Output {
    /// `None` if the command ran out of time.
    pub status: Option<ExitStatus>,
    pub stdout: String,
    pub stderr: String,
}

/// Runs a command with a time limit. Input and output go through files in `dir`,
/// because a full pipe would block the child.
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
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(io)? {
            break Some(status);
        }
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let read = |name: &str| {
        let bytes = fs::read(path(name)).map_err(io)?;
        Ok::<_, String>(String::from_utf8_lossy(&bytes).into_owned())
    };
    Ok(Output {
        status,
        stdout: read("stdout")?,
        stderr: read("stderr")?,
    })
}
