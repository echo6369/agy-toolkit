use super::*;
use serde_json::json;
use std::process::{Command, Stdio};

pub(super) struct TempDir(PathBuf);

impl TempDir {
    pub(super) fn new() -> Self {
        let path = std::env::temp_dir().join(format!("agy-toolkit-codex-test-{}", Uuid::new_v4()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    pub(super) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn availability_checks_for_a_plugin_entrypoint_or_config_file() {
    let dir = TempDir::new();
    let plugin = dir.path().join("plugin");
    let state = dir.path().join("state");
    let script = plugin.join("dist/mcp-server.js");
    let config = state.join("config.json");
    let detect = || codex_review_available(|| Ok(plugin.clone()), || Ok(state.clone()));

    assert!(!detect());
    fs::create_dir_all(&script).unwrap();
    fs::create_dir_all(&config).unwrap();
    assert!(!detect());

    fs::remove_dir(&script).unwrap();
    fs::write(&script, "").unwrap();
    assert!(codex_review_available(
        || Ok(plugin.clone()),
        || panic!("plugin file is sufficient"),
    ));

    fs::remove_file(&script).unwrap();
    fs::remove_dir(&config).unwrap();
    fs::write(&config, "").unwrap();
    assert!(detect());
    assert!(codex_review_available(
        || Err(ReviewDiagnostic::new("homeUnavailable")),
        || Ok(state.clone()),
    ));
}

#[test]
fn config_preserves_unknown_keys_and_plugin_compatible_values() {
    let dir = TempDir::new();
    let path = dir.path().join("config.json");
    fs::write(
        &path,
        br#"{
        "defaultModel": "  gpt-6.2-sol  ",
        "waitSeconds": 23.5,
        "maxHistoryEntries": 50.9,
        "defaultPlanEffort": null,
        "ignorePaths": ["  a/**  ", "  "],
        "unmanaged": {"enabled": true},
        "enableHistoryLog": "yes"
    }"#,
    )
    .unwrap();
    let old = snapshot(read_config(&path));
    assert_eq!(old.values["defaultModel"], "gpt-6.2-sol");
    assert_eq!(old.values["waitSeconds"], 23.5);
    assert_eq!(old.values["maxHistoryEntries"], 50.9);
    assert_eq!(old.values["ignorePaths"], json!(["a/**"]));
    assert!(!old.values.contains_key("defaultPlanEffort"));
    assert_eq!(old.diagnostics.len(), 1);
    let patch = json!({ "defaultModel": null, "defaultDiffMode": "native" });
    let saved = write_config(
        dir.path(),
        ConfigChange::Save {
            revision: old.revision.unwrap(),
            changes: patch.as_object().unwrap().clone(),
        },
    )
    .unwrap();
    assert!(saved.config.editable);
    let raw: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(raw["unmanaged"], json!({"enabled": true}));
    assert_eq!(raw["enableHistoryLog"], "yes");
    assert_eq!(raw["defaultDiffMode"], "native");
    assert_eq!(raw["maxHistoryEntries"], 50.9);
    assert!(!raw.as_object().unwrap().contains_key("defaultModel"));
}

#[test]
fn config_removes_legacy_workflow_mode_on_save() {
    let dir = TempDir::new();
    let path = dir.path().join("config.json");
    fs::write(
        &path,
        br#"{"workflowMode":"agy-executes","executionSandbox":"workspace-write","unmanaged":1}"#,
    )
    .unwrap();
    let old = snapshot(read_config(&path));
    assert!(old.editable);
    assert!(old.diagnostics.is_empty());
    assert!(!old.values.contains_key("workflowMode"));

    let saved = write_config(
        dir.path(),
        ConfigChange::Save {
            revision: old.revision.unwrap(),
            changes: JsonObject::from_iter([("executionNetworkAccess".to_owned(), Value::from(true))]),
        },
    )
    .unwrap();
    assert!(saved.config.diagnostics.is_empty());
    assert_eq!(saved.config.values["executionNetworkAccess"], true);

    let raw: JsonObject = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(!raw.contains_key("workflowMode"));
    assert_eq!(raw["unmanaged"], 1);
}

#[test]
fn config_validates_execution_sandbox_values() {
    let dir = TempDir::new();
    let path = dir.path().join("config.json");
    fs::write(&path, br#"{"executionSandbox":"invalid-mode"}"#).unwrap();
    let bad = snapshot(read_config(&path));
    assert!(!bad.values.contains_key("executionSandbox"));
    assert_eq!(bad.diagnostics.len(), 1);
    assert_eq!(bad.diagnostics[0].code, "invalidSetting");

    let patch = json!({ "executionSandbox": "danger-full-access" });
    let saved = write_config(
        dir.path(),
        ConfigChange::Save {
            revision: bad.revision.unwrap(),
            changes: patch.as_object().unwrap().clone(),
        },
    )
    .unwrap();
    assert_eq!(saved.config.values["executionSandbox"], "danger-full-access");
    assert!(saved.config.diagnostics.is_empty());
}

#[test]
fn invalid_api_url_can_be_cleared_with_its_saved_credential() {
    let dir = TempDir::new();
    let path = dir.path().join("config.json");
    let raw = json!({
        "apiBaseUrl": "http://remote.example/v1",
        "apiCredential": "old-ciphertext",
        "unmanaged": {"enabled": true},
    });
    fs::write(&path, serde_json::to_vec(&raw).unwrap()).unwrap();

    let before = snapshot(read_config(&path));
    assert!(before.editable);
    assert!(!before.can_reset);
    assert!(!before.values.contains_key("apiBaseUrl"));
    assert!(!before.values.contains_key("apiCredential"));
    assert_eq!(before.diagnostics.len(), 1);
    assert_eq!(before.diagnostics[0].code, "invalidSetting");
    assert_eq!(before.diagnostics[0].detail.as_deref(), Some("apiBaseUrl"));

    let changes = json!({"apiBaseUrl": null, "defaultModel": "gpt-test"});
    let saved = write_config(
        dir.path(),
        ConfigChange::Save {
            revision: before.revision.unwrap(),
            changes: changes.as_object().unwrap().clone(),
        },
    )
    .unwrap();
    assert!(saved.config.diagnostics.is_empty());
    assert!(!saved.config.values.contains_key("apiBaseUrl"));
    let persisted: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(
        persisted,
        json!({"defaultModel": "gpt-test", "unmanaged": {"enabled": true}}),
    );
}

#[test]
fn config_validates_execution_network_access_values() {
    let dir = TempDir::new();
    let path = dir.path().join("config.json");
    let key = "executionNetworkAccess";
    fs::write(&path, br#"{"executionNetworkAccess":"true"}"#).unwrap();
    let bad = snapshot(read_config(&path));
    assert!(!bad.values.contains_key(key));
    assert_eq!(bad.diagnostics.len(), 1);
    assert_eq!(bad.diagnostics[0].code, "invalidSetting");
    assert_eq!(bad.diagnostics[0].detail.as_deref(), Some(key));

    let mut revision = bad.revision.unwrap();
    for invalid in [json!("true"), json!(1), json!([]), json!({})] {
        let result = write_config(
            dir.path(),
            ConfigChange::Save {
                revision: revision.clone(),
                changes: JsonObject::from_iter([(key.to_owned(), invalid)]),
            },
        );
        let diagnostic = result.err().unwrap();
        assert_eq!(diagnostic.code, "invalidSetting");
        assert_eq!(diagnostic.detail.as_deref(), Some(key));
    }

    for value in [true, false] {
        let saved = write_config(
            dir.path(),
            ConfigChange::Save {
                revision,
                changes: JsonObject::from_iter([(key.to_owned(), Value::from(value))]),
            },
        )
        .unwrap();
        assert_eq!(saved.config.values[key], value);
        assert!(saved.config.diagnostics.is_empty());
        revision = saved.config.revision.unwrap();
    }

    let cleared = write_config(
        dir.path(),
        ConfigChange::Save {
            revision,
            changes: JsonObject::from_iter([(key.to_owned(), Value::Null)]),
        },
    )
    .unwrap();
    assert!(!cleared.config.values.contains_key(key));
    let raw: JsonObject = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(!raw.contains_key(key));
}

#[test]
fn config_refuses_bad_json_and_backs_up_exact_bytes_on_reset() {
    for bytes in [&b"\xef\xbb\xbf{}"[..], b"{", b"[]"] {
        let dir = TempDir::new();
        let path = dir.path().join("config.json");
        fs::write(&path, bytes).unwrap();
        let old = snapshot(read_config(&path));
        assert!(!old.editable);
        assert!(old.can_reset);
        let revision = old.revision.unwrap();
        let invalid = write_config(
            dir.path(),
            ConfigChange::Save {
                revision: revision.clone(),
                changes: JsonObject::new(),
            },
        );
        assert!(invalid.is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        let reset = write_config(dir.path(), ConfigChange::Reset { revision }).unwrap();
        assert_eq!(fs::read(reset.backup_path.unwrap()).unwrap(), bytes);
        assert_eq!(fs::read(&path).unwrap(), b"{}\n");
    }
}

#[test]
fn config_rejects_stale_revision_after_external_edit() {
    let dir = TempDir::new();
    let path = dir.path().join("config.json");
    let old = snapshot(read_config(&path)).revision.unwrap();
    fs::write(&path, br#"{"defaultModel":"external"}"#).unwrap();
    let result = write_config(
        dir.path(),
        ConfigChange::Save {
            revision: old,
            changes: JsonObject::new(),
        },
    );
    assert_eq!(result.err().unwrap().code, "configConflict");
    assert_eq!(fs::read(&path).unwrap(), br#"{"defaultModel":"external"}"#);
}

#[test]
fn config_writer_process() {
    let Some(path) = std::env::var_os("AGY_TOOLKIT_TEST_CONFIG_WRITER") else {
        return;
    };
    let dir = PathBuf::from(path);
    let writer = std::env::var("AGY_TOOLKIT_TEST_WRITER_NAME").unwrap();
    let result = write_config(
        &dir,
        ConfigChange::Save {
            revision: "missing".into(),
            changes: JsonObject::from_iter([(
                "defaultModel".to_owned(),
                Value::from(writer.clone()),
            )]),
        },
    );
    let state = match result {
        Ok(_) => "saved",
        Err(err) => err.code,
    };
    fs::write(dir.join(writer), state).unwrap();
}

#[test]
fn config_serializes_independent_toolkit_instances() {
    let dir = TempDir::new();
    let executable = std::env::current_exe().unwrap();
    let spawn = |writer| {
        Command::new(&executable)
            .args(["--exact", "codex_review::tests::config_writer_process"])
            .env("AGY_TOOLKIT_TEST_CONFIG_WRITER", dir.path())
            .env("AGY_TOOLKIT_TEST_WRITER_NAME", writer)
            .stdout(Stdio::null())
            .spawn()
            .unwrap()
    };
    let mut first = spawn("first");
    let mut second = spawn("second");
    assert!(first.wait().unwrap().success());
    assert!(second.wait().unwrap().success());
    let first = fs::read_to_string(dir.path().join("first")).unwrap();
    let second = fs::read_to_string(dir.path().join("second")).unwrap();
    let mut outcomes = [first.as_str(), second.as_str()];
    outcomes.sort_unstable();
    assert_eq!(outcomes, ["configConflict", "saved"]);
}

fn row(id: &str, cwd: &str, status: &str, verdict: Option<&str>) -> String {
    json!({
        "timestamp": "2026-11-27T15:43:22.648Z",
        "jobId": id, "cwd": cwd, "status": status, "verdict": verdict,
        "model": null, "error": null, "summary": null
    })
    .to_string()
}

#[test]
fn history_filters_use_classification_and_ignore_unterminated_tail() {
    let dir = TempDir::new();
    let path = dir.path().join("history.jsonl");
    let cwd = "project";
    let mut file = File::create(&path).unwrap();
    writeln!(
        file,
        "{}",
        row("approve", cwd, "completed", Some("APPROVE"))
    )
    .unwrap();
    writeln!(file, "{}", row("failed", cwd, "failed", None)).unwrap();
    writeln!(file, "{}", row("cancelled", cwd, "cancelled", None)).unwrap();
    writeln!(file, "{}", row("other", "project2", "completed", None)).unwrap();
    writeln!(file, "invalid").unwrap();
    writeln!(file, "{}", "x".repeat(HISTORY_LINE_LIMIT + 1)).unwrap();
    write!(file, "{}", row("partial", cwd, "completed", Some("BLOCK"))).unwrap();
    drop(file);
    let result = scan_history(&path, Some(&project_key(cwd)), Some(Category::Failed)).unwrap();
    assert_eq!(result.total, 3);
    assert_eq!(result.counts[&Category::Failed], 1);
    assert_eq!(result.counts[&Category::Cancelled], 1);
    assert_eq!(result.invalid_lines, 2);
    assert_eq!(result.projects.len(), 2);
    assert_eq!(result.entries[0].entry.job_id, "failed");
    assert_eq!(result.matches, 1);
}

#[test]
fn history_limits_returned_entries_and_projects() {
    let dir = TempDir::new();
    let path = dir.path().join("history.jsonl");
    let mut file = File::create(&path).unwrap();
    for idx in 0..=HISTORY_PROJECT_LIMIT {
        let name = format!("project{idx}");
        writeln!(file, "{}", row(&name, &name, "completed", None)).unwrap();
    }
    drop(file);
    let result = scan_history(&path, None, None).unwrap();
    assert_eq!(result.matches, HISTORY_PROJECT_LIMIT + 1);
    assert_eq!(result.entries.len(), HISTORY_ENTRY_LIMIT);
    assert_eq!(
        result.entries[0].entry.job_id,
        format!("project{HISTORY_PROJECT_LIMIT}")
    );
    assert!(result.projects_truncated);
    assert_eq!(result.projects.len(), HISTORY_PROJECT_LIMIT);
}

#[test]
fn history_scans_only_the_bounded_tail_and_skips_its_partial_first_line() {
    let dir = TempDir::new();
    let path = dir.path().join("history.jsonl");
    let mut file = File::create(&path).unwrap();
    let oversized_prefix = HISTORY_SCAN_LIMIT + 16;
    file.set_len(oversized_prefix).unwrap();
    file.seek(SeekFrom::Start(oversized_prefix)).unwrap();
    writeln!(file, "\n{}", row("recent", "project", "completed", None)).unwrap();
    drop(file);
    let result = scan_history(&path, None, None).unwrap();
    assert!(result.truncated);
    assert_eq!(result.invalid_lines, 0);
    assert_eq!(result.total, 1);
    assert_eq!(result.entries[0].entry.job_id, "recent");
}

#[cfg(windows)]
#[test]
fn windows_project_keys_normalize_drive_and_unc_paths() {
    assert_eq!(
        project_key(r"D:\Work\code\..\Repo\"),
        project_key("d:/work/repo")
    );
    assert_eq!(
        project_key(r"\\?\UNC\SERVER\Share\project\..\repo"),
        project_key(r"\\server\share\repo"),
    );
    assert_eq!(
        project_key(r"\\?\D:\Work\Repo"),
        project_key("d:/work/repo/")
    );
}

#[cfg(windows)]
#[test]
fn provider_credentials_stay_private_and_bound_to_the_saved_url() {
    let dir = TempDir::new();
    let url = "https://example.test/v1";
    let patch = json!({"apiBaseUrl": format!("{url}/"), "apiKey":"fixture-secret", "defaultExecutionEffort":"high"});
    let saved = write_config(dir.path(), ConfigChange::Save {revision: "missing".into(), changes: patch.as_object().unwrap().clone()}).unwrap();
    assert_eq!(saved.config.values["apiBaseUrl"], url);
    assert_eq!(saved.config.values["defaultExecutionEffort"], "high");
    assert!(!saved.config.values.contains_key("apiCredential"));
    let raw = fs::read_to_string(dir.path().join("config.json")).unwrap();
    assert!(!raw.contains("fixture-secret"));
    let changes = json!({"apiBaseUrl":"https://another.example/v1"});
    assert!(write_config(dir.path(), ConfigChange::Save {revision:saved.config.revision.clone().unwrap(),changes:changes.as_object().unwrap().clone()}).is_err());
    let reset = json!({"apiBaseUrl":null});
    write_config(dir.path(), ConfigChange::Save {revision:saved.config.revision.unwrap(),changes:reset.as_object().unwrap().clone()}).unwrap();
    assert!(!fs::read_to_string(dir.path().join("config.json")).unwrap().contains("apiCredential"));
}

#[test]
fn config_validates_reuse_thread_and_ephemeral_threads_values() {
    let dir = TempDir::new();
    let saved = write_config(
        dir.path(),
        ConfigChange::Save {
            revision: "missing".into(),
            changes: json!({"reuseThread": false, "ephemeralThreads": true})
                .as_object()
                .unwrap()
                .clone(),
        },
    )
    .unwrap();
    assert_eq!(saved.config.values["reuseThread"], false);
    assert_eq!(saved.config.values["ephemeralThreads"], true);

    let rev = saved.config.revision.unwrap();
    let bad = write_config(
        dir.path(),
        ConfigChange::Save {
            revision: rev.clone(),
            changes: json!({"reuseThread": "yes"}).as_object().unwrap().clone(),
        },
    );
    assert!(bad.is_err());

    let cleared = write_config(
        dir.path(),
        ConfigChange::Save {
            revision: rev,
            changes: json!({"reuseThread": null, "ephemeralThreads": null})
                .as_object()
                .unwrap()
                .clone(),
        },
    )
    .unwrap();
    assert!(!cleared.config.values.contains_key("reuseThread"));
    assert!(!cleared.config.values.contains_key("ephemeralThreads"));
}

#[test]
fn history_includes_running_active_executions_and_deduplicates_completed() {
    let dir = TempDir::new();
    let history = dir.path().join("history.jsonl");
    let active_dir = dir.path().join("active-executions");
    fs::create_dir(&active_dir).unwrap();

    fs::write(
        &history,
        concat!(
            "{\"timestamp\":\"2026-12-18T02:00:00Z\",\"jobId\":\"exec_done\",\"cwd\":\"D:\\\\repo-a\",\"status\":\"completed\",\"kind\":\"execution\"}\n"
        ),
    )
    .unwrap();

    // 1. 仍在运行的任务（使用当前测试进程 PID 保证存活）
    let alive_pid = std::process::id();
    fs::write(
        active_dir.join("exec_live.json"),
        json!({
            "jobId": "exec_live",
            "cwd": "D:\\repo-b",
            "status": "running",
            "finishedAt": null,
            "pid": alive_pid
        })
        .to_string(),
    )
    .unwrap();
    // 2. 已写入 history.jsonl 的同 jobId 应自动去重
    fs::write(
        active_dir.join("exec_done.json"),
        json!({
            "jobId": "exec_done",
            "cwd": "D:\\repo-a",
            "status": "running",
            "finishedAt": null,
            "pid": alive_pid
        })
        .to_string(),
    )
    .unwrap();
    // 3. 进程不存在的僵尸文件（PID 0）应忽略
    fs::write(
        active_dir.join("exec_stale.json"),
        json!({
            "jobId": "exec_stale",
            "cwd": "D:\\repo-c",
            "status": "running",
            "finishedAt": null,
            "pid": 0
        })
        .to_string(),
    )
    .unwrap();

    let snap = scan_history(&history, None, None).unwrap();
    assert_eq!(snap.total, 2);
    assert_eq!(snap.counts.get(&Category::Running), Some(&1));
    assert_eq!(snap.counts.get(&Category::Executed), Some(&1));
    assert_eq!(snap.entries.len(), 2);
    assert_eq!(snap.entries[0].category, Category::Running);
    assert_eq!(snap.entries[0].entry.job_id, "exec_live");
    assert_eq!(snap.entries[1].category, Category::Executed);
    assert_eq!(snap.entries[1].entry.job_id, "exec_done");
}
