// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

//! Offline check that `API_ROUTES` in `ts/contract.ts` lists every internal API route that
//! the browser runtime calls, and no other route, and that `src/` calls no route.
//!
//! `flow-music-mcp doctor` probes each route in `API_ROUTES` on the live site. This check keeps
//! that list equal to the routes in the code, so that the live probe covers each route that a
//! tool can call. The routes belong in the runtime, so that a new runtime package can follow a
//! front-end change.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use crate::lexer::{TokenKind, lex_rust};
use crate::workspace::{WorkspaceFiles, rel_display};

/// Path of the contract module, relative to the workspace root.
const CONTRACT_FILE: &str = "ts/contract.ts";

/// Name of the route list constant in the contract module.
const ROUTES_CONST: &str = "API_ROUTES";

/// Names of the calls whose string arguments are internal API routes.
///
/// `get`, `post`, `api`, `upload`, and `fetch_binary` are `MusicClient` methods. `Api` is the
/// `DownloadSource::Api` variant. `format` covers a route that the code builds before the call.
const ROUTE_CALLEES: &[&str] = &[
    "get",
    "post",
    "api",
    "upload",
    "fetch_binary",
    "Api",
    "format",
];

/// Prefix of the API base constant in TypeScript template literals.
const TS_API_BASE: &str = "${API_BASE}";

/// One route that the code uses, with the place of its first use.
struct RouteUse {
    /// Normalized route template.
    route: String,
    /// File and line of the first use.
    place: String,
}

/// Normalizes a route: removes the query part and replaces each `{...}` placeholder with `{}`.
fn normalize_route(raw: &str) -> String {
    let route = raw.split('?').next().unwrap_or(raw);
    let mut out = String::with_capacity(route.len());
    let mut depth = 0usize;
    for ch in route.chars() {
        match ch {
            '{' => {
                if depth == 0 {
                    out.push_str("{}");
                }
                depth += 1;
            }
            '}' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out
}

/// Returns `true` when `text` starts like an API route: `/` and then a lowercase ASCII letter.
fn looks_like_route(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next() == Some('/') && chars.next().is_some_and(|c| c.is_ascii_lowercase())
}

/// Collects route literals from Rust source: string literals that start with `/` and are
/// direct arguments of a call in `ROUTE_CALLEES`.
fn rust_routes(src: &str, file: &str, out: &mut Vec<RouteUse>) {
    let tokens = lex_rust(src).tokens;
    let mut frames: Vec<String> = Vec::new();
    for (idx, tok) in tokens.iter().enumerate() {
        match (tok.kind, tok.text.as_str()) {
            (TokenKind::Punct, "(") => {
                let prev = idx.checked_sub(1).and_then(|i| tokens.get(i));
                let callee = match prev {
                    Some(p) if p.kind == TokenKind::Ident => p.text.clone(),
                    Some(p) if p.kind == TokenKind::Punct && p.text == "!" => idx
                        .checked_sub(2)
                        .and_then(|i| tokens.get(i))
                        .filter(|t| t.kind == TokenKind::Ident)
                        .map(|t| t.text.clone())
                        .unwrap_or_default(),
                    _ => String::new(),
                };
                frames.push(callee);
            }
            (TokenKind::Punct, "[" | "{") => frames.push(tok.text.clone()),
            (TokenKind::Punct, ")" | "]" | "}") => {
                frames.pop();
            }
            (TokenKind::Literal, text) if looks_like_route(text) => {
                let in_route_call = frames
                    .last()
                    .is_some_and(|callee| ROUTE_CALLEES.contains(&callee.as_str()));
                if in_route_call {
                    out.push(RouteUse {
                        route: normalize_route(text),
                        place: format!("{file}:{}", tok.line),
                    });
                }
            }
            _ => {}
        }
    }
}

/// Collects route literals from TypeScript source: double-quoted strings and template literals
/// that start with `/`, and template literals that start with `${API_BASE}/`. Comments are
/// skipped. In a template literal, each `${...}` part is an ID segment.
fn ts_routes(src: &str, file: &str, out: &mut Vec<RouteUse>) {
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0usize;
    let mut line = 1usize;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c == '\n' {
            line += 1;
            i += 1;
        } else if c == '/' && next == Some('/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && next == Some('*') {
            i += 2;
            while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                if chars[i] == '\n' {
                    line += 1;
                }
                i += 1;
            }
            i += 2;
        } else if matches!(c, '"' | '\'' | '`') {
            let start_line = line;
            let mut j = i + 1;
            let mut text = String::new();
            while j < chars.len() && chars[j] != c {
                if chars[j] == '\\' {
                    j += 1;
                }
                if let Some(&ch) = chars.get(j) {
                    if ch == '\n' {
                        line += 1;
                    }
                    text.push(ch);
                }
                j += 1;
            }
            i = j + 1;
            let raw = if c == '`' {
                Some(
                    text.strip_prefix(TS_API_BASE)
                        .unwrap_or(&text)
                        .replace("${", "{"),
                )
            } else if c == '"' {
                Some(text)
            } else {
                None
            };
            if let Some(raw) = raw.filter(|r| looks_like_route(r)) {
                out.push(RouteUse {
                    route: normalize_route(&raw),
                    place: format!("{file}:{start_line}"),
                });
            }
        } else {
            i += 1;
        }
    }
}

/// Reads the double-quoted strings of `API_ROUTES` from the TypeScript contract module.
fn contract_routes(src: &str) -> Option<Vec<String>> {
    let start = src.find(ROUTES_CONST)?;
    let rest = &src[start..];
    let end = rest.find("];")?;
    Some(
        rest[..end]
            .split('"')
            .skip(1)
            .step_by(2)
            .map(str::to_string)
            .collect(),
    )
}

/// Compares `API_ROUTES` with the routes that the TypeScript sources use, and fails for each
/// route in the Rust sources.
pub(crate) fn check_api_routes(root: &Path, files: &WorkspaceFiles) -> Vec<String> {
    let mut errors = Vec::new();
    let contract_path = root.join(CONTRACT_FILE);
    let declared = match fs::read_to_string(&contract_path)
        .ok()
        .and_then(|s| contract_routes(&s))
    {
        Some(list) => list,
        None => {
            return vec![format!(
                "{CONTRACT_FILE}: cannot read the `{ROUTES_CONST}` list"
            )];
        }
    };
    let mut declared_set = BTreeSet::new();
    for route in &declared {
        if normalize_route(route) != *route || !looks_like_route(route) {
            errors.push(format!(
                "{CONTRACT_FILE}: route '{route}' must start with '/', use '{{}}' for each ID, and have no query"
            ));
        }
        if !declared_set.insert(route.clone()) {
            errors.push(format!(
                "{CONTRACT_FILE}: route '{route}' occurs more than once"
            ));
        }
    }

    let mut in_rust = Vec::new();
    for path in &files.rust_files {
        let rel = rel_display(root, path);
        if !rel.starts_with("src/") {
            continue;
        }
        if let Ok(src) = fs::read_to_string(path) {
            rust_routes(&src, &rel, &mut in_rust);
        }
    }
    for item in &in_rust {
        errors.push(format!(
            "{}: API route '{}' in Rust; put the route into the browser runtime in ts/",
            item.place, item.route
        ));
    }
    let mut used = Vec::new();
    for path in &files.ts_files {
        let rel = rel_display(root, path);
        if rel == CONTRACT_FILE {
            continue;
        }
        if let Ok(src) = fs::read_to_string(path) {
            ts_routes(&src, &rel, &mut used);
        }
    }

    let mut used_set = BTreeSet::new();
    for item in &used {
        if used_set.insert(item.route.clone()) && !declared_set.contains(&item.route) {
            errors.push(format!(
                "{}: API route '{}' is not in `{ROUTES_CONST}` in {CONTRACT_FILE}; add it so that `doctor` probes it",
                item.place, item.route
            ));
        }
    }
    for route in declared_set.difference(&used_set) {
        errors.push(format!(
            "{CONTRACT_FILE}: route '{route}' is in `{ROUTES_CONST}`, but no code calls it; remove it"
        ));
    }
    errors
}
