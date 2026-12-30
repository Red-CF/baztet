//! stderr presentation; --json and machine outputs never touch this module.

use owo_colors::OwoColorize;
use owo_colors::Stream;

use baztet_core::exec::ExecResult;

pub fn ok(msg: &str) {
    eprintln!(
        "{}",
        format!("✓ {msg}").if_supports_color(Stream::Stderr, |t| t.green().to_string())
    );
}

pub fn warn(msg: &str) {
    eprintln!(
        "{}",
        format!("! {msg}").if_supports_color(Stream::Stderr, |t| t.yellow().to_string())
    );
}

pub fn fail(msg: &str) {
    eprintln!(
        "{}",
        format!("✗ {msg}").if_supports_color(Stream::Stderr, |t| t.red().to_string())
    );
}

pub fn phase(n: u8, total: u8, label: &str, secs: f64) {
    eprintln!(
        "{}",
        format!("[{n}/{total}] {label} ({secs:.1}s)")
            .if_supports_color(Stream::Stderr, |t| t.blue().to_string())
    );
}

pub fn test_status_colored(status: &str) -> String {
    // pad the plain status first: width formatting on an ANSI-wrapped string
    // pads against escape bytes, not visible width; style after padding and
    // gate on the stream support
    format!("{status:>8}")
        .if_supports_color(Stream::Stdout, |t| match status {
            "PASSED" => t.bright_green().to_string(),
            "FAILED" => t.bright_red().to_string(),
            _ => t.bright_yellow().to_string(),
        })
        .to_string()
}

/// Does this BEP status fail the exit code? Any non-PASSED verdict does
/// (CI gates on the exit code); display buckets are finer than this.
pub fn status_is_failure(status: &str) -> bool {
    status != "PASSED"
}

/// Quiet-UI post-processing of a captured run: warnings surface, failures
/// dump raw bazel output (`--raw`/`run` streamed already). `test` calls
/// with show_status=false — its verdict summary and exit 3 own the report.
pub fn present_exec(command: &str, result: &ExecResult, show_status: bool) {
    let Some(out) = &result.output else {
        return;
    };
    let warns = baztet_core::exec::warn_lines(out);
    for w in warns.iter().take(30) {
        warn(w);
    }
    if warns.len() > 30 {
        warn(&format!(
            "... {} more warning lines suppressed",
            warns.len() - 30
        ));
    }
    if result.code == 0 && show_status {
        // build/coverage: the verdict plus how much came out of bazel
        let built = result
            .bep
            .as_ref()
            .map(|b| b.target_status.len())
            .unwrap_or(0);
        let counts = if built > 0 {
            format!(" · {built} target(s)")
        } else {
            String::new()
        };
        ok(&format!("{command} ok ({:.1}s){counts}", result.secs));
    }
    if result.code != 0 {
        fail(&format!("{command} failed (exit code {})", result.code));
        // both streams can carry the diagnosis (bazel splits by version);
        // stderr first, filtered below to the diagnosis, not the noise
        let stderr_text = String::from_utf8_lossy(&out.stderr);
        let stdout_text = String::from_utf8_lossy(&out.stdout);
        let combined = if stderr_text.trim().is_empty() {
            stdout_text.to_string()
        } else {
            format!("{stderr_text}\n{stdout_text}")
        };
        // the diagnosis sits at the end of the combined output (per-target
        // recap, final errors): keep the TAIL of the filtered list
        let detail = filter_detail(&combined);
        let skip = detail.len().saturating_sub(200);
        for line in &detail[skip..] {
            eprintln!("{line}");
        }
    }
    // a flaky run exits 0 yet owns a real retryable recipe
    rerun_recipe(command, result);
}

/// Failure dump post-processing: the diagnosis only. Drops bazel's
/// progress beats (`(HH:MM:SS) INFO:` / `Loading:` / `Analyzing:`,
/// `[x / y]` status lines) and collapses consecutive repeats. Real
/// errors (`ERROR:`, test output, compiler output) pass through.
pub fn filter_detail(text: &str) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    for line in text.lines() {
        if is_progress_line(line) {
            continue;
        }
        if out.last() == Some(&line) {
            continue;
        }
        out.push(line);
    }
    out
}

fn is_progress_line(line: &str) -> bool {
    if line.starts_with("Elapsed time:") {
        return true;
    }
    if line.starts_with('(') {
        // status beats: `(HH:MM:SS) INFO: ... [3,101 / 4,278] ...; 2s`
        if line.contains(") INFO:") {
            return true;
        }
        return crate::tui::parse_status(line).0.is_some();
    }
    false
}

/// One copy-pasteable command per retry: `baztet test` for the failed
/// test targets, `baztet build` for build verdicts (a dep that failed to
/// compile under a `test` run re-runs as a build, not as `baztet test`).
fn rerun_recipe(command: &str, result: &ExecResult) {
    let Some(bep) = &result.bep else {
        return;
    };
    // test verdicts first: they own the retry the user cares about
    let mut recipes: Vec<String> = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for s in &bep.test_summaries {
        if s.status != "PASSED" && !seen.contains(&s.label.as_str()) {
            seen.push(&s.label);
            recipes.push(format!("baztet {command} {}", s.label));
        }
    }
    for (label, success) in &bep.target_status {
        if !*success && !seen.contains(&label.as_str()) {
            seen.push(label);
            recipes.push(format!("baztet build {label}"));
        }
    }
    if recipes.is_empty() {
        return;
    }
    for recipe in recipes.iter().take(3) {
        warn(&format!("re-run: {recipe}"));
    }
    if recipes.len() > 3 {
        warn(&format!("… +{} more failed targets", recipes.len() - 3));
    }
}

/// The doctor report body plus its ok flag — the only place in the CLI
/// that inspects the environment instead of running a bazel command.
/// Spawns the bazel binary for a version probe.
pub fn doctor_report(
    ws: &camino::Utf8PathBuf,
    cli_bazel: Option<&str>,
) -> anyhow::Result<(String, bool)> {
    use std::fmt::Write as DocWrite;
    let mut report = String::new();
    let mut ok = true;

    writeln!(report, "baztet doctor")?;
    // bazel
    let binary = cli_bazel.unwrap_or("bazel");
    let version = std::process::Command::new(binary).arg("--version").output();
    match version {
        Ok(out) if out.status.success() => {
            writeln!(
                report,
                "bazel: {} ({})",
                binary,
                String::from_utf8_lossy(&out.stdout).trim()
            )?;
        }
        _ => {
            writeln!(report, "bazel: {binary} NOT FOUND or not runnable")?;
            ok = false;
        }
    }
    // workspace
    writeln!(report, "workspace: {ws}")?;
    // project view
    match baztet_core::workspace::find_project_view(ws) {
        Some(pv_path) => writeln!(report, "project view: {pv_path}")?,
        None => writeln!(
            report,
            "project view: not present (tried {})",
            baztet_core::workspace::PV_CANDIDATES.join(", ")
        )?,
    }
    // snapshot
    match baztet_snapshot::Snapshot::load(ws) {
        Ok(snapshot) => writeln!(
            report,
            "snapshot: {} target(s), {} ide entries{}, last fingerprint {:?}",
            snapshot.graph.len(),
            snapshot.ide_infos.len(),
            if snapshot.has_error {
                " (has errors)"
            } else {
                ""
            },
            snapshot.sync_fingerprint,
        )?,
        Err(e) => writeln!(report, "snapshot: none ({e})")?,
    }
    // aspect dir
    let aspect = ws.join(baztet_core::sync::ASPECT_PREFIX);
    match aspect.join("config/aspect.bzl").is_file() {
        true => writeln!(report, "aspect: deployed at {aspect}")?,
        false => writeln!(
            report,
            "aspect: not deployed yet (first sync) and .bazelbsp (IDE) state unknown; not an error"
        )?,
    }
    Ok((report, ok))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_detail_keeps_the_diagnosis_drops_the_noise() {
        let text = "\
(18:47:49) INFO: Analyzed 432 targets (0 packages loaded).
(18:47:50) [3,101 / 4,278] 19 / 432 tests, 2 failed; Building jar; 13s
(18:47:55) [3,102 / 4,278] 20 / 432 tests, 2 failed; Building jar; 18s
(18:47:55) ERROR: //pkg/a:one: test failed
(18:47:55) ERROR: //pkg/a:one: test failed
//pkg/a:one: actual failure line
FAILED test pkg.a.Test#someCase";
        let lines = filter_detail(text);
        assert!(!lines.iter().any(|l| l.contains("INFO:")));
        assert!(
            !lines.iter().any(|l| l.contains("4,278")),
            "progress line leaked: {lines:?}"
        );
        assert!(lines.iter().any(|l| l.contains("ERROR: //pkg/a:one")));
        let err_idx = lines.iter().position(|l| l.contains("ERROR:")).unwrap();
        // consecutive duplicates collapse
        assert!(lines.get(err_idx + 1) != Some(&lines[err_idx]));
        assert!(lines.iter().any(|l| l.contains("actual failure line")));
        // non-timestamped lines are never dropped
        assert_eq!(filter_detail("plain line\nERROR: real").len(), 2);
    }

    #[test]
    fn status_buckets_and_predicate() {
        assert!(status_is_failure("FAILED"));
        assert!(!status_is_failure("PASSED"));
        assert!(status_is_failure("FLAKY"));
        assert!(status_is_failure("NO_STATUS"));
        // column is padded to 8 visible chars
        assert!(test_status_colored("PASSED").len() >= 8);
    }

    // the stub binary is a shell script: only meaningful on unix; on
    // windows the doctor's missing-bazel branch is still covered
    #[cfg(unix)]
    fn doctor_stub(dir: &std::path::Path, name: &str) -> camino::Utf8PathBuf {
        // a fake bazel that answers --version
        let bin = dir.join(name);
        std::fs::write(&bin, "#!/bin/sh\necho \"bazel 9.3.1 (stub)\"\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        camino::Utf8PathBuf::from_path_buf(bin).unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn doctor_report_healthy_case() {
        let dir = std::env::temp_dir().join(format!("baztet-doc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // workspace with marker + pv + snapshot? snapshot none is fine
        let ws = dir.join("ws");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(ws.join("MODULE.bazel"), "").unwrap();
        std::fs::write(ws.join(".bazelproject"), "build_flags:\n").unwrap();
        let stub = doctor_stub(&dir, "stub-bazel");
        let (report, ok) = doctor_report(
            &camino::Utf8PathBuf::from_path_buf(ws.clone()).unwrap(),
            Some(stub.as_str()),
        )
        .unwrap();
        assert!(ok, "healthy report flagged bad:\n{report}");
        assert!(report.contains("bazel 9.3.1 (stub)"));
        assert!(report.contains("project view:"));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_file(&stub);
    }

    #[test]
    fn doctor_report_flags_missing_bazel() {
        let dir = std::env::temp_dir().join(format!("baztet-docbad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ws = dir.join("ws");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(ws.join("MODULE.bazel"), "").unwrap();
        let (report, ok) = doctor_report(
            &camino::Utf8PathBuf::from_path_buf(ws).unwrap(),
            Some("/nonexistent/baztet-stub"),
        )
        .unwrap();
        assert!(!ok);
        assert!(report.contains("NOT FOUND"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
