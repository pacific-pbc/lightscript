// bench/efficiency/testrunner_affected.lsc in Rust: a large program's
// changed-only test selection (tools/testrunner), the same algorithm with
// the same data structures. Lists are Vecs searched with `contains`, as
// the runner's Lists are; the index is two HashMaps, as its two Maps.
// Paths are &str slices by byte offset, as lsc's are.
use std::collections::HashMap;
use std::fs;
use std::time::Instant;

fn changed_files() -> Vec<String> {
    [
        "clip/cli/parser.lsc",
        "clip/cli/entry/commands.lsc",
        "clip/messages/view/render.lsc",
        "clip/fixtures/cli-text.json",
        "clip/fixtures/provider-messages-text.sse",
        "clip/messages/assets/manifest.json",
        "clip/docs/operator-guide.md",
        "clip/cli/README.md",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

fn median(xs: &mut [u128]) -> u128 {
    xs.sort();
    xs[xs.len() / 2]
}

// ---- graph.lsc

struct SourceIndex {
    files: HashMap<String, String>,
    directories: HashMap<String, Vec<String>>,
}

struct Closure {
    files: Vec<String>,
    #[allow(dead_code)]
    dependencies: Vec<String>,
    #[allow(dead_code)]
    unresolved: Vec<String>,
}

fn directory_of(path: &str) -> &str {
    match path.rfind('/') {
        Some(i) => &path[..i],
        None => ".",
    }
}

fn imports_of(text: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let line = raw.trim();
        if !line.starts_with("import ") {
            continue;
        }
        let rest = line[7..].trim();
        let mut name = rest;
        if let Some(space) = name.find(' ') {
            name = &name[..space];
        }
        if let Some(brace) = name.find(".{") {
            name = &name[..brace];
        }
        if name.is_empty() || name.starts_with("lsc/") || names.iter().any(|n| n == name) {
            continue;
        }
        names.push(name.to_string());
    }
    names
}

fn sorted_names(directory: &str) -> Option<Vec<String>> {
    let entries = fs::read_dir(directory).ok()?;
    let mut names: Vec<String> = Vec::new();
    for entry in entries {
        let entry = entry.ok()?;
        names.push(entry.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    Some(names)
}

fn source_index(base: &str, roots: &[&str]) -> SourceIndex {
    let mut files: HashMap<String, String> = HashMap::new();
    let mut directories: HashMap<String, Vec<String>> = HashMap::new();
    let mut pending: Vec<String> = roots.iter().map(|s| s.to_string()).collect();
    while let Some(directory) = pending.pop() {
        let Some(names) = sorted_names(&format!("{base}/{directory}")) else {
            continue;
        };
        let mut sources: Vec<String> = Vec::new();
        for name in names {
            if name.starts_with('.') {
                continue;
            }
            let path = format!("{directory}/{name}");
            if name.ends_with(".lsc") {
                if let Ok(text) = fs::read_to_string(format!("{base}/{path}")) {
                    files.insert(path.clone(), text);
                    sources.push(path);
                }
                continue;
            }
            if let Ok(info) = fs::metadata(format!("{base}/{path}")) {
                if info.is_dir() {
                    pending.push(path);
                }
            }
        }
        directories.insert(directory, sources);
    }
    SourceIndex { files, directories }
}

fn closure(index: &SourceIndex, entries: &[String], root: &str) -> Closure {
    let mut seen: Vec<String> = Vec::new();
    let mut visited: Vec<String> = Vec::new();
    let mut dependencies: Vec<String> = Vec::new();
    let mut unresolved: Vec<String> = Vec::new();
    let mut pending: Vec<String> = entries.to_vec();
    while let Some(path) = pending.pop() {
        if seen.contains(&path) {
            continue;
        }
        let text = index.files.get(&path).map(|s| s.as_str()).unwrap_or("");
        seen.push(path);
        for name in imports_of(text) {
            let local = format!("{root}/{name}");
            let shared = format!("clip/{name}");
            if !index.directories.contains_key(&local) && !index.directories.contains_key(&shared) {
                if !unresolved.contains(&name) {
                    unresolved.push(name);
                }
                continue;
            }
            for directory in [&local, &shared] {
                let Some(sources) = index.directories.get(directory) else {
                    continue;
                };
                if visited.contains(directory) {
                    continue;
                }
                visited.push(directory.clone());
                if *directory == shared && *directory != local && !index.directories.contains_key(&local) {
                    let head = name.split('/').next().unwrap_or(&name);
                    let dependency = format!("{head}=clip/{head}");
                    if !dependencies.contains(&dependency) {
                        dependencies.push(dependency);
                    }
                }
                for source in sources {
                    pending.push(source.clone());
                }
            }
        }
    }
    seen.sort();
    dependencies.sort();
    unresolved.sort();
    Closure { files: seen, dependencies, unresolved }
}

fn entry_closure(index: &SourceIndex, entry: &str) -> Closure {
    closure(index, &[entry.to_string()], directory_of(entry))
}

fn nested_programs(index: &SourceIndex, text: &str, self_path: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for piece in text.split('"') {
        if piece == self_path || !piece.ends_with(".lsc") || found.iter().any(|f| f == piece) {
            continue;
        }
        if !piece.starts_with("clip/") && !piece.starts_with("tools/") {
            continue;
        }
        if index.files.contains_key(piece) {
            found.push(piece.to_string());
        }
    }
    found
}

// ---- fixtures.lsc

struct FixtureSpec {
    name: &'static str,
    main: &'static str,
    #[allow(dead_code)]
    output: &'static str,
}

struct FixtureArg {
    name: &'static str,
    #[allow(dead_code)]
    prefix: &'static str,
}

fn fixture_specs() -> Vec<FixtureSpec> {
    let s = |name, main, output| FixtureSpec { name, main, output };
    vec![
        s("cli", "clip/main.lsc", "clip"),
        s("remote_server", "clip/remote/main.lsc", "server"),
        s("remote_testing", "clip/test_remote_testing.lsc", "remote-testing"),
        s("profile_review", "clip/profile_review_main.lsc", "profile-review"),
        s("review_handoff", "clip/review_handoff_main.lsc", "review-handoff"),
        s("review", "clip/review_main.lsc", "artifact-review"),
        s("memory", "clip/memory_main.lsc", "clip-memory"),
        s("messages_launcher", "clip/messages_runtime_launcher.lsc", "launcher"),
        s("evals_executor", "clip/evals/executor-fixture/main.lsc", "fixture"),
        s("messages_install", "clip/messages_install.lsc", "note-messages-install"),
        s("deployer", "clip/deployer_main.lsc", "note-deployer"),
        s("deployer_test_seam", "clip/deployer_test_seam_main.lsc", "note-deployer-test-seam"),
        s("hooks", "clip/hooks_main.lsc", "clip_hooks"),
        s("note_watch", "clip/messages_watch_main.lsc", "note_watch"),
        s("note_dd_send", "clip/dd_send_main.lsc", "note_dd_send"),
        s("aws_guard", "clip/aws_guard_main.lsc", "aws_guard"),
        s(
            "aws_guard_detection_readback",
            "clip/aws_guard_detection_readback_main.lsc",
            "aws_guard_detection_readback",
        ),
        s("aws_guard_release", "tools/aws-guard-release.lsc", "aws_guard_release"),
        s("auth_mirror_fake_op", "clip/auth_mirror_fake_op_main.lsc", "auth_mirror_fake_op"),
        s(
            "auth_mirror_fake_security",
            "clip/auth_mirror_fake_security_main.lsc",
            "auth_mirror_fake_security",
        ),
        s("codex_watch", "clip/codex_watch_main.lsc", "codex_app_server_watch"),
        s("voicememos_nudge", "clip/voicememos_nudge_main.lsc", "voicememos_nudge"),
        s("note_backup", "clip/messages_backup_main.lsc", "note_backup"),
        s("note_rotation_harness", "clip/messages_rotation_harness.lsc", "note_rotation_harness"),
        s("note_messages", "clip/messages_main.lsc", "note_messages"),
        s("note_rotation_observer", "clip/messages_rotation_observer.lsc", "note_rotation_observer"),
        s(
            "note_front_logins_serve_probe",
            "clip/front_logins_serve_probe.lsc",
            "note_front_logins_serve_probe",
        ),
        s("note_front_pull_emit", "clip/note_front_pull_emit_main.lsc", "note_front_pull_emit"),
        s("note_front_pull", "clip/note_front_pull_main.lsc", "note_front_pull"),
        s("remote_gate", "tools/remote-gate.lsc", "remote-gate"),
        s("remote_gate_host", "tools/remote-gate-host.lsc", "remote-gate-host"),
        s("remote_gate_host_fixture", "tools/remote-gate-host-fixture.lsc", "remote-gate-host-fixture"),
        s("rg_update", "tools/rg-update.lsc", "remote-gate-update"),
        s(
            "browser_workflow_helper",
            "clip/plugins/claude/skills/clip-browser/scripts/workflow.lsc",
            "browser_workflow_helper",
        ),
        s("plugin_sync", "clip/plugins/plugin-sync.lsc", "plugin_sync"),
    ]
}

fn fixture_spec(name: &str) -> Option<FixtureSpec> {
    fixture_specs().into_iter().find(|spec| spec.name == name)
}

fn fixture_args(path: &str) -> Vec<FixtureArg> {
    let a = |name, prefix| FixtureArg { name, prefix };
    match path {
        "clip/test_remote_singleton.lsc" => vec![a("remote_server", "--server-binary=")],
        "tools/test-remote-budget.lsc" => vec![a("remote_testing", "")],
        "clip/test_cli_overrides.lsc"
        | "clip/test_host_profiles.lsc"
        | "clip/test_review_cli.lsc"
        | "clip/test_host_drain.lsc"
        | "clip/test_attach_local.lsc"
        | "clip/test_credentials.lsc"
        | "clip/test_api.lsc"
        | "clip/test_machine_bootstrap.lsc"
        | "clip/test_agent_memory.lsc"
        | "clip/test_kg_runtime.lsc"
        | "clip/test_lane_run.lsc" => vec![a("cli", "")],
        "clip/test_review_sources.lsc" => vec![a("profile_review", ""), a("review_handoff", "")],
        "clip/test_profile_review.lsc" | "clip/test_profile_review_messages.lsc" => {
            vec![a("profile_review", "")]
        }
        "clip/test_review_handoff.lsc" => vec![a("review_handoff", "")],
        "clip/test_review.lsc" => vec![a("review", "")],
        "clip/test_memory_cli.lsc" => vec![a("memory", "")],
        "clip/test_messages_runtime_launcher.lsc" => vec![a("messages_launcher", "")],
        "clip/test_evals_executor.lsc" => vec![a("evals_executor", "")],
        "clip/test_messages_install.lsc" | "clip/test_front_lock.lsc" => vec![a("messages_install", "")],
        "clip/test_deployer.lsc" => {
            vec![a("deployer", ""), a("messages_install", ""), a("deployer_test_seam", "--seam=")]
        }
        "clip/test_hooks.lsc" | "clip/test_hooks_harness.lsc" => vec![a("hooks", "")],
        "clip/test_messages_watch_po.lsc" => vec![a("note_watch", "")],
        "clip/test_aws_guard.lsc"
        | "clip/test_aws_guard_packet.lsc"
        | "clip/test_aws_guard_packet_bedrock.lsc"
        | "clip/test_aws_guard_packet_mint.lsc"
        | "clip/test_aws_guard_review.lsc"
        | "clip/test_aws_guard_append.lsc" => vec![a("aws_guard", "")],
        "clip/test_aws_guard_detection.lsc" => vec![a("aws_guard_detection_readback", "")],
        "tools/test-aws-guard-release.lsc" => vec![a("aws_guard_release", "")],
        "clip/test_codex_watch.lsc" => vec![a("codex_watch", "")],
        "clip/test_voicememos_nudge.lsc" => vec![a("voicememos_nudge", "")],
        "clip/test_messages_watch_dd_send.lsc" => vec![a("note_dd_send", "")],
        "clip/test_messages_backup_bin.lsc" => vec![a("note_backup", "")],
        "clip/test_messages_rotation_harness.lsc" => {
            vec![a("note_rotation_harness", ""), a("note_messages", "")]
        }
        "clip/test_messages_live_chrome.lsc" => vec![a("cli", ""), a("note_messages", "")],
        "clip/test_messages_outbox_drain.lsc"
        | "clip/test_messages_nondumpable.lsc"
        | "clip/test_messages_push_linux.lsc" => vec![a("note_messages", "")],
        "tools/test-remote-gate.lsc" => vec![a("remote_gate_host", ""), a("remote_gate_host_fixture", "")],
        "tools/test-remote-gate-fakes.lsc" => vec![a("remote_gate", "")],
        "tools/test-rg-update.lsc" => vec![a("rg_update", "")],
        "clip/test_messages_rotation_observer.lsc" => vec![a("note_rotation_observer", "")],
        "clip/test_auth_mirror.lsc" => vec![a("auth_mirror_fake_op", ""), a("auth_mirror_fake_security", "")],
        "clip/test_front_logins_parse.lsc" => vec![a("note_front_logins_serve_probe", "")],
        "clip/test_note_front_pull_bin.lsc" => {
            vec![a("note_front_pull_emit", ""), a("note_front_pull", ""), a("note_backup", "")]
        }
        "clip/test_note_front_pull_darwin.lsc" => vec![a("note_front_pull", ""), a("note_backup", "")],
        "clip/test_browser_workflow.lsc" => vec![a("browser_workflow_helper", "")],
        "clip/test_plugin_sync.lsc" => vec![a("plugin_sync", "")],
        _ => vec![],
    }
}

// ---- core.lsc

fn nested_suites() -> Vec<&'static str> {
    vec![
        "clip/live/connected/test_skills.lsc",
        "clip/live/test_receipts.lsc",
        "clip/messages/view/tests/test_layout.lsc",
        "clip/messages/view/tests/test_render.lsc",
        "clip/messages/view/tests/test_theme.lsc",
        "clip/messages/view/tests/test_zones.lsc",
    ]
}

fn is_suite(path: &str) -> bool {
    let parts = path.split('/').count();
    let direct = parts == 2
        && path.ends_with(".lsc")
        && (path.starts_with("clip/test_") || path.starts_with("tools/test-"));
    direct || nested_suites().contains(&path)
}

fn inventory(base: &str) -> std::io::Result<Vec<String>> {
    let mut paths: Vec<String> = Vec::new();
    for directory in ["clip", "tools"] {
        for entry in fs::read_dir(format!("{base}/{directory}"))? {
            let name = entry?.file_name().to_string_lossy().into_owned();
            paths.push(format!("{directory}/{name}"));
        }
    }
    for path in nested_suites() {
        if let Ok(info) = fs::metadata(format!("{base}/{path}")) {
            if info.is_file() {
                paths.push(path.to_string());
            }
        }
    }
    Ok(paths)
}

#[allow(dead_code)]
struct TestRule {
    name: String,
    main: String,
    args: Vec<String>,
    word_before_binary: bool,
    darwin: bool,
    timeout_ms: i64,
    literal: bool,
}

fn bazel_seconds(word: &str) -> i64 {
    match word {
        "short" | "small" => 60,
        "long" | "large" => 900,
        "eternal" | "enormous" => 3600,
        _ => 300,
    }
}

struct ListLine {
    items: Vec<String>,
    closed: bool,
    after: String,
    plain: bool,
}

fn separators(text: &str) -> bool {
    text.replace(',', "").trim().is_empty()
}

fn list_line(text: &str) -> ListLine {
    let mut items: Vec<String> = Vec::new();
    let mut rest = text;
    let mut closed = false;
    let mut after = String::new();
    let mut plain = true;
    loop {
        let quote = rest.find('"').unwrap_or(rest.len());
        let close = rest.find(']').unwrap_or(rest.len());
        if close < quote {
            if !separators(&rest[..close]) {
                plain = false;
            }
            closed = true;
            after = rest[close + 1..].to_string();
            break;
        } else if quote >= rest.len() {
            if !separators(rest) {
                plain = false;
            }
            break;
        } else {
            if !separators(&rest[..quote]) {
                plain = false;
            }
            let opened = &rest[quote + 1..];
            if let Some(end) = opened.find('"') {
                items.push(opened[..end].to_string());
                rest = &opened[end + 1..];
            } else {
                plain = false;
                break;
            }
        }
    }
    ListLine { items, closed, after, plain }
}

fn quoted_value<'a>(trimmed: &'a str, key: &str) -> Option<&'a str> {
    let prefix = format!("{key} = \"");
    let rest = trimmed.strip_prefix(prefix.as_str())?;
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn test_rules(build: &str) -> Vec<TestRule> {
    let mut found: Vec<TestRule> = Vec::new();
    let mut inside = false;
    let mut test = false;
    let mut list = "";
    let mut name = String::new();
    let mut main = String::new();
    let mut words: Vec<String> = Vec::new();
    let mut word_seen = false;
    let mut word_first = false;
    let mut darwin = false;
    let mut timeout = String::new();
    let mut size = String::new();
    let mut literal = true;
    for raw in build.split('\n') {
        let line = match raw.find('#') {
            Some(cut) => &raw[..cut],
            None => raw,
        };
        let trimmed = line.trim();
        if trimmed.ends_with('(') && !line.starts_with(' ') && !line.starts_with(')') {
            inside = true;
            test = trimmed == "lsc_test(";
            list = "";
            name.clear();
            main.clear();
            words = Vec::new();
            word_seen = false;
            word_first = false;
            darwin = false;
            timeout.clear();
            size.clear();
            literal = true;
            continue;
        }
        if !inside {
            continue;
        }
        if line.starts_with(')') {
            let seconds = bazel_seconds(if !timeout.is_empty() { &timeout } else { &size });
            if test && !main.is_empty() {
                found.push(TestRule {
                    name: name.clone(),
                    main: main.clone(),
                    args: words.clone(),
                    word_before_binary: word_first,
                    darwin,
                    timeout_ms: seconds * 1000,
                    literal,
                });
            }
            inside = false;
            continue;
        }
        let mut rest = trimmed;
        if list.is_empty() {
            if let Some(v) = quoted_value(trimmed, "name") {
                name = v.to_string();
            }
            if let Some(v) = quoted_value(trimmed, "main") {
                main = v.to_string();
            }
            if let Some(v) = quoted_value(trimmed, "timeout") {
                timeout = v.to_string();
            }
            if let Some(v) = quoted_value(trimmed, "size") {
                size = v.to_string();
            }
            if trimmed.starts_with("args = [") {
                list = "args";
                rest = &trimmed[8..];
            } else if trimmed.starts_with("tags = [") {
                list = "tags";
                rest = &trimmed[8..];
            } else if trimmed.starts_with("args =")
                || trimmed.starts_with("args=")
                || trimmed.starts_with("tags =")
                || trimmed.starts_with("tags=")
                || trimmed.starts_with("**")
            {
                literal = false;
            }
        }
        if !list.is_empty() {
            let part = list_line(rest);
            if !part.plain {
                literal = false;
            }
            for item in part.items {
                if list == "tags" {
                    if item == "requires-darwin" {
                        darwin = true;
                    }
                } else if item.contains("$(") {
                    if word_seen {
                        word_first = true;
                    }
                } else {
                    words.push(item);
                    word_seen = true;
                }
            }
            if part.closed {
                list = "";
                let tail = part.after.trim();
                if !tail.is_empty() && tail != "," {
                    literal = false;
                }
            }
        }
    }
    found
}

// ---- affected.lsc

struct Affected {
    paths: Vec<String>,
    #[allow(dead_code)]
    everything: bool,
    #[allow(dead_code)]
    reason: String,
    unmapped: Vec<String>,
}

fn selects_everything(path: &str) -> bool {
    path == "lightscript.pin"
        || path == "tools/test.lsc"
        || path == "tools/check-compiler.lsc"
        || path.starts_with("tools/testrunner/")
        || path == ".bazelrc"
        || path == "BUILD.bazel"
        || path.starts_with("MODULE.bazel")
        || path.starts_with("bazel/")
}

fn suite_sources(index: &SourceIndex, path: &str) -> Vec<String> {
    let mut files: Vec<String> = Vec::new();
    let text = index.files.get(path).map(|s| s.as_str()).unwrap_or("");
    let mut entries: Vec<String> = vec![path.to_string()];
    entries.extend(nested_programs(index, text, path));
    for argument in fixture_args(path) {
        if let Some(spec) = fixture_spec(argument.name) {
            if !entries.iter().any(|e| e == spec.main) {
                entries.push(spec.main.to_string());
            }
        }
    }
    for entry in &entries {
        for file in entry_closure(index, entry).files {
            if !files.contains(&file) {
                files.push(file);
            }
        }
    }
    files
}

fn mentioning(index: &SourceIndex, changed: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    if changed.ends_with(".lsc") {
        return found;
    }
    let relative = changed.strip_prefix("clip/").unwrap_or(changed);
    let quoted = format!("\"{changed}");
    for (source, text) in &index.files {
        let direct = if changed.contains('/') { text.contains(changed) } else { text.contains(&quoted) };
        if direct || (relative.contains('/') && text.contains(relative)) {
            found.push(source.clone());
        }
    }
    found
}

fn affected(index: &SourceIndex, suites: &[String], changed: &[String], rules: &[TestRule]) -> Affected {
    for path in changed {
        if selects_everything(path) {
            return Affected {
                paths: suites.to_vec(),
                everything: true,
                reason: format!("{path} changes the runner or compiler"),
                unmapped: vec![],
            };
        }
    }
    let mut named: HashMap<String, Vec<String>> = HashMap::new();
    for path in changed {
        named.insert(path.clone(), mentioning(index, path));
    }
    let mut chosen: Vec<String> = Vec::new();
    let mut matched: Vec<String> = Vec::new();
    for suite in suites {
        let sources = suite_sources(index, suite);
        let mut directories: Vec<&str> = Vec::new();
        for source in &sources {
            let directory = directory_of(source);
            if directory != "clip" && directory != "tools" && !directories.contains(&directory) {
                directories.push(directory);
            }
        }
        let mut hit = false;
        for path in changed {
            let local = sources.contains(path) || directories.contains(&directory_of(path));
            let mut mentioned = false;
            for rule in rules {
                if rule.main == *suite && rule.args.contains(path) {
                    mentioned = true;
                }
            }
            for source in named.get(path).map(|v| v.as_slice()).unwrap_or(&[]) {
                if sources.contains(source) {
                    mentioned = true;
                }
            }
            if local || mentioned {
                hit = true;
                if !matched.contains(path) {
                    matched.push(path.clone());
                }
            }
        }
        if hit {
            chosen.push(suite.clone());
        }
    }
    let mut unmapped: Vec<String> = Vec::new();
    for path in changed {
        if !matched.contains(path) && !path.ends_with(".md") {
            unmapped.push(path.clone());
        }
    }
    Affected { paths: chosen, everything: false, reason: String::new(), unmapped }
}

fn main() -> std::io::Result<()> {
    let base = std::env::args().nth(1).expect("expected a project tree");
    let changed = changed_files();
    let mut index_ms = Vec::new();
    let mut select_ms = Vec::new();
    let mut total_ms = Vec::new();
    let mut files = 0;
    let mut bytes = 0;
    let mut directories = 0;
    let mut suites: Vec<String> = Vec::new();
    let mut rules = 0;
    let mut found = Affected { paths: vec![], everything: false, reason: String::new(), unmapped: vec![] };
    for _ in 0..3 {
        let started = Instant::now();
        let mut listed = inventory(&base)?;
        let build = fs::read_to_string(format!("{base}/BUILD.bazel"))?;
        let parsed = test_rules(&build);
        listed.sort();
        let plan: Vec<String> = listed.into_iter().filter(|p| is_suite(p)).collect();
        let index = source_index(&base, &["clip", "tools"]);
        let indexed = Instant::now();
        found = affected(&index, &plan, &changed, &parsed);
        let done = Instant::now();
        index_ms.push(indexed.duration_since(started).as_millis());
        select_ms.push(done.duration_since(indexed).as_millis());
        total_ms.push(done.duration_since(started).as_millis());
        files = index.files.len();
        bytes = index.files.values().map(|t| t.len()).sum::<usize>();
        directories = index.directories.len();
        suites = plan;
        rules = parsed.len();
    }
    println!("files={files}");
    println!("bytes={bytes}");
    println!("directories={directories}");
    println!("suites={}", suites.len());
    println!("rules={rules}");
    println!("selected={}", found.paths.len());
    for path in &found.paths {
        println!("  {path}");
    }
    println!("unmapped={}", found.unmapped.len());
    for path in &found.unmapped {
        println!("  {path}");
    }
    println!("index_ms={}", median(&mut index_ms));
    println!("select_ms={}", median(&mut select_ms));
    println!("total_ms={}", median(&mut total_ms));
    Ok(())
}
