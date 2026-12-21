// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

//! Live `doctor` checks of the contract with the Google Flow Music front end.
//!
//! The browser runtime holds the internal API routes and the response fields that it reads, and
//! it compares them with the live site. The checks send only read-only requests. They start no
//! job and spend no credits. This module calls the runtime and checks the shape of its answer.

use serde_json::{Value, json};
use std::time::Duration;

use crate::cli::check;
use crate::client::check_schema;
use crate::engine::ChromeEngine;

/// Names of the contract checks that the runtime gives.
pub(crate) const CONTRACT_CHECKS: [&str; 3] = ["api-routes", "api-fields", "api-model"];

/// Time limit of all contract checks.
const DOCTOR_TIMEOUT: Duration = Duration::from_secs(300);

/// Statuses that a check can have.
const STATUSES: [&str; 4] = ["ok", "warn", "fail", "skip"];

/// Returns one `fail` result for each contract check, with `detail` as the reason.
fn all_failed(detail: &str) -> Vec<Value> {
    CONTRACT_CHECKS
        .iter()
        .map(|name| check(name, "fail", detail))
        .collect()
}

/// Converts one check of the runtime into a doctor check.
fn convert(raw: &Value) -> Value {
    let text = |key: &str| raw.get(key).and_then(Value::as_str).unwrap_or("");
    let name = Some(text("name"))
        .filter(|n| !n.is_empty())
        .unwrap_or("api-contract");
    let status = text("status");
    if STATUSES.contains(&status) {
        check(name, status, text("detail"))
    } else {
        check(
            name,
            "fail",
            format!("The browser runtime gave the unknown status '{status}'"),
        )
    }
}

/// Runs the contract checks of the browser runtime. `signed_in` turns on the session checks.
pub(crate) async fn check_contract(engine: &ChromeEngine, signed_in: bool) -> Vec<Value> {
    if let Err(e) = engine.ensure_app_page().await {
        return all_failed(&format!("{e:#}"));
    }
    let res = match engine
        .call_runtime(
            "musicDoctor",
            json!([{ "signed_in": signed_in }]),
            DOCTOR_TIMEOUT,
        )
        .await
    {
        Ok(res) => res,
        Err(e) => return all_failed(&format!("{e:#}")),
    };
    if let Err(e) = check_schema(&res) {
        return all_failed(&format!("{e:#}"));
    }
    match res.get("checks").and_then(Value::as_array) {
        Some(list) if !list.is_empty() => list.iter().map(convert).collect(),
        _ => all_failed("The browser runtime returned no contract checks"),
    }
}
