//! `hex api ts`: a TypeScript client of a route contract (D330, T428).
//!
//! It is written from the OpenAPI document of `hex api openapi`, so the
//! schemas are the ones `Http.Schema` writes in Hex and the rules of the
//! JSON are not written twice: the components become types, named after
//! their keys (`Note.tag` is `NoteTag`), and the operations become the
//! functions of `createClient`, one per field of the contract, which take
//! the route's parameters, then its body, as the Hex client does.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

/// A JSON value whose objects keep the order of their keys.
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(String),
    Text(String),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    fn text(&self) -> Option<&str> {
        match self {
            Json::Text(text) => Some(text),
            _ => None,
        }
    }

    fn list(&self) -> &[Json] {
        match self {
            Json::List(items) => items,
            _ => &[],
        }
    }

    fn pairs(&self) -> &[(String, Json)] {
        match self {
            Json::Object(pairs) => pairs,
            _ => &[],
        }
    }

    /// The value as a TypeScript literal.
    fn literal(&self) -> String {
        match self {
            Json::Null => "null".into(),
            Json::Bool(b) => b.to_string(),
            Json::Number(n) => n.clone(),
            Json::Text(t) => quote(t),
            Json::List(items) => {
                let parts: Vec<String> = items.iter().map(Json::literal).collect();
                format!("[{}]", parts.join(", "))
            }
            Json::Object(_) => "unknown".into(),
        }
    }
}

/// Reads the JSON `text`, keeping the order of the keys of its objects.
pub fn parse(text: &str) -> Result<Json, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut at = 0;
    let value = value(&chars, &mut at)?;
    skip(&chars, &mut at);
    if at != chars.len() {
        return Err(format!("unexpected `{}` at {at}", chars[at]));
    }
    Ok(value)
}

fn skip(cs: &[char], at: &mut usize) {
    while *at < cs.len() && cs[*at].is_whitespace() {
        *at += 1;
    }
}

fn expect(cs: &[char], at: &mut usize, c: char) -> Result<(), String> {
    skip(cs, at);
    if cs.get(*at) == Some(&c) {
        *at += 1;
        Ok(())
    } else {
        Err(format!("expected `{c}` at {}", *at))
    }
}

fn value(cs: &[char], at: &mut usize) -> Result<Json, String> {
    skip(cs, at);
    match cs.get(*at) {
        None => Err("unexpected end of input".into()),
        Some('{') => {
            *at += 1;
            let mut pairs = Vec::new();
            skip(cs, at);
            if cs.get(*at) == Some(&'}') {
                *at += 1;
                return Ok(Json::Object(pairs));
            }
            loop {
                skip(cs, at);
                let key = string(cs, at)?;
                expect(cs, at, ':')?;
                pairs.push((key, value(cs, at)?));
                skip(cs, at);
                match cs.get(*at) {
                    Some(',') => *at += 1,
                    Some('}') => {
                        *at += 1;
                        return Ok(Json::Object(pairs));
                    }
                    _ => return Err(format!("expected `,` or `}}` at {}", *at)),
                }
            }
        }
        Some('[') => {
            *at += 1;
            let mut items = Vec::new();
            skip(cs, at);
            if cs.get(*at) == Some(&']') {
                *at += 1;
                return Ok(Json::List(items));
            }
            loop {
                items.push(value(cs, at)?);
                skip(cs, at);
                match cs.get(*at) {
                    Some(',') => *at += 1,
                    Some(']') => {
                        *at += 1;
                        return Ok(Json::List(items));
                    }
                    _ => return Err(format!("expected `,` or `]` at {}", *at)),
                }
            }
        }
        Some('"') => Ok(Json::Text(string(cs, at)?)),
        Some(_) => {
            let start = *at;
            while *at < cs.len() && !matches!(cs[*at], ',' | '}' | ']') && !cs[*at].is_whitespace()
            {
                *at += 1;
            }
            let word: String = cs[start..*at].iter().collect();
            match word.as_str() {
                "null" => Ok(Json::Null),
                "true" => Ok(Json::Bool(true)),
                "false" => Ok(Json::Bool(false)),
                _ if word.parse::<f64>().is_ok() => Ok(Json::Number(word)),
                _ => Err(format!("unexpected `{word}` at {start}")),
            }
        }
    }
}

fn string(cs: &[char], at: &mut usize) -> Result<String, String> {
    if cs.get(*at) != Some(&'"') {
        return Err(format!("expected a string at {}", *at));
    }
    *at += 1;
    let mut out = String::new();
    loop {
        let Some(&c) = cs.get(*at) else {
            return Err("unexpected end of input in a string".into());
        };
        *at += 1;
        match c {
            '"' => return Ok(out),
            '\\' => {
                let Some(&e) = cs.get(*at) else {
                    return Err("unexpected end of input in a string".into());
                };
                *at += 1;
                match e {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    'b' => out.push('\u{8}'),
                    'f' => out.push('\u{c}'),
                    'u' => {
                        let code = hex4(cs, at)?;
                        let code = if (0xD800..0xDC00).contains(&code)
                            && cs.get(*at) == Some(&'\\')
                            && cs.get(*at + 1) == Some(&'u')
                        {
                            *at += 2;
                            let low = hex4(cs, at)?;
                            0x10000 + ((code - 0xD800) << 10) + (low.wrapping_sub(0xDC00) & 0x3FF)
                        } else {
                            code
                        };
                        out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                    }
                    other => out.push(other),
                }
            }
            c => out.push(c),
        }
    }
}

fn hex4(cs: &[char], at: &mut usize) -> Result<u32, String> {
    let digits: String = cs.get(*at..*at + 4).unwrap_or(&[]).iter().collect();
    *at += 4;
    u32::from_str_radix(&digits, 16).map_err(|_| format!("bad escape `\\u{digits}`"))
}

/// `text` as a TypeScript string literal.
fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `key` as the name of a property: bare when it is an identifier.
fn property(key: &str) -> String {
    let mut chars = key.chars();
    let identifier = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == '$')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
    if identifier {
        key.to_string()
    } else {
        quote(key)
    }
}

/// The names the file declares itself or uses, which no type may take.
const OWN_NAMES: [&str; 7] = [
    "Result",
    "CallError",
    "Client",
    "Scalar",
    "Array",
    "Record",
    "Promise",
];

/// The TypeScript name of each component: its key with each part in
/// Pascal case (`Note.tag` is `NoteTag`), and a number after one that is
/// taken.
fn names(keys: &[&str]) -> HashMap<String, String> {
    let mut taken: HashSet<String> = OWN_NAMES.iter().map(|n| n.to_string()).collect();
    let mut out = HashMap::new();
    for key in keys {
        let mut name: String = key
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|part| !part.is_empty())
            .map(|part| {
                let mut cs = part.chars();
                let first = cs.next().map(|c| c.to_ascii_uppercase());
                first.into_iter().chain(cs).collect::<String>()
            })
            .collect();
        if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) {
            name = format!("T{name}");
        }
        let mut chosen = name.clone();
        let mut n = 2;
        while taken.contains(&chosen) {
            chosen = format!("{name}{n}");
            n += 1;
        }
        taken.insert(chosen.clone());
        out.insert(key.to_string(), chosen);
    }
    out
}

const REF: &str = "#/components/schemas/";

struct Writer<'a> {
    names: &'a HashMap<String, String>,
}

impl Writer<'_> {
    /// The type of `schema`, written at the depth `depth` (in steps of two
    /// spaces) for the lines of an object that does not fit on one.
    fn ty(&self, schema: &Json, depth: usize) -> String {
        if let Some(target) = schema.get("$ref").and_then(Json::text) {
            let key = target.strip_prefix(REF).unwrap_or(target);
            return self
                .names
                .get(key)
                .cloned()
                .unwrap_or_else(|| "unknown".into());
        }
        if let Some(value) = schema.get("const") {
            return value.literal();
        }
        if let Some(values) = schema.get("enum") {
            let parts: Vec<String> = values.list().iter().map(Json::literal).collect();
            return self.union(parts, depth);
        }
        for key in ["oneOf", "anyOf"] {
            if let Some(options) = schema.get(key) {
                let parts: Vec<String> = options
                    .list()
                    .iter()
                    .map(|o| self.ty(o, depth + 1))
                    .collect();
                return self.union(parts, depth);
            }
        }
        match schema.get("type").and_then(Json::text) {
            Some("string") => "string".into(),
            Some("integer" | "number") => "number".into(),
            Some("boolean") => "boolean".into(),
            Some("null") => "null".into(),
            Some("array") => {
                if let Some(items) = schema.get("prefixItems") {
                    let parts: Vec<String> =
                        items.list().iter().map(|i| self.ty(i, depth)).collect();
                    return format!("[{}]", parts.join(", "));
                }
                match schema.get("items") {
                    Some(items) => {
                        let inner = self.ty(items, depth);
                        if inner.contains('|') || inner.contains('\n') {
                            format!("Array<{inner}>")
                        } else {
                            format!("{inner}[]")
                        }
                    }
                    None => "unknown[]".into(),
                }
            }
            Some("object") => {
                if let Some(properties) = schema.get("properties") {
                    return self.object(schema, properties, depth);
                }
                match schema.get("additionalProperties") {
                    Some(inner) => format!("Record<string, {}>", self.ty(inner, depth)),
                    None => "Record<string, unknown>".into(),
                }
            }
            _ => "unknown".into(),
        }
    }

    fn union(&self, mut parts: Vec<String>, depth: usize) -> String {
        parts.dedup();
        if parts.is_empty() {
            return "never".into();
        }
        let line = parts.join(" | ");
        if line.contains('\n') || line.len() + depth * 2 > 72 {
            let pad = "  ".repeat(depth + 1);
            parts.iter().map(|p| format!("\n{pad}| {p}")).collect()
        } else {
            line
        }
    }

    fn object(&self, schema: &Json, properties: &Json, depth: usize) -> String {
        let required: Vec<&str> = schema
            .get("required")
            .map(|r| r.list().iter().filter_map(Json::text).collect())
            .unwrap_or_default();
        let fields: Vec<String> = properties
            .pairs()
            .iter()
            .map(|(key, value)| {
                let mark = if required.contains(&key.as_str()) {
                    ""
                } else {
                    "?"
                };
                format!("{}{mark}: {}", property(key), self.ty(value, depth + 1))
            })
            .collect();
        if fields.is_empty() {
            return "{}".into();
        }
        let line = format!("{{ {} }}", fields.join("; "));
        if depth > 0 && !line.contains('\n') && line.len() + depth * 2 <= 72 {
            return line;
        }
        let pad = "  ".repeat(depth + 1);
        let mut out = String::from("{\n");
        for field in &fields {
            let _ = writeln!(out, "{pad}{field};");
        }
        out.push_str(&"  ".repeat(depth));
        out.push('}');
        out
    }
}

/// A parameter of a route: its name, where it goes and its type.
struct Parameter {
    name: String,
    in_path: bool,
    required: bool,
    ty: String,
}

/// An operation of the document: a field of the contract.
struct Operation {
    id: String,
    method: String,
    path: String,
    parameters: Vec<Parameter>,
    body: Option<String>,
    answer: String,
    error: Option<String>,
}

fn content_schema(at: Option<&Json>) -> Option<&Json> {
    at?.get("content")?.get("application/json")?.get("schema")
}

/// The TypeScript client of the OpenAPI document `document`, for the
/// contract `contract` of the package `name` at `version`.
pub fn client(document: &Json, contract: &str, name: &str, version: &str) -> String {
    let empty = Json::Object(Vec::new());
    let schemas = document
        .get("components")
        .and_then(|c| c.get("schemas"))
        .unwrap_or(&empty);
    let keys: Vec<&str> = schemas.pairs().iter().map(|(k, _)| k.as_str()).collect();
    let names = names(&keys);
    let writer = Writer { names: &names };

    let mut operations = Vec::new();
    for (path, item) in document.get("paths").unwrap_or(&empty).pairs() {
        for (method, op) in item.pairs() {
            let parameters = (op.get("parameters").map(Json::list).unwrap_or(&[]).iter())
                .map(|p| Parameter {
                    name: p.get("name").and_then(Json::text).unwrap_or("").to_string(),
                    in_path: p.get("in").and_then(Json::text) == Some("path"),
                    required: p.get("required") == Some(&Json::Bool(true)),
                    ty: writer.ty(p.get("schema").unwrap_or(&empty), 2),
                })
                .collect();
            let responses = op.get("responses");
            operations.push(Operation {
                id: op
                    .get("operationId")
                    .and_then(Json::text)
                    .unwrap_or(method)
                    .to_string(),
                method: method.to_uppercase(),
                path: path.clone(),
                parameters,
                body: content_schema(op.get("requestBody")).map(|s| writer.ty(s, 1)),
                answer: content_schema(responses.and_then(|r| r.get("200")))
                    .map_or_else(|| "unknown".into(), |s| writer.ty(s, 1)),
                error: content_schema(responses.and_then(|r| r.get("422")))
                    .map(|s| writer.ty(s, 1)),
            });
        }
    }

    let mut out = String::new();
    let _ = writeln!(
        out,
        "// The client of the route contract `{contract}` of `{name}` {version},\n\
         // written by `hex api ts`. Run the command again rather than edit it.\n"
    );
    for (key, schema) in schemas.pairs() {
        let ty = writer.ty(schema, 0);
        let space = if ty.starts_with('\n') { "" } else { " " };
        let _ = writeln!(out, "export type {} ={space}{ty};\n", names[key]);
    }
    out.push_str(PRELUDE);

    out.push_str("\nexport type Client = {\n");
    for op in &operations {
        let _ = writeln!(
            out,
            "  {}({}): Promise<Result<{}, CallError>>;",
            op.id,
            arguments(op),
            answer(op)
        );
    }
    out.push_str("};\n");

    // Only what a route uses: TypeScript may be told to refuse the rest.
    let any = |in_path: bool| {
        let mut parameters = operations.iter().flat_map(|op| &op.parameters);
        parameters.any(|p| p.in_path == in_path)
    };
    for (needed, text) in [
        (any(true) || any(false), SCALAR),
        (any(true), SEGMENT),
        (any(false), QUERY),
    ] {
        if needed {
            out.push_str(text);
        }
    }
    out.push_str(CREATE);
    for op in &operations {
        let mut args = Vec::new();
        if !op.parameters.is_empty() {
            args.push(if op.parameters.iter().all(|p| !p.required) {
                "params = {}"
            } else {
                "params"
            });
        }
        if op.body.is_some() {
            args.push("body");
        }
        let _ = writeln!(
            out,
            "    {}: ({}) =>\n      call<{}>({}, () => {}, {}, {}),",
            op.id,
            args.join(", "),
            answer(op),
            quote(&op.method),
            target(op),
            if op.body.is_some() {
                "body"
            } else {
                "undefined"
            },
            op.error.is_some(),
        );
    }
    out.push_str("  };\n}\n");
    out
}

/// The arguments of the function of `op`: the parameters, as one object,
/// then the body.
fn arguments(op: &Operation) -> String {
    let mut args = Vec::new();
    if !op.parameters.is_empty() {
        let fields: Vec<String> = op
            .parameters
            .iter()
            .map(|p| {
                let mark = if p.required { "" } else { "?" };
                format!("{}{mark}: {}", property(&p.name), p.ty)
            })
            .collect();
        let fields = fields.join("; ");
        args.push(match (op.parameters.iter().any(|p| p.required), &op.body) {
            (true, _) => format!("params: {{ {fields} }}"),
            (false, None) => format!("params?: {{ {fields} }}"),
            // An argument with one after it has no `?` in TypeScript.
            (false, Some(_)) => format!("params: {{ {fields} }} | undefined"),
        });
    }
    if let Some(body) = &op.body {
        args.push(format!("body: {body}"));
    }
    args.join(", ")
}

/// What the function of `op` gives when the call succeeds: the answer, or
/// for an answer that is a `result`, the answer or the route's error.
fn answer(op: &Operation) -> String {
    match &op.error {
        Some(error) => format!("Result<{}, {error}>", op.answer),
        None => op.answer.clone(),
    }
}

/// The expression of the path of `op`, with its parameters in it and its
/// query string after it.
fn target(op: &Operation) -> String {
    let mut path = String::new();
    let mut rest = op.path.as_str();
    let mut templated = false;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else {
            break;
        };
        let name = &rest[open + 1..open + close];
        path.push_str(&template_text(&rest[..open]));
        let _ = write!(path, "${{segment(params{})}}", access(name));
        templated = true;
        rest = &rest[open + close + 1..];
    }
    path.push_str(&template_text(rest));
    let path = if templated {
        format!("`{path}`")
    } else {
        quote(&op.path)
    };
    let query: Vec<String> = op
        .parameters
        .iter()
        .filter(|p| !p.in_path)
        .map(|p| format!("[{}, params{}]", quote(&p.name), access(&p.name)))
        .collect();
    if query.is_empty() {
        path
    } else {
        format!("{path} + query([{}])", query.join(", "))
    }
}

fn access(name: &str) -> String {
    let bare = property(name);
    if bare == name {
        format!(".{name}")
    } else {
        format!("[{bare}]")
    }
}

fn template_text(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('`', "\\`")
        .replace("${", "\\${")
}

const PRELUDE: &str = r#"/** The answer of a call, or why it failed. */
export type Result<T, E> = { ok: true; value: T } | { ok: false; error: E };

/**
 * Why a call failed, as `Http.callError` says it in Hex: the request was
 * not sent or its answer not read, the status was not 2xx (or a 422 whose
 * body is not JSON), or the body is not JSON.
 */
export type CallError =
  | { kind: "transport"; error: unknown }
  | { kind: "status"; status: number; body: string }
  | { kind: "decode"; error: unknown };
"#;

const SCALAR: &str = r#"
type Scalar = string | number | boolean | undefined;
"#;

const SEGMENT: &str = r#"
/**
 * `value` in a path. An empty one, `.` and `..` have no address: `fetch`
 * reads `/users/..` as `/`, also percent-encoded, which is another route.
 */
function segment(value: Scalar): string {
  const text = String(value);
  if (text === "" || text === "." || text === "..") {
    throw new TypeError(`the path of a route cannot carry the parameter "${text}"`);
  }
  return encodeURIComponent(text);
}
"#;

const QUERY: &str = r#"
/** The query string of `pairs`, without those that are `undefined`. */
function query(pairs: [string, Scalar][]): string {
  const search = new URLSearchParams();
  for (const [key, value] of pairs) {
    if (value !== undefined) search.append(key, String(value));
  }
  const text = search.toString();
  return text === "" ? "" : `?${text}`;
}
"#;

const CREATE: &str = r#"
/**
 * The client of the service at `baseUrl`: one function per route of the
 * contract, which takes the route's parameters, then its body, and sends
 * the request with `fetchFn`. An answer that is a `result` in Hex comes
 * back whole inside `ok: true`: its error is the body of a 422.
 */
export function createClient(
  baseUrl: string,
  fetchFn: typeof fetch = globalThis.fetch,
): Client {
  const base = baseUrl.replace(/\/+$/, "");
  async function call<T>(
    method: string,
    path: () => string,
    body: unknown,
    refusable: boolean,
  ): Promise<Result<T, CallError>> {
    let status: number;
    let text: string;
    try {
      const response = await fetchFn(
        base + path(),
        body === undefined
          ? { method }
          : {
              method,
              headers: { "content-type": "application/json" },
              body: JSON.stringify(body),
            },
      );
      status = response.status;
      text = await response.text();
    } catch (error) {
      return { ok: false, error: { kind: "transport", error } };
    }
    const refused = refusable && status === 422;
    if ((status < 200 || status > 299) && !refused) {
      return { ok: false, error: { kind: "status", status, body: text } };
    }
    let value: unknown;
    try {
      value = JSON.parse(text);
    } catch (error) {
      return refused
        ? { ok: false, error: { kind: "status", status, body: text } }
        : { ok: false, error: { kind: "decode", error } };
    }
    if (!refusable) return { ok: true, value: value as T };
    const answer = refused
      ? { ok: false, error: value }
      : { ok: true, value };
    return { ok: true, value: answer as T };
  }
  return {
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_keeps_the_order_of_keys() {
        let json = parse(r#"{"b": [1, -2.5e3, true, null], "a": "x\"é😀"}"#).unwrap();
        assert_eq!(
            json,
            Json::Object(vec![
                (
                    "b".into(),
                    Json::List(vec![
                        Json::Number("1".into()),
                        Json::Number("-2.5e3".into()),
                        Json::Bool(true),
                        Json::Null
                    ])
                ),
                ("a".into(), Json::Text("x\"é😀".into())),
            ])
        );
        assert!(parse("{\"a\": 1,}").is_err());
        assert!(parse("[1] 2").is_err());
    }

    #[test]
    fn names_are_pascal_case_and_unique() {
        let names = names(&["Note", "Note.tag", "create", "Result", "Create"]);
        assert_eq!(names["Note.tag"], "NoteTag");
        assert_eq!(names["create"], "Create");
        assert_eq!(names["Create"], "Create2");
        assert_eq!(names["Result"], "Result2");
    }
}
