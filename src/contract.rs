// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

//! Contract with the Google Flow Music front end, and the live `doctor` checks of it.
//!
//! Google Flow Music has no public API. The tools call the internal API of the web
//! application, and a front-end update can rename a route or change a response. This
//! module lists the routes and the response fields that the code relies on. `doctor`
//! compares them with the live site. The checks send only GET requests and one read-only
//! `POST /clips` request. They start no job and spend no credits.

use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

use crate::cli::check;
use crate::client::MusicClient;
use crate::engine::ChromeEngine;
use crate::producer::{SELECTED_MODEL, model_list};

/// Every internal API route that the code calls, below the `/__api` base.
///
/// `{}` marks one ID segment. The list has no query parts. `cargo xtask api-routes`
/// fails when this list and the routes in `src/` and `ts/` are not equal.
pub(crate) const API_ROUTES: &[&str] = &[
    "/billing/credits",
    "/billing/subscription",
    "/clips",
    "/clips/auth-user",
    "/clips/delete",
    "/clips/favorites",
    "/clips/{}",
    "/conversation",
    "/conversation/create",
    "/conversations",
    "/conversations/{}",
    "/conversations/{}/stop",
    "/download/audio/{}",
    "/image/upload",
    "/messages/{}/stream",
    "/models",
    "/music-video/get/{}",
    "/music-video/{}",
    "/music-video/{}/status",
    "/music-videos/get",
    "/playlists",
    "/playlists/add",
    "/playlists/clips/reorder",
    "/playlists/{}",
    "/playlists/{}/songs",
    "/producer/tool-call",
    "/producer/upload-audio",
    "/producer/upload-audio/{}/upload-check-status",
    "/recipes/create",
    "/space/{}",
    "/spaces/get",
    "/users/me",
    "/users/{}/playlists",
];

/// Route that the internal API does not have. Its status shows how the API answers a missing route.
const MISSING_ROUTE: &str = "/flow-music-mcp-doctor/no-such-route";

/// ID that replaces `{}` in a route probe. No record has this ID.
const PLACEHOLDER_ID: &str = "00000000-0000-0000-0000-000000000000";

/// Time limit for the probe of all routes.
const ROUTE_PROBE_TIMEOUT: Duration = Duration::from_secs(180);

/// JSON type that a response field must have.
#[derive(Debug, Clone, Copy)]
enum Kind {
    /// The field exists with any value.
    Present,
    /// The field is a string.
    Text,
    /// The field is an array.
    Array,
}

impl Kind {
    /// Returns the text that a report shows for this type.
    fn label(self) -> &'static str {
        match self {
            Self::Present => "present",
            Self::Text => "a string",
            Self::Array => "an array",
        }
    }
}

/// One response field that the code reads.
struct Field {
    /// JSON pointer of the field in the response body. The empty pointer is the body.
    pointer: &'static str,
    /// Type that the field must have.
    kind: Kind,
}

/// One read-only GET request and the response fields that the code reads from it.
struct FieldProbe {
    /// API path with its query. `{uid}` is the ID of the signed-in user.
    path: &'static str,
    /// Fields that the response must have.
    fields: &'static [Field],
}

/// Read-only list requests that `doctor` sends with the session.
const FIELD_PROBES: &[FieldProbe] = &[
    FieldProbe {
        path: "/billing/credits",
        fields: &[Field {
            pointer: "/data",
            kind: Kind::Present,
        }],
    },
    FieldProbe {
        path: "/billing/subscription",
        fields: &[Field {
            pointer: "/data",
            kind: Kind::Present,
        }],
    },
    FieldProbe {
        path: "/clips/favorites?limit=1&offset=0",
        fields: &[Field {
            pointer: "/clips",
            kind: Kind::Array,
        }],
    },
    FieldProbe {
        path: "/users/{uid}/playlists?favorites=false&public=false&offset=0&limit=1",
        fields: &[],
    },
    FieldProbe {
        path: "/spaces/get?offset=0&limit=1",
        fields: &[Field {
            pointer: "/data",
            kind: Kind::Array,
        }],
    },
    FieldProbe {
        path: "/music-videos/get?offset=0&limit=1",
        fields: &[],
    },
];

/// Fields of the `GET /users/me` response.
const USER_FIELDS: &[Field] = &[Field {
    pointer: "/id",
    kind: Kind::Text,
}];

/// Fields of the song list response.
const CLIP_LIST_FIELDS: &[Field] = &[Field {
    pointer: "/clips",
    kind: Kind::Array,
}];

/// Fields of one clip record.
const CLIP_FIELDS: &[Field] = &[
    Field {
        pointer: "/id",
        kind: Kind::Text,
    },
    Field {
        pointer: "/created_at",
        kind: Kind::Text,
    },
    Field {
        pointer: "/duration/status",
        kind: Kind::Text,
    },
];

/// Value of `/duration/status` in a clip record when the audio is complete.
const CLIP_COMPLETED: &str = "completed";

/// Fields that a clip record must have when its audio is complete. Jobs wait for them.
const COMPLETED_CLIP_FIELDS: &[Field] = &[Field {
    pointer: "/audio_url",
    kind: Kind::Text,
}];

/// Fields of the session list response.
const SESSION_LIST_FIELDS: &[Field] = &[Field {
    pointer: "",
    kind: Kind::Array,
}];

/// Fields of one session record.
const SESSION_FIELDS: &[Field] = &[
    Field {
        pointer: "/id",
        kind: Kind::Text,
    },
    Field {
        pointer: "/messages",
        kind: Kind::Array,
    },
];

/// Path of the song list probe.
const CLIP_LIST_PATH: &str =
    "/clips/auth-user?limit=1&offset=0&filter=generations&include_disliked=false";

/// Path of the session list probe.
const SESSION_LIST_PATH: &str = "/conversations?limit=1&offset=0";

/// Results of the signed-in probes.
#[derive(Default)]
struct FieldReport {
    /// Number of responses that match the contract.
    passed: usize,
    /// One text for each request or field that does not match.
    failures: Vec<String>,
    /// One text for each probe that had no record to read.
    skipped: Vec<String>,
}

impl FieldReport {
    /// Compares `body` with `fields` and records the result for `label`.
    fn compare(&mut self, label: &str, body: &Value, fields: &[Field]) {
        let before = self.failures.len();
        for field in fields {
            let found = body.pointer(field.pointer);
            let ok = match field.kind {
                Kind::Present => found.is_some(),
                Kind::Text => found.is_some_and(Value::is_string),
                Kind::Array => found.is_some_and(Value::is_array),
            };
            if !ok {
                let name = if field.pointer.is_empty() {
                    "the body"
                } else {
                    field.pointer
                };
                let actual = match found {
                    None => "is missing".to_string(),
                    Some(v) => format!("is {}", json_type(v)),
                };
                self.failures.push(format!(
                    "{label}: {name} must be {}, but it {actual}",
                    field.kind.label()
                ));
            }
        }
        if self.failures.len() == before {
            self.passed += 1;
        }
    }

    /// Returns the `id` of the first record in the list at `pointer` in `body`.
    ///
    /// Records a skipped probe when the list is empty, and a failure when the first record
    /// has no string `id`. A list that is missing is a failure that `compare` records.
    fn first_id(&mut self, body: Option<&Value>, pointer: &str, what: &str) -> Option<String> {
        let first = body?.pointer(pointer)?.as_array()?.first();
        let Some(first) = first else {
            self.skipped.push(format!("{what} record (no {what})"));
            return None;
        };
        let id = first.get("id").and_then(Value::as_str);
        if id.is_none() {
            self.failures.push(format!(
                "{what} list: the first record must have a string /id"
            ));
        }
        id.map(str::to_string)
    }

    /// Sends GET `path`, compares the response with `fields`, and returns the body.
    async fn get(&mut self, client: &MusicClient, path: &str, fields: &[Field]) -> Option<Value> {
        let label = format!("GET {}", path.split('?').next().unwrap_or(path));
        match client.get(path).await {
            Ok(body) => {
                self.compare(&label, &body, fields);
                Some(body)
            }
            Err(e) => {
                self.failures.push(format!("{label}: {e:#}"));
                None
            }
        }
    }
}

/// Returns the JSON type name of `value`.
fn json_type(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}

/// Returns the string at `pointer` in `body`.
fn text_at(body: Option<&Value>, pointer: &str) -> Option<String> {
    body?.pointer(pointer)?.as_str().map(str::to_string)
}

/// Checks that each route in `API_ROUTES` exists on the live site. Sign-in is not necessary.
///
/// The page sends one GET request without credentials to each route. A route that exists
/// answers with a status such as 401 or 405. The check fails when a route answers with the
/// same status as a route that does not exist. A route with an ID segment is an exception:
/// there, that status can also mean that no record has the probe ID, so the check only
/// reports the route as not confirmed.
pub(crate) async fn check_routes(engine: &ChromeEngine) -> Value {
    const NAME: &str = "api-routes";
    if let Err(e) = engine.ensure_app_page().await {
        return check(NAME, "fail", format!("{e:#}"));
    }
    let mut paths = vec![MISSING_ROUTE.to_string()];
    paths.extend(API_ROUTES.iter().map(|r| r.replace("{}", PLACEHOLDER_ID)));
    let statuses: Vec<u64> = match engine
        .call_runtime("probeRoutes", json!([paths]), ROUTE_PROBE_TIMEOUT)
        .await
    {
        Ok(Value::Array(list)) if list.len() == paths.len() => {
            list.iter().map(|v| v.as_u64().unwrap_or(0)).collect()
        }
        Ok(other) => {
            return check(
                NAME,
                "fail",
                format!("The route probe returned an unexpected result: {other}"),
            );
        }
        Err(e) => return check(NAME, "fail", format!("{e:#}")),
    };
    let missing_status = statuses.first().copied().unwrap_or(0);
    let total = API_ROUTES.len();
    let unreachable = statuses.iter().filter(|s| **s == 0).count();
    if unreachable == statuses.len() {
        return check(
            NAME,
            "fail",
            "No request reached the Google Flow Music API; the API base path or the network changed",
        );
    }
    if missing_status == 0 {
        return check(
            NAME,
            "fail",
            "The control request to a route that does not exist got no response; the route check did not complete",
        );
    }
    let like_missing: Vec<(&str, u64)> = API_ROUTES
        .iter()
        .zip(statuses.iter().skip(1))
        .filter(|(_, status)| **status == missing_status || **status == 0)
        .map(|(route, status)| (*route, *status))
        .collect();
    let no_response: Vec<&str> = like_missing
        .iter()
        .filter(|(_, status)| *status == 0)
        .map(|(route, _)| *route)
        .collect();
    if !no_response.is_empty() {
        return check(
            NAME,
            "fail",
            format!(
                "{} of {total} route requests got no response, so the route check did not complete: {}",
                no_response.len(),
                no_response.join(", ")
            ),
        );
    }
    if like_missing.len() == total {
        return check(
            NAME,
            "warn",
            format!(
                "Without sign-in, the API answers each route with HTTP {missing_status}, the same as a missing route; sign in and read the api-fields check"
            ),
        );
    }
    let describe = |items: &[&(&str, u64)]| {
        items
            .iter()
            .map(|(route, status)| format!("{route} (HTTP {status})"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let (unconfirmed, gone): (Vec<_>, Vec<_>) = like_missing
        .iter()
        .partition(|(route, _)| route.contains("{}"));
    let note = if unconfirmed.is_empty() {
        String::new()
    } else {
        format!(
            "; not confirmed, because the status can also mean that no record has the probe ID: {}",
            describe(&unconfirmed)
        )
    };
    if gone.is_empty() {
        return check(
            NAME,
            "ok",
            format!(
                "{} of {total} API routes exist (a missing route returns HTTP {missing_status}){note}",
                total - unconfirmed.len()
            ),
        );
    }
    check(
        NAME,
        "fail",
        format!(
            "{} of {total} API routes answer like a missing route (HTTP {missing_status}): {}{note}",
            gone.len(),
            describe(&gone)
        ),
    )
}

/// Checks the response fields that the code reads, with the session of the signed-in user.
///
/// The check reads the account, one song, one session, and the first page of each list. It
/// changes no record and starts no job.
pub(crate) async fn check_fields(engine: &Arc<ChromeEngine>) -> Value {
    const NAME: &str = "api-fields";
    let client = MusicClient::new(Arc::clone(engine));
    let mut report = FieldReport::default();

    let me = report.get(&client, "/users/me", USER_FIELDS).await;
    let uid = text_at(me.as_ref(), "/id");
    for probe in FIELD_PROBES {
        let path = match (probe.path.contains("{uid}"), &uid) {
            (false, _) => probe.path.to_string(),
            (true, Some(uid)) => probe.path.replace("{uid}", uid),
            (true, None) => continue,
        };
        report.get(&client, &path, probe.fields).await;
    }

    let clips = report.get(&client, CLIP_LIST_PATH, CLIP_LIST_FIELDS).await;
    if let Some(id) = report.first_id(clips.as_ref(), "/clips", "song") {
        match client.post("/clips", json!({ "clip_ids": [id] })).await {
            Ok(body) => {
                let record = body
                    .get("clips")
                    .and_then(|m| m.get(&id))
                    .cloned()
                    .unwrap_or(Value::Null);
                report.compare("POST /clips: /clips/<id>", &record, CLIP_FIELDS);
                match text_at(Some(&record), "/duration/status").as_deref() {
                    Some(CLIP_COMPLETED) => report.compare(
                        "POST /clips: completed /clips/<id>",
                        &record,
                        COMPLETED_CLIP_FIELDS,
                    ),
                    Some(status) => report
                        .skipped
                        .push(format!("audio URL (the newest song has status '{status}')")),
                    None => {}
                }
            }
            Err(e) => report.failures.push(format!("POST /clips: {e:#}")),
        }
    }

    let sessions = report
        .get(&client, SESSION_LIST_PATH, SESSION_LIST_FIELDS)
        .await;
    if let Some(id) = report.first_id(sessions.as_ref(), "", "session") {
        report
            .get(&client, &format!("/conversations/{id}"), SESSION_FIELDS)
            .await;
    }

    let skipped = if report.skipped.is_empty() {
        String::new()
    } else {
        format!("; not checked: {}", report.skipped.join(", "))
    };
    if report.failures.is_empty() {
        return check(
            NAME,
            "ok",
            format!(
                "{} API responses have the expected fields{skipped}",
                report.passed
            ),
        );
    }
    check(
        NAME,
        "fail",
        format!(
            "{} API response problem(s): {}{skipped}",
            report.failures.len(),
            report.failures.join("; ")
        ),
    )
}

/// Collects the name and the default mark of each model record in `value`.
///
/// A model record is an object with a `public_name` string. The page sends this name as the
/// selected model. The search reads nested objects and arrays, because the response layout
/// is not a part of the contract.
fn collect_models(value: &Value, found: &mut Vec<(String, bool)>) {
    match value {
        Value::Object(record) => {
            if let Some(name) = record.get("public_name").and_then(Value::as_str) {
                let is_default = record.get("is_default").and_then(Value::as_bool) == Some(true);
                found.push((name.to_string(), is_default));
                return;
            }
            for child in record.values() {
                collect_models(child, found);
            }
        }
        Value::Array(items) => {
            for child in items {
                collect_models(child, found);
            }
        }
        _ => {}
    }
}

/// Compares the model name that each Producer request sends with the model list of the live site.
///
/// The check reads the model list with the session of the signed-in user. It changes no record
/// and starts no job. It fails when the list does not hold `SELECTED_MODEL`, and it warns when
/// the page has a different default model.
pub(crate) async fn check_model(engine: &Arc<ChromeEngine>) -> Value {
    const NAME: &str = "api-model";
    let client = MusicClient::new(Arc::clone(engine));
    let body = match model_list(&client).await {
        Ok(body) => body,
        Err(e) => return check(NAME, "fail", format!("GET /models: {e:#}")),
    };
    let mut models = Vec::new();
    collect_models(&body, &mut models);
    if models.is_empty() {
        return check(
            NAME,
            "warn",
            format!(
                "GET /models shows no record with a `public_name`; the check cannot find the model '{SELECTED_MODEL}'"
            ),
        );
    }
    let names = models
        .iter()
        .map(|(name, _)| name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    if !models.iter().any(|(name, _)| name == SELECTED_MODEL) {
        return check(
            NAME,
            "fail",
            format!(
                "The model list does not hold '{SELECTED_MODEL}', the model that each Producer request names; models: {names}"
            ),
        );
    }
    match models.iter().find(|(_, is_default)| *is_default) {
        Some((default, _)) if default != SELECTED_MODEL => check(
            NAME,
            "warn",
            format!(
                "The default model of the page is '{default}'; Producer requests name '{SELECTED_MODEL}'; models: {names}"
            ),
        ),
        _ => check(
            NAME,
            "ok",
            format!("The model list holds '{SELECTED_MODEL}'; models: {names}"),
        ),
    }
}
