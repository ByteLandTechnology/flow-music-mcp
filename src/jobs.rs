// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

//! Runs one music job through the browser runtime, one bounded step at a time.
//!
//! The browser runtime knows the Google Flow Music API: the routes, the Producer tools, the
//! stream events, and the states of clips and videos. It gives the job state back after each
//! step, and this module gives the state to the next step without reading it. This module keeps
//! the rules that a runtime package must not change:
//!
//! - A step that can start a job or spend credits does not run again after an error, unless the
//!   runtime reports that it sent no request.
//! - The job has a time limit. After the limit the result is unknown.
//! - Downloads use the checks of [`crate::download`].

use anyhow::Result;
use serde_json::{Map, Value, json};
use tokio::time::{Duration, Instant};

use crate::client::{MusicClient, RESULT_SCHEMA, check_schema, runtime_error};
use crate::db::MusicDb;
use crate::download::{download_items, item_count};
use crate::queue::{JobEvent, JobResult, ProgressCallback};

/// Time limit of one runtime step call. The runtime keeps each step below 40 seconds.
const STEP_TIMEOUT: Duration = Duration::from_secs(90);

/// Time limit of the first step call. For an upload, the first step sends the file.
const FIRST_STEP_TIMEOUT: Duration = Duration::from_secs(330);

/// Shortest pause between steps that a runtime can ask for.
const MIN_POLL: Duration = Duration::from_millis(250);

/// Longest pause between steps that a runtime can ask for.
const MAX_POLL: Duration = Duration::from_secs(5);

/// Number of attempts of one step that only reads, before the job fails.
const READ_ATTEMPTS: u32 = 4;

/// Pause between the attempts of a failed step.
const RETRY_PAUSE: Duration = Duration::from_secs(3);

/// Default time limit of a job.
pub(crate) const JOB_TIMEOUT: Duration = Duration::from_secs(30 * 60);

/// Text after an error of a step that can have started the job.
const MAYBE_STARTED: &str = "The request can have reached Google Flow Music, so the job can run on the server; read music_songs or music_sessions before you run the job again";

/// Output of a finished job, before the downloads.
pub(crate) struct JobOutput {
    /// Result for the caller.
    pub(crate) result: Value,
    /// IDs that the job made.
    pub(crate) created: Vec<String>,
    /// Files that the runtime found for download.
    pub(crate) downloads: Vec<Value>,
    /// Files that the runtime could not find.
    pub(crate) download_errors: Vec<String>,
}

/// Returns the strings of the array `key` in `res`.
fn strings(res: &Value, key: &str) -> Vec<String> {
    res.get(key)
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// Returns the pause before the next step that `res` asks for, inside the allowed range.
fn poll_interval(res: &Value) -> Duration {
    res.get("poll_ms")
        .and_then(Value::as_u64)
        .map(Duration::from_millis)
        .unwrap_or(MIN_POLL)
        .clamp(MIN_POLL, MAX_POLL)
}

/// Sends new progress and session values of `res` to the queue.
struct Reporter<'a> {
    /// Queue callback.
    progress: &'a ProgressCallback,
    /// Last progress text.
    text: Option<String>,
    /// Last session ID.
    session: Option<String>,
}

impl Reporter<'_> {
    /// Reports the values of `res` that changed.
    fn report(&mut self, res: &Value) {
        let text = res.get("progress").and_then(Value::as_str);
        if let Some(text) = text.filter(|t| self.text.as_deref() != Some(*t)) {
            self.text = Some(text.to_string());
            (self.progress)(JobEvent::Progress(text.to_string()));
        }
        let session = res.get("session_id").and_then(Value::as_str);
        if let Some(id) = session.filter(|s| !s.is_empty() && self.session.as_deref() != Some(*s)) {
            self.session = Some(id.to_string());
            (self.progress)(JobEvent::Conversation(id.to_string()));
        }
    }
}

/// Runs the job `kind` with the tool parameters `input` until it is done.
///
/// The first step can start the job, thus it never runs again after an error.
pub(crate) async fn run_job(
    client: &MusicClient,
    kind: &str,
    input: Value,
    timeout: Duration,
    progress: &ProgressCallback,
) -> Result<JobOutput> {
    let deadline = Instant::now() + timeout;
    let mut first_input = Some(input);
    let mut state: Option<Value> = None;
    let mut submits = true;
    let mut failures = 0u32;
    let mut reporter = Reporter {
        progress,
        text: None,
        session: None,
    };
    loop {
        let step_timeout = if state.is_none() {
            FIRST_STEP_TIMEOUT
        } else {
            STEP_TIMEOUT
        };
        let request = match &state {
            None => json!({
                "schema": RESULT_SCHEMA,
                "kind": kind,
                "input": first_input.take().unwrap_or(Value::Null),
            }),
            Some(data) => json!({ "schema": RESULT_SCHEMA, "state": data }),
        };
        let res = match client
            .call("musicJobStep", json!([request]), step_timeout)
            .await
        {
            Ok(res) => res,
            Err(e) if submits => return Err(e.context(MAYBE_STARTED)),
            Err(_) if failures + 1 < READ_ATTEMPTS => {
                failures += 1;
                tokio::time::sleep(RETRY_PAUSE).await;
                continue;
            }
            Err(e) => return Err(e.context("The browser runtime step failed")),
        };
        check_schema(&res)?;
        reporter.report(&res);
        match res.get("state").and_then(Value::as_str) {
            Some("done") => {
                return Ok(JobOutput {
                    result: res.get("result").cloned().unwrap_or(Value::Null),
                    created: strings(&res, "created"),
                    downloads: res
                        .get("downloads")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default(),
                    download_errors: strings(&res, "download_errors"),
                });
            }
            Some("pending") => {
                let data = res
                    .get("data")
                    .filter(|d| d.is_object())
                    .cloned()
                    .ok_or_else(|| anyhow::anyhow!("The browser runtime returned no job state"))?;
                state = Some(data);
                // A runtime that does not say so can start a job in the next step.
                submits = res.get("submits_next").and_then(Value::as_bool) != Some(false);
                failures = 0;
                tokio::time::sleep(poll_interval(&res)).await;
            }
            Some("failed") => {
                let sent = res.get("sent").and_then(Value::as_bool) != Some(false);
                let retryable = res.get("retryable").and_then(Value::as_bool) == Some(true);
                let can_retry = retryable && (!submits || !sent) && state.is_some();
                if can_retry && failures + 1 < READ_ATTEMPTS && Instant::now() < deadline {
                    failures += 1;
                    tokio::time::sleep(RETRY_PAUSE).await;
                    continue;
                }
                let confirmed = res.get("confirmed").and_then(Value::as_bool) == Some(true);
                if submits && sent && !confirmed {
                    anyhow::bail!("{}. {MAYBE_STARTED}", runtime_error(&res));
                }
                anyhow::bail!("{}", runtime_error(&res));
            }
            other => anyhow::bail!(
                "outcome_unknown: The browser runtime returned the job state {:?}. {MAYBE_STARTED}",
                other
            ),
        }
        if Instant::now() >= deadline {
            anyhow::bail!(
                "outcome_unknown: Timed out after {} s waiting for Google Flow Music ({}). The job can still finish on the server.",
                timeout.as_secs(),
                reporter.text.as_deref().unwrap_or("no progress")
            );
        }
    }
}

/// Downloads the files of a finished job and builds the job result.
///
/// A failed download does not fail the job: its error text goes into `download_errors`.
pub(crate) async fn finish_job(
    client: &MusicClient,
    db: &MusicDb,
    out: JobOutput,
    progress: &ProgressCallback,
) -> JobResult {
    let mut result = JobResult {
        created: out.created,
        ..JobResult::default()
    };
    let mut errors = out.download_errors;
    if !out.downloads.is_empty() {
        progress(JobEvent::Progress(format!(
            "downloading {}",
            item_count(out.downloads.len())
        )));
        let batch = download_items(client, db, &out.downloads).await;
        result.files = batch.files;
        result.resources = batch.resources;
        errors.extend(batch.errors);
    }
    let mut payload = match out.result {
        Value::Object(map) => map,
        Value::Null => Map::new(),
        other => {
            let mut map = Map::new();
            map.insert("result".to_string(), other);
            map
        }
    };
    if !errors.is_empty() {
        progress(JobEvent::Progress(format!(
            "completed with download error(s): {}",
            errors.join(" | ")
        )));
        payload.insert("download_errors".to_string(), json!(errors));
    }
    result.result = Some(Value::Object(payload));
    result
}

/// Runs the job `kind` and downloads its files.
pub(crate) async fn run_and_finish(
    client: &MusicClient,
    db: &MusicDb,
    kind: &str,
    input: Value,
    timeout: Duration,
    progress: ProgressCallback,
) -> Result<JobResult> {
    let out = run_job(client, kind, input, timeout, &progress).await?;
    Ok(finish_job(client, db, out, &progress).await)
}
