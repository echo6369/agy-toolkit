use super::{HealthReport, ReviewDiagnostic, ReviewResult};
use serde_json::Value;
use std::fs::File;
use std::io::{self, Read, Write};
use std::mem::{size_of, size_of_val};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    SetHandleInformation, HANDLE, HANDLE_FLAGS, HANDLE_FLAG_INHERIT, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::Security::SECURITY_ATTRIBUTES;
use windows::Win32::System::JobObjects::{
    CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::Threading::{
    CreateProcessW, DeleteProcThreadAttributeList, GetExitCodeProcess,
    InitializeProcThreadAttributeList, UpdateProcThreadAttribute, WaitForSingleObject,
    CREATE_NO_WINDOW, EXTENDED_STARTUPINFO_PRESENT, LPPROC_THREAD_ATTRIBUTE_LIST,
    PROCESS_INFORMATION, PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_JOB_LIST,
    STARTF_USESTDHANDLES, STARTUPINFOEXW,
};

const DEADLINE: Duration = Duration::from_secs(50);
const OUTPUT_LIMIT: usize = 1024 * 1024;
const REQUEST: &str = concat!(
    "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-03-26\",",
    "\"clientInfo\":{\"name\":\"agy-toolkit\",\"version\":\"1.0\"},\"capabilities\":{}}}\n",
    "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"codex_health\",\"arguments\":{}}}\n",
);

fn node_exe() -> ReviewResult<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .filter(|path| path.is_absolute())
        .map(|path| path.join("node.exe"))
        .find(|path| path.is_file())
        .ok_or_else(|| ReviewDiagnostic::new("nodeMissing"))
}

fn raw(handle: &OwnedHandle) -> HANDLE {
    HANDLE(handle.as_raw_handle())
}

fn pipe(parent_reads: bool) -> windows::core::Result<(OwnedHandle, OwnedHandle)> {
    let attrs = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        bInheritHandle: true.into(),
        ..Default::default()
    };
    let mut reader = HANDLE::default();
    let mut writer = HANDLE::default();
    // Both handles must be valid after CreatePipe succeeds.
    unsafe {
        CreatePipe(&mut reader, &mut writer, Some(&attrs), 0)?;
        let reader = OwnedHandle::from_raw_handle(reader.0);
        let writer = OwnedHandle::from_raw_handle(writer.0);
        let (parent, child) = if parent_reads {
            (reader, writer)
        } else {
            (writer, reader)
        };
        SetHandleInformation(raw(&parent), HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0))?;
        Ok((parent, child))
    }
}

struct StartupAttributes {
    list: LPPROC_THREAD_ATTRIBUTE_LIST,
    _buffer: Vec<usize>,
}

impl StartupAttributes {
    fn new() -> windows::core::Result<Self> {
        let mut size = 0;
        // The first call reports the required size. The list owns no handles.
        unsafe {
            let result = InitializeProcThreadAttributeList(
                LPPROC_THREAD_ATTRIBUTE_LIST::default(),
                2,
                0,
                &mut size,
            );
            if size == 0 {
                result?;
            }
            let mut buffer = vec![0; size.div_ceil(size_of::<usize>())];
            let list = LPPROC_THREAD_ATTRIBUTE_LIST(buffer.as_mut_ptr().cast());
            InitializeProcThreadAttributeList(list, 2, 0, &mut size)?;
            Ok(Self {
                list,
                _buffer: buffer,
            })
        }
    }

    // The caller keeps the supplied slice alive through CreateProcessW.
    fn set_handles(&self, key: u32, handles: &[HANDLE]) -> windows::core::Result<()> {
        unsafe {
            UpdateProcThreadAttribute(
                self.list,
                0,
                key as usize,
                Some(handles.as_ptr().cast()),
                size_of_val(handles),
                None,
                None,
            )
        }
    }
}

impl Drop for StartupAttributes {
    fn drop(&mut self) {
        unsafe { DeleteProcThreadAttributeList(self.list) };
    }
}

struct Probe {
    job: OwnedHandle,
    process: OwnedHandle,
    stdin: File,
    stdout: File,
    stderr: File,
}

fn create_job() -> windows::core::Result<OwnedHandle> {
    unsafe {
        let job = OwnedHandle::from_raw_handle(CreateJobObjectW(None, PCWSTR::null())?.0);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            raw(&job),
            JobObjectExtendedLimitInformation,
            (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            size_of_val(&limits) as u32,
        )?;
        Ok(job)
    }
}

fn spawn(node: &Path, script: &Path) -> windows::core::Result<Probe> {
    let mut arguments = Vec::new();
    for path in [node, script] {
        arguments.push(b'"' as u16);
        arguments.extend(path.as_os_str().encode_wide());
        arguments.extend([b'"' as u16, b' ' as u16]);
    }
    *arguments.last_mut().unwrap() = 0;
    let application: Vec<_> = node.as_os_str().encode_wide().chain([0]).collect();
    let (stdin, child_stdin) = pipe(false)?;
    let (stdout, child_stdout) = pipe(true)?;
    let (stderr, child_stderr) = pipe(true)?;
    let child_handles = [raw(&child_stdin), raw(&child_stdout), raw(&child_stderr)];
    let job = create_job()?;
    let jobs = [raw(&job)];
    let attributes = StartupAttributes::new()?;
    attributes.set_handles(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &child_handles)?;
    attributes.set_handles(PROC_THREAD_ATTRIBUTE_JOB_LIST, &jobs)?;
    // Assign the process to the job at creation, before Node can start a descendant.
    unsafe {
        let mut startup = STARTUPINFOEXW::default();
        startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        startup.StartupInfo.hStdInput = child_handles[0];
        startup.StartupInfo.hStdOutput = child_handles[1];
        startup.StartupInfo.hStdError = child_handles[2];
        startup.lpAttributeList = attributes.list;
        let mut process = PROCESS_INFORMATION::default();
        CreateProcessW(
            PCWSTR(application.as_ptr()),
            PWSTR(arguments.as_mut_ptr()),
            None,
            None,
            true,
            CREATE_NO_WINDOW | EXTENDED_STARTUPINFO_PRESENT,
            None,
            PCWSTR::null(),
            &startup.StartupInfo,
            &mut process,
        )?;
        let _main_thread = OwnedHandle::from_raw_handle(process.hThread.0);
        Ok(Probe {
            job,
            process: OwnedHandle::from_raw_handle(process.hProcess.0),
            stdin: stdin.into(),
            stdout: stdout.into(),
            stderr: stderr.into(),
        })
    }
}

fn drain(mut stream: impl Read) -> io::Result<Vec<u8>> {
    let mut output = Vec::new();
    let mut chunk = [0; 8192];
    loop {
        let read = stream.read(&mut chunk)?;
        if read == 0 {
            return Ok(output);
        }
        output.extend_from_slice(&chunk[..read.min(OUTPUT_LIMIT - output.len())]);
    }
}

fn worker<T: Send + 'static>(
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> ReviewResult<Receiver<io::Result<T>>> {
    let (sender, receiver) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .spawn(move || {
            let _ = sender.send(work());
        })
        .map_err(|err| ReviewDiagnostic::detail("healthIo", err))?;
    Ok(receiver)
}

fn receive<T>(receiver: Receiver<io::Result<T>>, deadline: Instant) -> ReviewResult<T> {
    match receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        Ok(result) => result.map_err(|err| ReviewDiagnostic::detail("healthIo", err)),
        Err(mpsc::RecvTimeoutError::Timeout) => Err(ReviewDiagnostic::new("healthTimeout")),
        Err(err) => Err(ReviewDiagnostic::detail("healthIo", err)),
    }
}

fn run_probe(
    node: &Path,
    script: &Path,
    budget: Duration,
) -> ReviewResult<(u32, Vec<u8>, Vec<u8>)> {
    let deadline = Instant::now() + budget;
    let Probe {
        job,
        process,
        mut stdin,
        stdout,
        stderr,
    } = spawn(node, script).map_err(|err| ReviewDiagnostic::detail("healthStart", err))?;
    let output = worker(move || drain(stdout))?;
    let errors = worker(move || drain(stderr))?;
    let request = worker(move || stdin.write_all(REQUEST.as_bytes()))?;
    receive(request, deadline)?;
    let left = deadline.saturating_duration_since(Instant::now());
    let wait_ms = left.as_millis().min(u32::MAX as u128 - 1) as u32;
    match unsafe { WaitForSingleObject(raw(&process), wait_ms) } {
        WAIT_OBJECT_0 => {}
        WAIT_TIMEOUT => return Err(ReviewDiagnostic::new("healthTimeout")),
        _ => {
            return Err(ReviewDiagnostic::detail(
                "healthIo",
                io::Error::last_os_error(),
            ))
        }
    }
    let mut exit_code = 0;
    unsafe { GetExitCodeProcess(raw(&process), &mut exit_code) }
        .map_err(|err| ReviewDiagnostic::detail("healthIo", err))?;
    // The parent may have exited with descendants still holding the pipe writers.
    drop(job);
    Ok((
        exit_code,
        receive(output, deadline)?,
        receive(errors, deadline)?,
    ))
}

fn decode_response(stdout: &[u8]) -> Option<ReviewResult<HealthReport>> {
    let reply = stdout.split(|&byte| byte == b'\n').find_map(|line| {
        let data: Value = serde_json::from_slice(line).ok()?;
        (data["id"].as_u64() == Some(2)).then_some(data)
    })?;
    let result = &reply["result"];
    if let Some(content) = result.get("structuredContent") {
        if result["isError"].as_bool() != Some(true) {
            return Some(
                serde_json::from_value(content.clone())
                    .map_err(|err| ReviewDiagnostic::detail("healthResponse", err)),
            );
        }
    }
    let text = reply["error"]["message"]
        .as_str()
        .or_else(|| result["content"][0]["text"].as_str());
    Some(Err(match text {
        Some(text) => {
            ReviewDiagnostic::detail("healthPlugin", text.chars().take(4000).collect::<String>())
        }
        None => ReviewDiagnostic::new("healthResponse"),
    }))
}

pub(super) fn run(script: &Path) -> ReviewResult<HealthReport> {
    if !script.is_file() {
        return Err(ReviewDiagnostic::new("pluginMissing"));
    }
    let node = node_exe()?;
    let (exit, stdout, stderr) = run_probe(&node, script, DEADLINE)?;
    if let Some(result) = decode_response(&stdout) {
        return result;
    }
    let stderr = String::from_utf8_lossy(&stderr);
    let detail = stderr.trim().chars().take(4000).collect::<String>();
    Err(ReviewDiagnostic::detail(
        if exit == 0 {
            "healthResponse"
        } else {
            "healthExit"
        },
        if detail.is_empty() {
            exit.to_string()
        } else {
            detail
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codex_review::tests::TempDir;
    use std::fs;

    #[test]
    fn probe_drains_overflow_and_reads_the_jsonrpc_response() {
        let dir = TempDir::new();
        let script = dir.path().join("probe with spaces.js");
        fs::write(
            &script,
            r#"
            const readline = require('node:readline');
            const lines = [];
            const reader = readline.createInterface({ input: process.stdin });
            reader.on('line', line => lines.push(JSON.parse(line)));
            reader.on('close', () => {
                if (lines.length !== 2 || lines[0].method !== 'initialize' ||
                    lines[1].params.name !== 'codex_health') process.exit(2);
                process.stderr.write(Buffer.alloc(2 * 1024 * 1024, 120));
                console.log(JSON.stringify({
                    jsonrpc: '2.0', id: 2,
                    result: { structuredContent: { ready: true, binary: null,
                        handshakeMs: 12, defaultModel: 'test',
                        models: [{ id: 'test', efforts: ['low'] }],
                        storage: { historyCount: 42 }, notes: [] } },
                }));
            });
        "#,
        )
        .unwrap();
        let (exit, stdout, stderr) =
            run_probe(&node_exe().unwrap(), &script, Duration::from_secs(10)).unwrap();
        assert_eq!(exit, 0);
        assert_eq!(stderr.len(), OUTPUT_LIMIT);
        let report = decode_response(&stdout).unwrap().unwrap();
        assert!(report.ready);
        assert_eq!(report.storage.history_count, 42);
    }

    #[test]
    fn probe_closes_pipes_when_the_parent_exits_before_its_child() {
        let dir = TempDir::new();
        let script = dir.path().join("descendant.js");
        fs::write(
            &script,
            r#"
            process.stdin.resume();
            process.stdin.on('end', () => {
                const child = require('node:child_process').spawn(
                    process.execPath, ['-e', 'setInterval(() => {}, 1000)'],
                    { stdio: ['ignore', 'inherit', 'inherit'], windowsHide: true });
                child.on('spawn', () => {
                    child.unref();
                    console.log('child started');
                });
            });
        "#,
        )
        .unwrap();
        let (exit, stdout, _) =
            run_probe(&node_exe().unwrap(), &script, Duration::from_secs(6)).unwrap();
        assert_eq!(exit, 0);
        assert!(String::from_utf8_lossy(&stdout).contains("child started"));
    }

    #[test]
    fn probe_reports_a_single_timeout() {
        let dir = TempDir::new();
        let script = dir.path().join("timeout.js");
        fs::write(&script, "setInterval(() => {}, 1000);").unwrap();
        let result = run_probe(&node_exe().unwrap(), &script, Duration::from_millis(400));
        assert_eq!(result.unwrap_err().code, "healthTimeout");
    }
}
