// Copyright 2026 ByteLand Technology Limited
// SPDX-License-Identifier: MIT

// Live checks of the front-end contract for `flow-music-mcp doctor`.
//
// The checks send only GET requests and one read-only `POST /clips` request. They start no job,
// change no record, and spend no credits.

import { probeRoutes } from "./api";
import {
  API_ROUTES,
  CLIP_FIELDS,
  CLIP_LIST_FIELDS,
  CLIP_LIST_PATH,
  COMPLETED_CLIP_FIELDS,
  FIELD_PROBES,
  MISSING_ROUTE,
  PLACEHOLDER_ID,
  SESSION_FIELDS,
  SESSION_LIST_FIELDS,
  SESSION_LIST_PATH,
  USER_FIELDS,
  type Field,
} from "./contract";
import { get, post } from "./music_http";
import { collectModels, defaultModel, songTools } from "./music_models";
import { asFailure, obj, SCHEMA } from "./music_protocol";

/** One check result. */
interface Check {
  /** Check name. */
  name: string;
  /** `ok`, `warn`, `fail`, or `skip`. */
  status: string;
  /** Text for the user. */
  detail: string;
}

/** Request of `musicDoctor`. */
export interface DoctorRequest {
  /** True when the page has a confirmed session. */
  signed_in?: boolean;
}

/** Returns the value at the dotted `path` of `body`. The empty path is the body. */
function at(body: unknown, path: string): unknown {
  if (path === "") return body;
  let value: unknown = body;
  for (const key of path.split(".")) {
    if (typeof value !== "object" || value === null || Array.isArray(value)) return undefined;
    value = (value as Record<string, unknown>)[key];
  }
  return value;
}

/** Returns the JSON type name of `value`. */
function jsonType(value: unknown): string {
  if (value === null) return "null";
  if (Array.isArray(value)) return "an array";
  return { boolean: "a boolean", number: "a number", string: "a string", object: "an object" }[
    typeof value as "boolean" | "number" | "string" | "object"
  ] ?? typeof value;
}

/** Collects the results of the signed-in probes. */
class FieldReport {
  /** Number of responses that match the contract. */
  passed = 0;
  /** One text for each request or field that does not match. */
  failures: string[] = [];
  /** One text for each probe that had no record to read. */
  skipped: string[] = [];

  /** Compares `body` with `fields` and records the result for `label`. */
  compare(label: string, body: unknown, fields: Field[]): void {
    const before = this.failures.length;
    for (const [path, kind] of fields) {
      const found = at(body, path);
      const ok =
        kind === "present" ? found !== undefined : kind === "text" ? typeof found === "string" : Array.isArray(found);
      if (!ok) {
        const label2 = { present: "present", text: "a string", array: "an array" }[kind];
        const actual = found === undefined ? "is missing" : `is ${jsonType(found)}`;
        this.failures.push(`${label}: ${path || "the body"} must be ${label2}, but it ${actual}`);
      }
    }
    if (this.failures.length === before) this.passed += 1;
  }

  /** Returns the `id` of the first record of the list at `path` in `body`. */
  firstId(body: unknown, path: string, what: string): string | null {
    const list = at(body, path);
    if (!Array.isArray(list)) return null;
    if (list.length === 0) {
      this.skipped.push(`${what} record (no ${what})`);
      return null;
    }
    const id = obj(list[0]).id;
    if (typeof id !== "string") {
      this.failures.push(`${what} list: the first record must have a string id`);
      return null;
    }
    return id;
  }

  /** Sends GET `path`, compares the response with `fields`, and returns the body. */
  async get(path: string, fields: Field[]): Promise<unknown> {
    const label = `GET ${path.split("?")[0]}`;
    try {
      const body = await get(path);
      this.compare(label, body, fields);
      return body;
    } catch (err) {
      this.failures.push(`${label}: ${asFailure(err).message}`);
      return undefined;
    }
  }
}

/** Checks that each route of `API_ROUTES` exists on the live site. Sign-in is not necessary. */
async function checkRoutes(): Promise<Check> {
  const name = "api-routes";
  const statuses = await probeRoutes([MISSING_ROUTE, ...API_ROUTES.map((r) => r.replaceAll("{}", PLACEHOLDER_ID))]);
  const missing = statuses[0] ?? 0;
  const total = API_ROUTES.length;
  if (statuses.every((s) => s === 0)) {
    return { name, status: "fail", detail: "No request reached the Google Flow Music API; the API base path or the network changed" };
  }
  if (missing === 0) {
    return {
      name,
      status: "fail",
      detail: "The control request to a route that does not exist got no response; the route check did not complete",
    };
  }
  const likeMissing = API_ROUTES.map((route, i) => [route, statuses[i + 1] ?? 0] as const).filter(
    ([, s]) => s === missing || s === 0,
  );
  const noResponse = likeMissing.filter(([, s]) => s === 0).map(([r]) => r);
  if (noResponse.length > 0) {
    return {
      name,
      status: "fail",
      detail: `${noResponse.length} of ${total} route requests got no response, so the route check did not complete: ${noResponse.join(", ")}`,
    };
  }
  if (likeMissing.length === total) {
    return {
      name,
      status: "warn",
      detail: `Without sign-in, the API answers each route with HTTP ${missing}, the same as a missing route; sign in and read the api-fields check`,
    };
  }
  const describe = (items: (readonly [string, number])[]) => items.map(([r, s]) => `${r} (HTTP ${s})`).join(", ");
  const unconfirmed = likeMissing.filter(([r]) => r.includes("{}"));
  const gone = likeMissing.filter(([r]) => !r.includes("{}"));
  const note = unconfirmed.length
    ? `; not confirmed, because the status can also mean that no record has the probe ID: ${describe(unconfirmed)}`
    : "";
  if (gone.length === 0) {
    return {
      name,
      status: "ok",
      detail: `${total - unconfirmed.length} of ${total} API routes exist (a missing route returns HTTP ${missing})${note}`,
    };
  }
  return {
    name,
    status: "fail",
    detail: `${gone.length} of ${total} API routes answer like a missing route (HTTP ${missing}): ${describe(gone)}${note}`,
  };
}

/** Checks the response fields that the runtime reads, with the session of the signed-in user. */
async function checkFields(): Promise<Check> {
  const report = new FieldReport();
  const me = await report.get("/users/me", USER_FIELDS);
  const uid = at(me, "id");
  for (const probe of FIELD_PROBES) {
    if (probe.path.includes("{uid}") && typeof uid !== "string") continue;
    await report.get(probe.path.replace("{uid}", encodeURIComponent(String(uid))), probe.fields);
  }
  const clips = await report.get(CLIP_LIST_PATH, CLIP_LIST_FIELDS);
  const clipId = report.firstId(clips, "clips", "song");
  if (clipId) {
    try {
      const record = obj(obj(obj(await post("/clips", { clip_ids: [clipId] })).clips)[clipId]);
      report.compare("POST /clips: clips.<id>", record, CLIP_FIELDS);
      const status = at(record, "duration.status");
      if (status === "completed") {
        report.compare("POST /clips: completed clips.<id>", record, COMPLETED_CLIP_FIELDS);
      } else if (typeof status === "string") {
        report.skipped.push(`audio URL (the newest song has status '${status}')`);
      }
    } catch (err) {
      report.failures.push(`POST /clips: ${asFailure(err).message}`);
    }
  }
  const sessions = await report.get(SESSION_LIST_PATH, SESSION_LIST_FIELDS);
  const sessionId = report.firstId(sessions, "", "session");
  if (sessionId) await report.get(`/conversations/${encodeURIComponent(sessionId)}`, SESSION_FIELDS);
  const skipped = report.skipped.length ? `; not checked: ${report.skipped.join(", ")}` : "";
  if (report.failures.length === 0) {
    return { name: "api-fields", status: "ok", detail: `${report.passed} API responses have the expected fields${skipped}` };
  }
  return {
    name: "api-fields",
    status: "fail",
    detail: `${report.failures.length} API response problem(s): ${report.failures.join("; ")}${skipped}`,
  };
}

/** Reads the model list of the live site and shows the model that Producer requests name. */
async function checkModel(): Promise<Check> {
  const name = "api-model";
  let body: unknown;
  try {
    body = await get("/models");
  } catch (err) {
    return { name, status: "fail", detail: `GET /models: ${asFailure(err).message}` };
  }
  const models = collectModels(body);
  const selected = defaultModel(models);
  if (!selected) {
    return {
      name,
      status: "fail",
      detail: "GET /models shows no record with a `public_name`; Producer requests cannot name a model",
    };
  }
  const names = models.map((m) => m.name).join(", ");
  const tools = songTools(selected.name);
  if (!selected.is_default) {
    return {
      name,
      status: "warn",
      detail: `No model has the default mark; Producer requests name the first model '${selected.name}' and songs use ${tools}; models: ${names}`,
    };
  }
  return {
    name,
    status: "ok",
    detail: `Producer requests name the default model '${selected.name}' and songs use ${tools}; models: ${names}`,
  };
}

/** Runs the live contract checks. The field and model checks run only with a session. */
export async function musicDoctor(req: DoctorRequest): Promise<Record<string, unknown>> {
  const checks: Check[] = [await checkRoutes().catch((e) => failed("api-routes", e))];
  if (obj(req).signed_in === true) {
    checks.push(await checkFields().catch((e) => failed("api-fields", e)));
    checks.push(await checkModel().catch((e) => failed("api-model", e)));
  } else {
    checks.push({ name: "api-fields", status: "skip", detail: "Not signed in; the response field check needs a session" });
    checks.push({ name: "api-model", status: "skip", detail: "Not signed in; the model check needs a session" });
  }
  return { schema: SCHEMA, checks };
}

/** Returns a failed check for an error. */
function failed(name: string, err: unknown): Check {
  return { name, status: "fail", detail: asFailure(err).message };
}
