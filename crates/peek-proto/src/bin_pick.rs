#![windows_subsystem = "windows"]
use std::{
    fs::OpenOptions,
    io::{self, Write},
    path::PathBuf,
    process::Command,
    time::Duration,
};
fn run() -> io::Result<()> {
    let tag = peek_proto::suffix();
    let (pipe, _) = peek_proto::names(&tag).map_err(io::Error::other)?;
    let mut cmd = Command::new(std::env::current_exe()?.with_file_name("peek-daemon.exe"));
    if !tag.is_empty() {
        cmd.args(["--sandbox-pipe", &tag]);
    }
    let Some(path) = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .find(|p| p.is_absolute() && p.is_file())
    else {
        cmd.spawn()?;
        return Ok(());
    };
    let msg = format!("QuickLook.App.PipeMessages.Switch|{}", path.display());
    if peek_proto::parse(&msg).is_none() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut launched = false;
    for _ in 0..100 {
        match OpenOptions::new().write(true).open(&pipe) {
            Ok(mut p) => return writeln!(p, "{msg}"),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if !launched {
                    cmd.spawn()?;
                    launched = true
                }
            }
            Err(e) if e.raw_os_error() == Some(231) => {}
            Err(e) => return Err(e),
        }
        std::thread::sleep(Duration::from_millis(30))
    }
    Err(io::ErrorKind::TimedOut.into())
}
fn main() {
    if run().is_err() {
        std::process::exit(1)
    }
}
