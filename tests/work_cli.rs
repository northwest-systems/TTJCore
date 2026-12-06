use std::process::Command;

#[test]
fn work_subcommands_show_help_and_guide_unknown_options_without_ipc() {
    for (subcommand, id, syntax) in [
        ("quick-start", None, "--project ID --worker ID --title TEXT"),
        ("brief", Some("job-test-1"), "TICKET-OR-JOB"),
        ("start", Some("job-test-1"), "TICKET-OR-JOB --actor ID"),
        ("done", Some("job-test-1"), "JOB --actor ID --result TEXT"),
        (
            "block",
            Some("job-test-1"),
            "TICKET-OR-JOB --actor ID (--kind | --category | --block) KIND --reason TEXT",
        ),
        ("list", None, "[--project ID] [--active]"),
    ] {
        let invoke = |arguments: &[&str]| {
            Command::new(env!("CARGO_BIN_EXE_ttjcore"))
                .args(["work", subcommand])
                .args(arguments)
                .output()
                .unwrap()
        };
        let usage = format!("Usage: ttjcore work {subcommand} {syntax}");
        for flag in ["--help", "-h"] {
            let output = invoke(&[flag]);
            assert!(output.status.success(), "{subcommand} {flag}");
            assert!(output.stderr.is_empty());
            assert!(
                String::from_utf8(output.stdout)
                    .unwrap()
                    .starts_with(&usage)
            );
        }
        for id in std::iter::once(None).chain(id.map(Some)) {
            let mut arguments: Vec<_> = id.into_iter().collect();
            arguments.push("--typo");
            let output = invoke(&arguments);
            assert_eq!(output.status.code(), Some(1));
            assert!(output.stdout.is_empty());
            let error = String::from_utf8(output.stderr).unwrap();
            assert!(error.starts_with("Unknown option --typo\n"));
            assert!(error.lines().nth(1).unwrap().starts_with(&usage));
            assert_eq!(error.lines().count(), 2);
        }
    }
}

#[test]
fn nested_work_and_registry_commands_show_help_without_ipc() {
    for words in [
        "work",
        "work board",
        "work wait",
        "work handoff",
        "work handoff set",
        "work handoff clear",
        "work finding",
        "work finding report",
        "work finding list",
        "work finding get",
        "work finding triage",
        "work artifact",
        "work artifact create",
        "work artifact get",
        "work artifact list",
        "work artifact update",
        "work watch",
        "work watch upsert",
        "work watch list",
        "work watch clear",
        "finding report",
        "finding list",
        "icons list",
        "watch list",
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_ttjcore"))
            .args(words.split_ascii_whitespace())
            .arg("--help")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{words}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            String::from_utf8_lossy(&output.stdout).starts_with(&format!("Usage: ttjcore {words}"))
        );
    }
}
