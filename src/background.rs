// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

//! Results of tool calls that continue after the inline wait limit.
//!
//! A slow tool returns a pending answer with a task ID. This module keeps the result of
//! that task, so that the status tool can show it under the same task ID.

use serde::Serialize;
use serde_json::Value;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

/// Maximum number of tasks that the list keeps. The oldest task leaves first.
const TASK_LIMIT: usize = 20;

/// State and result of one tool call that continued in the background.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct BackgroundTask {
    /// Task ID that the pending answer of the tool gave.
    task_id: String,
    /// Name of the tool that started the task.
    tool: String,
    /// `running`, `done`, or `failed`.
    state: &'static str,
    /// Unix time in milliseconds when the task got its last state.
    updated_at: u64,
    /// Content blocks that the tool returns, when the task is done.
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    /// Error text, when the task failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

/// Shared list of the latest background tasks.
#[derive(Debug, Clone, Default)]
pub(crate) struct BackgroundTasks {
    /// Tasks in the order of their first record.
    tasks: Arc<Mutex<VecDeque<BackgroundTask>>>,
}

impl BackgroundTasks {
    /// Records that task `task_id` of `tool` continues, unless the task has a result already.
    pub(crate) fn mark_running(&self, task_id: &str, tool: &str) {
        self.record(new_task(task_id, tool, "running"), false);
    }

    /// Records the result or the error of task `task_id` of `tool`.
    pub(crate) fn finish(&self, task_id: &str, tool: &str, outcome: Result<Value, String>) {
        let task = match outcome {
            Ok(result) => BackgroundTask {
                result: Some(result),
                ..new_task(task_id, tool, "done")
            },
            Err(error) => BackgroundTask {
                error: Some(error),
                ..new_task(task_id, tool, "failed")
            },
        };
        self.record(task, true);
    }

    /// Returns the tasks, oldest first.
    pub(crate) fn list(&self) -> Vec<BackgroundTask> {
        let tasks = self.tasks.lock().unwrap_or_else(PoisonError::into_inner);
        tasks.iter().cloned().collect()
    }

    /// Adds `task` or, when `replace` is true, replaces the record with the same task ID.
    fn record(&self, task: BackgroundTask, replace: bool) {
        let mut tasks = self.tasks.lock().unwrap_or_else(PoisonError::into_inner);
        match tasks.iter_mut().find(|t| t.task_id == task.task_id) {
            Some(known) if replace => *known = task,
            Some(_) => {}
            None => {
                if tasks.len() >= TASK_LIMIT {
                    tasks.pop_front();
                }
                tasks.push_back(task);
            }
        }
    }
}

/// Builds a task record in `state` with the current time and no result.
fn new_task(task_id: &str, tool: &str, state: &'static str) -> BackgroundTask {
    BackgroundTask {
        task_id: task_id.to_string(),
        tool: tool.to_string(),
        state,
        updated_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX)),
        result: None,
        error: None,
    }
}
