use anyhow::{bail, Context, Result};
use bot_core::{truncate_utf8_bytes, ShellOutput};
use std::{
    io::Read,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const MAX_STDOUT_BYTES: usize = 24_000;
const MAX_STDERR_BYTES: usize = 8_000;

/// 跨平台受控子进程执行器：双线程并发排空管道防 Windows 匿名管道死锁 + 超时强杀 + UTF-8 字符边界安全截断。
pub(crate) fn exec_command_with_timeout(
    mut cmd: Command,
    timeout_secs: u64,
    label: &str,
) -> Result<ShellOutput> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().with_context(|| format!("启动 {label} 失败"))?;
    let out_pipe = child.stdout.take();
    let err_pipe = child.stderr.take();

    let out_handle = thread::spawn(move || read_bounded(out_pipe, MAX_STDOUT_BYTES + 64));
    let err_handle = thread::spawn(move || read_bounded(err_pipe, MAX_STDERR_BYTES + 64));

    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    let status = loop {
        if let Some(st) = child.try_wait()? {
            break st;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            let _ = out_handle.join();
            let _ = err_handle.join();
            bail!("{label} 命令执行超过 {timeout_secs}s 超时并已终止");
        }
        thread::sleep(Duration::from_millis(25));
    };

    let (raw_out, out_dropped) = out_handle.join().unwrap_or_default();
    let (raw_err, err_dropped) = err_handle.join().unwrap_or_default();
    let out_lossy = String::from_utf8_lossy(&raw_out);
    let err_lossy = String::from_utf8_lossy(&raw_err);
    let (stdout, out_cut) = truncate_utf8_bytes(&out_lossy, MAX_STDOUT_BYTES);
    let (stderr, err_cut) = truncate_utf8_bytes(&err_lossy, MAX_STDERR_BYTES);

    Ok(ShellOutput {
        exit_code: status.code().unwrap_or(-1),
        stdout: stdout.to_string(),
        stderr: stderr.to_string(),
        truncated: out_dropped || err_dropped || out_cut || err_cut,
    })
}

fn read_bounded<R: Read>(pipe: Option<R>, cap: usize) -> (Vec<u8>, bool) {
    let Some(mut reader) = pipe else {
        return (Vec::new(), false);
    };
    let mut stored = Vec::new();
    let mut dropped = false;
    let mut chunk = [0u8; 4096];
    while let Ok(n) = reader.read(&mut chunk) {
        if n == 0 {
            break;
        }
        if stored.len() < cap {
            let take = (cap - stored.len()).min(n);
            stored.extend_from_slice(&chunk[..take]);
            if take < n {
                dropped = true;
            }
        } else {
            dropped = true;
        }
    }
    (stored, dropped)
}
