use std::process::ExitCode;

use axle_engine::Failed;
use axle_engine::edits::Change;
use axle_ui::BOLD;
use serde_json::json;

pub(crate) const CANCELLED: u8 = 130;
pub(crate) const NOT_WRITTEN: &str = "Nothing was written, because of --dry-run.";

pub(crate) fn counted(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}

pub(crate) fn joined_or(items: &[String], empty: &str) -> String {
    if items.is_empty() {
        empty.to_owned()
    } else {
        items.join(", ")
    }
}

pub(crate) fn diffs(changes: &[Change]) -> Vec<String> {
    changes
        .iter()
        .map(|change| change.diff().trim_end().to_owned())
        .collect()
}

pub(crate) fn edited(changes: &[Change]) -> Vec<String> {
    changes
        .iter()
        .map(|change| {
            let done = if change.before.is_some() {
                "Updated"
            } else {
                "Created"
            };
            format!("{done} {BOLD}{}{BOLD:#}", change.file)
        })
        .collect()
}

pub(crate) fn finish(shown: Result<String, Failed>, json: bool) -> ExitCode {
    match shown {
        Ok(text) => {
            axle_ui::line(&text);
            ExitCode::SUCCESS
        }
        Err(failed) => {
            if json {
                json_error(None, None, failed.code, &failed.message, &failed.hint);
            } else {
                axle_ui::error(&failed.message, &failed.hint);
            }
            ExitCode::FAILURE
        }
    }
}

pub(crate) fn json_error(
    file: Option<&str>,
    location: Option<(usize, usize)>,
    code: &str,
    message: &str,
    hint: &str,
) {
    let (line, column) = location.unzip();
    let report = json!({
        "formatVersion": crate::FORMAT_VERSION,
        "error": {
            "file": file,
            "line": line,
            "column": column,
            "code": code,
            "message": message,
            "hint": hint,
        }
    });
    axle_ui::line(&format!("{report:#}"));
}
