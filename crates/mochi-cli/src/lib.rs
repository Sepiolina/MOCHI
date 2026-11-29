//! The `mochi` command-line tool (plan C14).
//!
//! Thin client of `mochi-core`: parse arguments, call the core, render a typed
//! result as text or JSON, and map it to an exit code (spec §23.2). No format
//! logic lives here.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod cli;
pub mod commands;
pub mod exit;
pub mod passphrase;
pub mod render;
pub mod state;

use std::ffi::OsString;
use std::io::Write;

use clap::error::ErrorKind;
use clap::{CommandFactory, FromArgMatches};
use mochi_core::{ErrorCode, MochiError};

use cli::{Cli, Command, GcCommand, RepairCommand, Scope, SnapshotCommand};

fn long_version() -> String {
    format!(
        "{}\nformat: {} (spec revision {}, wire generation {})\n\
         A .mochi file is not a backup. Keep independent copies of anything you cannot recreate.",
        env!("CARGO_PKG_VERSION"),
        mochi_format::version::FORMAT_STATUS,
        mochi_format::version::SPEC_REVISION,
        mochi_format::version::WIRE_GENERATION,
    )
}

/// Map an error to its exit code (spec §23.2; Annex B.2.2 for the B.2 codes).
///
/// * **1**: evidence that the archive is wrong, whatever command found it:
///   every code [`mochi_core::verify::classify`] calls a violation, so `get`
///   or `ls` failing on a damaged archive exits like `verify` finding the
///   damage (plan O22, extended to every violation by the R7 decision of
///   2026-10-11). Input a user typed is parsed into `INVALID_ARGUMENT`
///   before core sees it (`render::archive_path_arg`, `append --delete`), so
///   these codes reach this mapping only from archive bytes.
/// * **4**: the build or the format cannot do what was asked: an unsupported
///   feature, or an in-place profile change (D12).
/// * **3**: everything else is operational. The one violation that stays
///   here is `CHECKPOINT_MISMATCH`: as an *error* it only ever comes from a
///   writer whose own output disagrees with its source (B.2.2: "3
///   (writer)"). When `verify` finds one it reports a `FAIL` dimension, which
///   exits 1 through the report (D15).
///
/// The match is exhaustive on purpose: a new code must be placed explicitly.
/// The test `exit_code_for_agrees_with_classify` pins the two placements.
pub fn exit_code_for(code: ErrorCode) -> u8 {
    match code {
        ErrorCode::StoredIntegrityFailed
        | ErrorCode::ContentIntegrityFailed
        | ErrorCode::DescriptorInvalid
        | ErrorCode::RetentionUnresolved
        | ErrorCode::ReferenceInvalid
        | ErrorCode::FreshnessFailed
        | ErrorCode::ProfileViolation
        | ErrorCode::ParityDamaged
        | ErrorCode::ParityCapacityExceeded
        | ErrorCode::MalformedFrame
        | ErrorCode::Truncated
        | ErrorCode::FooterInvalid
        | ErrorCode::EnvelopeInvalid
        | ErrorCode::PathInvalid
        | ErrorCode::ExtentInvalid
        | ErrorCode::NamespaceInvalid
        | ErrorCode::CatalogInvalid
        | ErrorCode::IdentityConflict
        | ErrorCode::RecordInvalid
        | ErrorCode::NoValidHead
        | ErrorCode::TailUnresolved => exit::FAILED,
        ErrorCode::UnsupportedFeature | ErrorCode::ProfileChangeUnsupported => exit::UNSUPPORTED,
        ErrorCode::IoError
        | ErrorCode::OutOfBounds
        | ErrorCode::LimitExceeded
        | ErrorCode::LockConflict
        | ErrorCode::InvalidArgument
        | ErrorCode::Cancelled
        | ErrorCode::NotImplemented
        | ErrorCode::ReportInconsistent
        | ErrorCode::UncommittedTail
        | ErrorCode::CommitUnconfirmed
        | ErrorCode::WriterPoisoned
        | ErrorCode::DestinationExists
        | ErrorCode::CapacityExceeded
        | ErrorCode::CheckpointMismatch
        | ErrorCode::QuarantineFailed
        | ErrorCode::DurabilityUnconfirmed
        | ErrorCode::NameCollision
        | ErrorCode::NameUnsupported
        | ErrorCode::AttributeNotRestored
        | ErrorCode::KeyUnavailable
        | ErrorCode::KdfCostBelowDefault
        | ErrorCode::ArchiveIdAmbiguous
        | ErrorCode::LimitNotDefault => exit::ERROR,
    }
}

fn error_for(command: &Command) -> MochiError {
    match command.scope() {
        Scope::PostOneDotZero => MochiError::new(
            ErrorCode::UnsupportedFeature,
            format!(
                "`mochi {}` is not part of MOCHI 1.0 (see spec Annex A); \
                 this build does not implement it",
                command.name()
            ),
        ),
        Scope::InScope | Scope::Built => MochiError::new(
            ErrorCode::NotImplemented,
            format!(
                "`mochi {}` is in the 1.0 scope but is not implemented in this development build",
                command.name()
            ),
        ),
    }
}

fn render_error(err: &MochiError, json: bool, out: &mut dyn Write, errw: &mut dyn Write) {
    if json {
        let value = serde_json::json!({
            "error": { "code": err.code.as_str(), "message": err.message }
        });
        let _ = writeln!(out, "{value}");
    } else {
        let _ = writeln!(errw, "mochi: error[{}]: {}", err.code, err.message);
    }
}

/// Move `path` to the system's Recycle Bin (Windows) or Trash (Ubuntu,
/// freedesktop.org), never deleting it: `--move-sources-to-bin` (spec Annex
/// B.2.23 item 3). Where the system has no Bin for that location (a server
/// without a desktop, a network share), this fails and the source is kept.
pub fn system_bin(path: &std::path::Path) -> std::io::Result<()> {
    trash::delete(path).map_err(std::io::Error::other)
}

/// Run the CLI. Returns the process exit code.
///
/// `args` includes the program name. Output goes to the supplied writers so the
/// whole surface is testable in-process.
pub fn run<I, T>(args: I, out: &mut dyn Write, errw: &mut dyn Write) -> u8
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    run_with_bin(args, out, errw, std::sync::Arc::new(system_bin))
}

/// [`run`] with `set_aside` in place of the system Bin, for
/// `--move-sources-to-bin`: tests pass a folder of their own so that they
/// never fill the real Recycle Bin or Trash.
pub fn run_with_bin<I, T>(
    args: I,
    out: &mut dyn Write,
    errw: &mut dyn Write,
    set_aside: std::sync::Arc<mochi_core::storage::os::SetAside>,
) -> u8
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let cmd = Cli::command().long_version(long_version());
    let parsed = cmd
        .try_get_matches_from(args)
        .and_then(|m| Cli::from_arg_matches(&m));

    let cli = match parsed {
        Ok(cli) => cli,
        Err(e) => {
            let rendered = e.render().to_string();
            return match e.kind() {
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
                    let _ = write!(out, "{rendered}");
                    exit::OK
                }
                // Everything else is an invocation error, including a missing
                // subcommand (clap prints help for it, but nothing was run).
                // clap's default usage-error exit code is 2, which the spec
                // reserves for degraded/unknown/overdue, so we use 3.
                _ => {
                    let _ = write!(errw, "{rendered}");
                    exit::ERROR
                }
            };
        }
    };

    // Commands that are not built take a catch-all, which would swallow a
    // trailing `--json` (the spec's examples put it last, §23.1), so honour
    // it wherever it appears.
    let json = cli.json || cli.command.pending_args().iter().any(|a| a == "--json");

    if cli.command.scope() != Scope::Built {
        let err = error_for(&cli.command);
        render_error(&err, json, out, errw);
        return exit_code_for(err.code);
    }

    let read = match commands::read_options(&cli.limits) {
        Ok(r) => r,
        Err(e) => {
            render_error(&e, json, out, errw);
            return exit_code_for(e.code);
        }
    };
    let store = if cli.no_local_history {
        None
    } else {
        state::HeadStore::locate(cli.state_dir.as_deref())
    };
    let mut env = commands::Env {
        set_aside,
        lock_wait: cli.wait_for_lock.map(std::time::Duration::from_secs),
        flush: if cli.trust_ntfs_directory_flush {
            mochi_core::storage::os::WindowsDirectoryFlush::TrustLocalNtfs
        } else {
            mochi_core::storage::os::WindowsDirectoryFlush::Unconfirmed
        },
        json,
        out,
        err: errw,
        read,
        store,
        pass: passphrase::Sources {
            files: cli.passphrase_files.clone(),
            env: cli.passphrase_env_for_automation,
        },
    };
    let result = match &cli.command {
        Command::Create(a) => commands::create(&mut env, a),
        Command::Append(a) => commands::append(&mut env, a),
        Command::List(a) => commands::list_cmd(&mut env, a),
        Command::Get(a) => commands::get(&mut env, a),
        Command::Search(a) => commands::search_cmd(&mut env, a),
        Command::DumpIndex(a) => commands::dump_index(&mut env, a),
        Command::Find(a) => commands::find_cmd(&mut env, a),
        Command::Comment(a) => commands::comment_cmd(&mut env, a),
        Command::Health(a) => commands::health_cmd(&mut env, a),
        Command::Snapshot(SnapshotCommand::List(a)) => commands::snapshot_list(&mut env, a),
        Command::Snapshot(SnapshotCommand::Retain(a)) => commands::snapshot_retain(&mut env, a),
        Command::Snapshot(SnapshotCommand::Expire(a)) => commands::snapshot_expire(&mut env, a),
        Command::Snapshot(SnapshotCommand::Release(a)) => commands::snapshot_release(&mut env, a),
        Command::Checkpoint(a) => commands::checkpoint(&mut env, a),
        Command::Rekey(a) => commands::rekey(&mut env, a),
        Command::Compact(a) => commands::compact_cmd(&mut env, a),
        Command::Migrate(a) => commands::migrate_cmd(&mut env, a),
        Command::Gc(GcCommand::Plan(a)) => commands::gc_plan(&mut env, a),
        Command::Gc(GcCommand::Apply(a)) => commands::gc_apply(&mut env, a),
        Command::Repair(RepairCommand::Plan(a)) => commands::repair_plan(&mut env, a),
        Command::Repair(RepairCommand::Apply(a)) => commands::repair_apply(&mut env, a),
        Command::Verify(a) => match &a.commit {
            Some(c) => commands::verify_commit_cmd(&mut env, &a.common, c),
            None => commands::verify_cmd(&mut env, &a.common, false),
        },
        Command::Fsck(a) => commands::verify_cmd(&mut env, a, true),
        Command::RestoreTest(a) => commands::restore_test(&mut env, a),
        other => Err(error_for(other)),
    };
    match result {
        Ok(code) => code,
        Err(e) => {
            render_error(&e, json, env.out, env.err);
            exit_code_for(e.code)
        }
    }
}
