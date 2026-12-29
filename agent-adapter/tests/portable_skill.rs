use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch_dir(label: &str) -> Scratch {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "localexception-{label}-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    Scratch(dir)
}

fn empty_profile_command(cwd: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_localexception-agent-adapter"));
    cmd.current_dir(cwd).env_clear();
    // Windows Winsock/DLL loading requires SYSTEMROOT; keep all secrets, PATH, and provider keys cleared.
    #[cfg(windows)]
    if let Some(root) = std::env::var_os("SYSTEMROOT") {
        cmd.env("SYSTEMROOT", root);
    }
    cmd
}

async fn send_recv(
    stdin: &mut tokio::process::ChildStdin,
    stdout: &mut tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
    payload: Value,
) -> Value {
    let line = format!("{}\n", serde_json::to_string(&payload).unwrap());
    stdin.write_all(line.as_bytes()).await.unwrap();
    stdin.flush().await.unwrap();
    let reply = tokio::time::timeout(std::time::Duration::from_secs(10), stdout.next_line())
        .await
        .expect("adapter timed out replying to JSON-RPC request")
        .unwrap()
        .expect("adapter closed stdout unexpectedly");
    serde_json::from_str::<Value>(&reply).unwrap()
}

fn parse_skill_frontmatter(raw: &str) -> (String, String, &str) {
    let normalized = raw.replace("\r\n", "\n");
    assert!(
        normalized.starts_with("---\n"),
        "SKILL.md must begin with YAML frontmatter delimiter"
    );
    let rest = &normalized[4..];
    let end = rest
        .find("\n---\n")
        .expect("SKILL.md must close YAML frontmatter with ---");
    let header = &rest[..end];
    let mut name = None;
    let mut description = None;
    for line in header.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (key, value) = trimmed
            .split_once(':')
            .unwrap_or_else(|| panic!("invalid frontmatter line: {trimmed}"));
        let value = value
            .trim()
            .trim_matches('"')
            .trim_matches('\'')
            .to_string();
        match key.trim() {
            "name" => name = Some(value),
            "description" => description = Some(value),
            other => panic!("unexpected frontmatter field: {other}"),
        }
    }
    (
        name.expect("frontmatter must include name"),
        description.expect("frontmatter must include description"),
        raw,
    )
}

#[test]
fn portable_skill_card_has_valid_frontmatter_and_local_remote_boundaries() {
    let skill_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/skills/localexception/SKILL.md");
    let raw = std::fs::read_to_string(&skill_path)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", skill_path.display()));
    let (name, description, body) = parse_skill_frontmatter(&raw);

    assert_eq!(name, "localexception");
    assert!(
        name.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
        "skill name must be a valid Agent Skills slug: {name}"
    );
    assert!(
        !description.is_empty() && description.len() <= 1024,
        "skill description must be 1..=1024 chars"
    );

    // Explicit local $0 behavior, release/binary identity, JSON/exit semantics, and paid consent boundary.
    assert!(body.contains("localexception-agent-adapter"));
    assert!(body.contains("Record the release tag or commit separately"));
    assert!(body.contains("Local rules require no paid model or cloud account"));
    assert!(body.contains("JSON-RPC error or isError is true"));
    assert!(body.contains("successful process exit alone does not confirm an action"));
    assert!(body
        .contains("Never switch to a remote host or provider to recover a failed local session"));
    assert!(body.contains("Neither a configured key nor a spending cap grants permission"));
}

#[tokio::test]
async fn portable_skill_empty_profile_observes_locally_and_fails_closed_when_missing() {
    let scratch = scratch_dir("portable-skill");

    // 1. Version discovery from an empty host profile prints a concrete build identifier with zero secrets.
    let version = empty_profile_command(&scratch.0)
        .arg("--version")
        .output()
        .await
        .unwrap();
    assert!(
        version.status.success(),
        "adapter --version failed: {}",
        String::from_utf8_lossy(&version.stderr)
    );
    let version_stdout = String::from_utf8_lossy(&version.stdout);
    assert!(
        version_stdout.contains("localexception-agent-adapter"),
        "expected executable identifier in --version output, got: {version_stdout}"
    );

    // 2. Live local loopback session in an empty profile (no keys, no paid provider, empty PATH).
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(localexception_server::run::run_server(
        localexception_server::run::ServerOptions {
            bind: "127.0.0.1:0".into(),
            bots: 1,
            status_every_s: 0,
            ..Default::default()
        },
        async {
            let _ = stop_rx.await;
        },
        Some(ready_tx),
    ));
    let url = format!("ws://{}", ready_rx.await.unwrap());

    let mut child = empty_profile_command(&scratch.0)
        .args(["mcp", "--server", &url, "--name", "EmptyProfile"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap()).lines();

    let init = send_recv(
        &mut stdin,
        &mut stdout,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {"protocolVersion": "2025-11-25"}
        }),
    )
    .await;
    assert_eq!(init["result"]["protocolVersion"], "2025-11-25");

    let tools = send_recv(
        &mut stdin,
        &mut stdout,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}}),
    )
    .await;
    let tool_names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    for expected in [
        "observe",
        "act",
        "intent",
        "speak",
        "get_events",
        "join",
        "leave",
        "round_state",
    ] {
        assert!(
            tool_names.contains(&expected),
            "tools/list missing documented tool {expected}: {tool_names:?}"
        );
    }

    // Observe until the empty-profile agent is seated (or returns a valid local observation).
    let mut saw_observation = false;
    for attempt in 0..20 {
        let obs = send_recv(
            &mut stdin,
            &mut stdout,
            json!({
                "jsonrpc": "2.0",
                "id": 10 + attempt,
                "method": "tools/call",
                "params": {"name": "observe", "arguments": {"detail": "brief"}}
            }),
        )
        .await;
        assert_ne!(obs["result"]["isError"], json!(true), "{obs}");
        let text = obs["result"]["content"][0]["text"].as_str().unwrap_or("");
        if text.contains("SELF ") && !text.contains("SELF connecting") {
            saw_observation = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(
        saw_observation,
        "empty-profile adapter never observed a seated local fighter"
    );

    let leave = send_recv(
        &mut stdin,
        &mut stdout,
        json!({
            "jsonrpc": "2.0",
            "id": 99,
            "method": "tools/call",
            "params": {"name": "leave", "arguments": {}}
        }),
    )
    .await;
    assert_ne!(leave["result"]["isError"], json!(true), "{leave}");
    drop(stdin);
    let status = tokio::time::timeout(std::time::Duration::from_secs(5), child.wait())
        .await
        .expect("adapter did not exit after EOF")
        .unwrap();
    assert!(
        status.success(),
        "expected clean adapter exit, got {status}"
    );

    stop_tx.send(()).unwrap();
    server.await.unwrap().unwrap();

    // 3. Negative control: missing local server executable in an empty profile fails closed
    // without auto-install, remote connection, or false-success stdout.
    let missing_bin = scratch.0.join("missing-localexception-server");
    let failed_local = empty_profile_command(&scratch.0)
        .env("LOCALEXCEPTION_SERVER_BIN", &missing_bin)
        .args(["mcp", "--local", "--name", "EmptyProfile"])
        .output()
        .await
        .unwrap();
    assert!(
        !failed_local.status.success(),
        "expected non-zero exit when LOCALEXCEPTION_SERVER_BIN is missing"
    );
    assert!(
        failed_local.stdout.is_empty(),
        "expected empty stdout on startup failure, got: {}",
        String::from_utf8_lossy(&failed_local.stdout)
    );
    let failed_stderr = String::from_utf8_lossy(&failed_local.stderr);
    assert!(
        failed_stderr.contains("LOCALEXCEPTION_SERVER_BIN is not a file"),
        "expected explicit missing-binary reason on stderr, got: {failed_stderr}"
    );

    // 4. Negative control: unreachable explicit local host fails closed without remote fallback.
    let closed_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let closed_addr = closed_listener.local_addr().unwrap();
    drop(closed_listener);
    let failed_connect = empty_profile_command(&scratch.0)
        .args([
            "mcp",
            "--server",
            &format!("ws://{closed_addr}"),
            "--name",
            "EmptyProfile",
        ])
        .output()
        .await
        .unwrap();
    assert!(
        !failed_connect.status.success(),
        "expected non-zero exit when explicit local host is unreachable"
    );
    assert!(
        failed_connect.stdout.is_empty(),
        "expected empty stdout on connection failure, got: {}",
        String::from_utf8_lossy(&failed_connect.stdout)
    );
    assert!(
        !failed_connect.stderr.is_empty(),
        "expected clear diagnostic on stderr when local host is unreachable"
    );
}
