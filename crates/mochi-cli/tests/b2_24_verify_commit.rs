//! `mochi verify ARCHIVE --commit SEQ|COMMIT_ID` (spec Annex B.2.24, D34;
//! `docs/cli.md`): verify only one commit, and say that nothing else was
//! checked. Rows: each commit of a healthy archive passes alone, by sequence
//! and by ID; the commit holding a corrupted chunk fails and the others pass,
//! while the full `verify` still fails; nothing is recorded (no evidence
//! line, no anchor); a commit the history lacks, a bad value, or `--level`
//! with it is exit 3; `fsck` does not take it; an Encrypted archive needs
//! the key, which the head's envelopes open (a passphrase added later works,
//! a wrong one is `KEY_UNAVAILABLE`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::{Path, PathBuf};

use mochi_cli::{exit, run};
use serde_json::Value;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn r8(file: &str) -> String {
    repo()
        .join("fixtures/golden/r8")
        .join(file)
        .display()
        .to_string()
}

struct Out {
    code: u8,
    out: String,
    err: String,
}

fn mochi<S: AsRef<str>>(args: &[S]) -> Out {
    let mut argv: Vec<String> = vec!["mochi".into()];
    argv.extend(args.iter().map(|a| a.as_ref().to_owned()));
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(argv, &mut out, &mut err);
    Out {
        code,
        out: String::from_utf8(out).unwrap(),
        err: String::from_utf8_lossy(&err).into_owned(),
    }
}

fn json<S: AsRef<str>>(args: &[S]) -> (u8, Value) {
    let mut a: Vec<String> = args.iter().map(|s| s.as_ref().to_owned()).collect();
    a.push("--json".into());
    let o = mochi(&a);
    let v: Value = serde_json::from_str(o.out.trim()).unwrap_or_else(|e| {
        panic!("{a:?}: not JSON ({e}): {:?} {}", o.out, o.err);
    });
    (o.code, v)
}

fn s(p: &Path) -> String {
    p.display().to_string()
}

/// Three commits, one new file each, with a state directory.
fn three_commits(dir: &Path) -> (String, String) {
    let state = s(&dir.join("state"));
    let arc = s(&dir.join("a.mochi"));
    for (i, name) in ["a.txt", "b.txt", "c.txt"].iter().enumerate() {
        let f = dir.join(name);
        fs::write(&f, format!("file {name}\n").repeat(50)).unwrap();
        let cmd = if i == 0 { "create" } else { "append" };
        let o = mochi(&["--state-dir", &state, cmd, &arc, &s(&f)]);
        assert!(o.code == exit::OK || o.code == exit::DEGRADED, "{}", o.err);
    }
    (state, arc)
}

fn files_under(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd {
            let p = e.unwrap().path();
            if p.is_dir() {
                out.extend(files_under(&p));
            } else {
                let bytes = fs::read(&p).unwrap();
                out.push((p, bytes));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn each_commit_passes_alone_by_sequence_and_by_id_and_records_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let (state, arc) = three_commits(tmp.path());
    let before = files_under(&tmp.path().join("state"));
    for seq in 0..3u64 {
        let (code, v) = json(&[
            "--state-dir",
            &state,
            "verify",
            &arc,
            "--commit",
            &seq.to_string(),
        ]);
        assert_eq!(code, exit::OK, "{v}");
        assert_eq!(v["schema"], "mochi-cli-verify-commit-v1");
        assert_eq!(v["commit"]["seq"], seq);
        assert_eq!(v["head"]["seq"], 2);
        assert_eq!(v["scope_status"], "PASS");
        assert_eq!(v["whole_archive"], "UNKNOWN");
        assert_eq!(v["exit_code"], 0);
        assert!(v["coverage"]["objects_checked"].as_u64().unwrap() >= 1);
        assert_eq!(
            v["coverage"]["objects_checked"],
            v["coverage"]["objects_expected"]
        );

        // The same commit by its ID.
        let id = v["commit"]["commit_id"].as_str().unwrap().to_owned();
        let (code, w) = json(&["--state-dir", &state, "verify", &arc, "--commit", &id]);
        assert_eq!(code, exit::OK);
        assert_eq!(w["commit"], v["commit"]);
        assert_eq!(w["coverage"], v["coverage"]);

        // Text says what it covers and what it does not.
        let o = mochi(&["--state-dir", &state, "verify", &arc, "--commit", &id]);
        assert_eq!(o.code, exit::OK);
        assert!(
            o.out.contains(&format!("verify: commit {seq} only")),
            "{}",
            o.out
        );
        assert!(o.out.contains("whole archive         UNKNOWN"), "{}", o.out);
        assert!(
            o.out.contains("not checked: every other commit"),
            "{}",
            o.out
        );
        assert!(o.out.contains("says nothing about the rest"), "{}", o.out);
    }
    // No evidence line, no anchor: the state directory is byte-identical.
    assert_eq!(files_under(&tmp.path().join("state")), before);
}

#[test]
fn the_commit_holding_a_corrupted_chunk_fails_and_the_others_pass() {
    let a = r8("core-corrupt-chunk-older.mochi");
    let full = mochi(&["--no-local-history", "verify", &a]);
    assert_eq!(full.code, exit::FAILED);
    let (code, v) = json(&["--no-local-history", "verify", &a, "--commit", "0"]);
    assert_eq!(code, exit::FAILED, "{v}");
    assert_eq!(v["scope_status"], "FAIL");
    assert_eq!(v["new_objects"], "FAIL");
    assert_eq!(v["findings"][0]["code"], "STORED_INTEGRITY_FAILED");
    assert_eq!(v["findings"][0]["affected"]["first"], 0);
    for seq in ["1", "2", "3"] {
        let (code, v) = json(&["--no-local-history", "verify", &a, "--commit", seq]);
        assert_eq!(code, exit::OK, "commit {seq}: {v}");
        // Passing one commit is still not a claim about the archive.
        assert_eq!(v["whole_archive"], "UNKNOWN");
    }
}

#[test]
fn invocation_errors_are_exit_3() {
    let tmp = tempfile::tempdir().unwrap();
    let (state, arc) = three_commits(tmp.path());
    let g = ["--state-dir", state.as_str()];
    let run_with = |more: &[&str]| {
        let mut a: Vec<&str> = g.to_vec();
        a.extend_from_slice(more);
        mochi(&a)
    };
    // A commit the history does not contain.
    let o = run_with(&["verify", &arc, "--commit", "3"]);
    assert_eq!(o.code, exit::ERROR);
    assert!(
        o.err.contains("INVALID_ARGUMENT") && o.err.contains("head is commit 2"),
        "{}",
        o.err
    );
    let missing = "ab".repeat(32);
    let o = run_with(&["verify", &arc, "--commit", &missing]);
    assert_eq!(o.code, exit::ERROR, "{}", o.err);
    // Not a sequence number or a commit ID.
    for bad in ["-1", "x", "abc"] {
        let o = run_with(&["verify", &arc, "--commit", bad]);
        assert_eq!(o.code, exit::ERROR, "{bad}: {}", o.err);
    }
    // Options that only make sense for the whole archive.
    for more in [
        &["--level", "structural"][..],
        &["--expected-head", missing.as_str()][..],
        &["--require-freshness"][..],
    ] {
        let mut a = vec!["verify", arc.as_str(), "--commit", "0"];
        a.extend_from_slice(more);
        let o = run_with(&a);
        assert_eq!(o.code, exit::ERROR, "{more:?}: {}", o.err);
        assert!(o.err.contains("cannot be used with"), "{}", o.err);
    }
    // fsck checks the whole history; it has no --commit.
    let o = run_with(&["fsck", &arc, "--commit", "0"]);
    assert_eq!(o.code, exit::ERROR, "{}", o.err);
}

#[test]
fn an_encrypted_commit_is_read_with_the_key_the_head_opens() {
    let tmp = tempfile::tempdir().unwrap();
    let pass = |name: &str, text: &str| {
        let p = tmp.path().join(name);
        fs::write(&p, format!("{text}\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&p, fs::Permissions::from_mode(0o600)).unwrap();
        }
        s(&p)
    };
    // The R8 rekeyed archive opens with a passphrase its later commits added:
    // commit 0's own envelopes do not know it, the head's do.
    let second = pass("second", "r8 second passphrase");
    let a = r8("enc-valid-rekeyed.mochi");
    for seq in ["0", "1"] {
        let (code, v) = json(&[
            "--no-local-history",
            "--passphrase-file",
            &second,
            "verify",
            &a,
            "--commit",
            seq,
        ]);
        assert_eq!(code, exit::OK, "commit {seq}: {v}");
        assert_eq!(v["scope_status"], "PASS");
    }
    // A wrong passphrase is operational, never a verification result.
    let wrong = pass("wrong", "not the passphrase");
    let (code, v) = json(&[
        "--no-local-history",
        "--passphrase-file",
        &wrong,
        "verify",
        &a,
        "--commit",
        "0",
    ]);
    assert_eq!(code, exit::ERROR, "{v}");
    let text = v.to_string();
    assert!(text.contains("KEY_UNAVAILABLE"), "{text}");
    assert_ne!(v["scope_status"], "FAIL");
}
