//! Inputs of fuzz targets (stdlib §7, D91, D124, T138), as Hypothesis
//! makes them: every value is built from a sequence of choices, numbers
//! that a [`Source`] draws at random or replays. Choice 0 always gives the
//! simplest value (0, `false`, `""`, `[]`, `None`, the first case of a
//! variant that needs no more of itself), and a smaller choice a simpler
//! value, so an input that fails is shrunk by shortening and lowering its
//! choices ([`shrink`]), whatever its types.
//!
//! The values are written as JSON, as `@deriving(Json)` reads them, from
//! the description of the target's parameters the compiler gives (see
//! `hex-codegen/src/lower/fuzz.rs`): one text per parameter. That text is
//! what the target runs on, and what `testdata/fuzz/` keeps (D124):
//!
//! ```text
//! hex fuzz v1
//! "a,b"
//! ","
//! ```

use std::time::{Duration, Instant};

/// The type of a value to generate.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Int,
    Float,
    Bool,
    Char,
    Str,
    Bytes,
    Option(Box<Shape>),
    Array(Box<Shape>),
    Tuple(Vec<Shape>),
    Result(Box<Shape>, Box<Shape>),
    /// The `n`th of [`Schema::types`].
    Ref(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub key: String,
    pub shape: Shape,
    pub optional: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Payload {
    None,
    One(Shape),
    Many(Vec<Shape>),
    Record(Vec<Field>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Case {
    pub name: String,
    pub payload: Payload,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Def {
    Record(Vec<Field>),
    /// The cases, and their order for choices: those that need no more of
    /// the type first, so choice 0 ends a recursive value.
    Variant(Vec<Case>, Vec<usize>),
}

/// What a target takes.
#[derive(Clone, Debug, PartialEq)]
pub struct Schema {
    pub args: Vec<Shape>,
    pub types: Vec<Def>,
}

type Json = sonic_rs::Value;

fn shape_of(json: &Json) -> Result<Shape, String> {
    use sonic_rs::{JsonContainerTrait, JsonValueTrait};
    if let Some(name) = json.as_str() {
        return Ok(match name {
            "int" => Shape::Int,
            "float" => Shape::Float,
            "bool" => Shape::Bool,
            "char" => Shape::Char,
            "string" => Shape::Str,
            "bytes" => Shape::Bytes,
            other => return Err(format!("unknown type {other}")),
        });
    }
    let object = json.as_object().ok_or("a type is a name or an object")?;
    let (key, value) = object.iter().next().ok_or("an empty type")?;
    let list = |v: &Json| -> Result<Vec<Shape>, String> {
        v.as_array()
            .ok_or("expected a list of types")?
            .iter()
            .map(shape_of)
            .collect()
    };
    Ok(match key {
        "option" => Shape::Option(Box::new(shape_of(value)?)),
        "array" => Shape::Array(Box::new(shape_of(value)?)),
        "tuple" => Shape::Tuple(list(value)?),
        "result" => {
            let mut both = list(value)?;
            if both.len() != 2 {
                return Err("a result has two types".to_string());
            }
            let error = both.pop().expect("two");
            Shape::Result(Box::new(both.pop().expect("two")), Box::new(error))
        }
        "ref" => Shape::Ref(value.as_u64().ok_or("a ref is a number")? as usize),
        other => return Err(format!("unknown type {other}")),
    })
}

fn fields_of(json: &Json) -> Result<Vec<Field>, String> {
    use sonic_rs::{JsonContainerTrait, JsonValueTrait};
    json.as_array()
        .ok_or("expected fields")?
        .iter()
        .map(|f| {
            Ok(Field {
                key: f["key"].as_str().ok_or("a field has a key")?.to_string(),
                shape: shape_of(&f["type"])?,
                optional: f["optional"].as_bool().unwrap_or(false),
            })
        })
        .collect()
}

/// Whether a value of `shape` always holds another of type `def`, so it
/// cannot end a value of it (an `option` or `array` of it can be empty).
fn needs(shape: &Shape, def: usize) -> bool {
    match shape {
        Shape::Ref(n) => *n == def,
        Shape::Tuple(items) => items.iter().any(|s| needs(s, def)),
        _ => false,
    }
}

impl Schema {
    pub fn parse(text: &str) -> Result<Schema, String> {
        use sonic_rs::{JsonContainerTrait, JsonValueTrait};
        let json: Json = sonic_rs::from_str(text).map_err(|e| e.to_string())?;
        let args = json["args"]
            .as_array()
            .ok_or("no args")?
            .iter()
            .map(shape_of)
            .collect::<Result<Vec<_>, _>>()?;
        let mut types = Vec::new();
        for (n, def) in json["types"]
            .as_array()
            .ok_or("no types")?
            .iter()
            .enumerate()
        {
            if let Some(fields) = def.get("record") {
                types.push(Def::Record(fields_of(fields)?));
                continue;
            }
            let cases = def
                .get("variant")
                .and_then(|v| v.as_array())
                .ok_or("a type is a record or a variant")?
                .iter()
                .map(|c| {
                    let name = c["name"].as_str().ok_or("a case has a name")?.to_string();
                    let payload = &c["payload"];
                    let payload = if payload.is_null() {
                        Payload::None
                    } else if let Some(one) = payload.get("one") {
                        Payload::One(shape_of(one)?)
                    } else if let Some(many) = payload.get("many") {
                        Payload::Many(
                            many.as_array()
                                .ok_or("many is a list")?
                                .iter()
                                .map(shape_of)
                                .collect::<Result<_, _>>()?,
                        )
                    } else if let Some(fields) = payload.get("record") {
                        Payload::Record(fields_of(fields)?)
                    } else {
                        return Err("unknown payload".to_string());
                    };
                    Ok(Case { name, payload })
                })
                .collect::<Result<Vec<_>, String>>()?;
            let weight = |case: &Case| -> u8 {
                let recursive = match &case.payload {
                    Payload::None => false,
                    Payload::One(s) => needs(s, n),
                    Payload::Many(ss) => ss.iter().any(|s| needs(s, n)),
                    Payload::Record(fs) => fs.iter().any(|f| !f.optional && needs(&f.shape, n)),
                };
                u8::from(recursive)
            };
            let mut order: Vec<usize> = (0..cases.len()).collect();
            order.sort_by_key(|i| weight(&cases[*i]));
            types.push(Def::Variant(cases, order));
        }
        Ok(Schema { args, types })
    }
}

/// A small, fast generator (xorshift64*); fuzzing needs no secure random.
#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.max(1))
    }

    pub fn draw(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: u64) -> u64 {
        if n == 0 {
            0
        } else {
            self.draw() % n
        }
    }
}

/// How many choices one input may make; past that, every choice is 0, so
/// any value ends.
const MOST_CHOICES: usize = 10_000;

/// Where choices come from: a replayed sequence, then (when generating)
/// the random generator, or 0.
pub struct Source {
    choices: Vec<u64>,
    at: usize,
    rng: Option<Rng>,
}

impl Source {
    pub fn random(rng: Rng) -> Source {
        Source {
            choices: Vec::new(),
            at: 0,
            rng: Some(rng),
        }
    }

    pub fn replay(choices: Vec<u64>) -> Source {
        Source {
            choices,
            at: 0,
            rng: None,
        }
    }

    /// The choices this input used.
    pub fn used(mut self) -> Vec<u64> {
        self.choices.truncate(self.at);
        while self.choices.last() == Some(&0) {
            self.choices.pop();
        }
        self.choices
    }

    fn draw(&mut self, random: impl FnOnce(&mut Rng) -> u64) -> u64 {
        if self.at >= MOST_CHOICES {
            return 0;
        }
        let value = if let Some(&v) = self.choices.get(self.at) {
            v
        } else if let Some(rng) = self.rng.as_mut() {
            let v = random(rng);
            self.choices.push(v);
            v
        } else {
            0
        };
        self.at += 1;
        value
    }
}

fn zigzag(n: i64) -> u64 {
    ((n << 1) ^ (n >> 63)) as u64
}

fn unzigzag(c: u64) -> i64 {
    ((c >> 1) as i64) ^ -((c & 1) as i64)
}

/// The chars choice 0, 1, 2… give: letters first, then digits and
/// punctuation; past them, any char.
const CHARS: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 \
                     ,.-_:;/\\'\"!?()[]{}<>@#$%^&*+=~`|\n\t";

fn char_of(c: u64) -> char {
    let table: Vec<char> = CHARS.chars().collect();
    if let Some(&ch) = table.get(c as usize) {
        return ch;
    }
    let point = 0x80 + (c - table.len() as u64) % (0x10_ffff - 0x80);
    char::from_u32(point as u32).unwrap_or('\u{fffd}')
}

fn json_string(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for k in 0..4 {
            if k <= chunk.len() {
                out.push(ALPHABET[((n >> (18 - 6 * k)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// How deep values nest before choices only end them; also keeps the
/// generator within a task's stack.
const DEEPEST: usize = 8;

struct Writer<'s> {
    schema: &'s Schema,
    source: &'s mut Source,
}

impl Writer<'_> {
    /// A length; nested ones are shorter, so a value stays small.
    fn length(&mut self, depth: usize) -> usize {
        let c = self.source.draw(|r| {
            if depth >= 2 {
                return r.below(4);
            }
            match r.below(20) {
                0..=12 => r.below(9),
                13..=18 => r.below(33),
                _ => r.below(257),
            }
        });
        c.min(1000) as usize
    }

    fn value(&mut self, shape: &Shape, depth: usize, out: &mut String) {
        match shape {
            Shape::Int => {
                let c = self.source.draw(|r| match r.below(10) {
                    0..=4 => zigzag(r.below(21) as i64 - 10),
                    5..=7 => zigzag(r.below(2001) as i64 - 1000),
                    8 => r.draw(),
                    _ => zigzag([0, 1, -1, i64::MAX, i64::MIN][r.below(5) as usize]),
                });
                out.push_str(&unzigzag(c).to_string());
            }
            Shape::Float => {
                let c = self.source.draw(|r| match r.below(4) {
                    0 | 1 => zigzag(r.below(201) as i64 - 100) << 1,
                    2 => (zigzag(r.below(200_001) as i64 - 100_000) << 1) | 1,
                    _ => (r.draw() >> 2) << 1,
                });
                let n = unzigzag(c >> 1) as f64;
                let value = if c & 1 == 0 { n } else { n / 1024.0 };
                out.push_str(&format!("{value:?}"));
            }
            Shape::Bool => {
                let c = self.source.draw(|r| r.below(2));
                out.push_str(if c == 0 { "false" } else { "true" });
            }
            Shape::Char => {
                let mut text = String::new();
                text.push(self.char());
                json_string(out, &text);
            }
            Shape::Str => {
                let n = self.length(0);
                let text: String = (0..n).map(|_| self.char()).collect();
                json_string(out, &text);
            }
            Shape::Bytes => {
                let n = self.length(0);
                let bytes: Vec<u8> = (0..n)
                    .map(|_| self.source.draw(|r| r.below(256)).min(255) as u8)
                    .collect();
                json_string(out, &base64(&bytes));
            }
            Shape::Option(inner) => {
                let c = self.source.draw(|r| u64::from(r.below(4) != 0));
                if c == 0 || depth > DEEPEST {
                    out.push_str("null");
                } else {
                    self.value(inner, depth + 1, out);
                }
            }
            Shape::Array(inner) => {
                let n = if depth > DEEPEST {
                    0
                } else {
                    self.length(depth)
                };
                out.push('[');
                for k in 0..n {
                    if k > 0 {
                        out.push(',');
                    }
                    self.value(inner, depth + 1, out);
                }
                out.push(']');
            }
            Shape::Tuple(items) => {
                out.push('[');
                for (k, item) in items.iter().enumerate() {
                    if k > 0 {
                        out.push(',');
                    }
                    self.value(item, depth + 1, out);
                }
                out.push(']');
            }
            Shape::Result(ok, error) => {
                let c = self.source.draw(|r| r.below(2));
                let (tag, inner) = if c == 0 { ("Ok", ok) } else { ("Error", error) };
                out.push_str(&format!("{{\"tag\":\"{tag}\",\"value\":"));
                self.value(inner, depth + 1, out);
                out.push('}');
            }
            Shape::Ref(n) => match &self.schema.types[*n] {
                Def::Record(fields) => {
                    let fields = fields.clone();
                    self.record(&fields, depth, out);
                }
                Def::Variant(cases, order) => {
                    let choice = self.source.draw(|r| r.below(order.len() as u64));
                    let choice = if depth > DEEPEST { 0 } else { choice };
                    let at = order[(choice as usize).min(order.len() - 1)];
                    let case = cases[at].clone();
                    match &case.payload {
                        Payload::None => json_string(out, &case.name),
                        payload => {
                            out.push_str("{\"tag\":");
                            json_string(out, &case.name);
                            out.push_str(",\"value\":");
                            match payload {
                                Payload::One(shape) => self.value(shape, depth + 1, out),
                                Payload::Many(shapes) => {
                                    self.value(&Shape::Tuple(shapes.clone()), depth, out)
                                }
                                Payload::Record(fields) => self.record(fields, depth, out),
                                Payload::None => {}
                            }
                            out.push('}');
                        }
                    }
                }
            },
        }
    }

    fn char(&mut self) -> char {
        let table = CHARS.chars().count() as u64;
        char_of(self.source.draw(|r| {
            if r.below(5) == 0 {
                table + r.below(0x10_0000)
            } else {
                r.below(table)
            }
        }))
    }

    fn record(&mut self, fields: &[Field], depth: usize, out: &mut String) {
        out.push('{');
        let mut first = true;
        for field in fields {
            if field.optional {
                let c = self.source.draw(|r| r.below(2));
                if c == 0 || depth > DEEPEST {
                    continue;
                }
            }
            if !first {
                out.push(',');
            }
            first = false;
            json_string(out, &field.key);
            out.push(':');
            self.value(&field.shape, depth + 1, out);
        }
        out.push('}');
    }
}

/// The values of an input, one JSON text per parameter.
pub fn generate(schema: &Schema, source: &mut Source) -> Vec<String> {
    let mut writer = Writer { schema, source };
    schema
        .args
        .iter()
        .map(|shape| {
            let mut out = String::new();
            writer.value(shape, 0, &mut out);
            out
        })
        .collect()
}

/// What the target runs on: the one value, or the values as an array.
pub fn input_text(values: &[String]) -> String {
    match values {
        [one] => one.clone(),
        many => format!("[{}]", many.join(",")),
    }
}

/// The text of a corpus file.
pub fn corpus_file(values: &[String]) -> String {
    let mut out = String::from("hex fuzz v1\n");
    for v in values {
        out.push_str(v);
        out.push('\n');
    }
    out
}

/// The input a corpus file holds, for a target of `arity` values.
pub fn corpus_input(text: &str, arity: usize) -> Result<String, String> {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("hex fuzz v1") {
        return Err("the file does not start with `hex fuzz v1`".to_string());
    }
    let values: Vec<String> = lines
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();
    if values.len() != arity {
        let count = |n: usize| {
            if n == 1 {
                "1 value".to_string()
            } else {
                format!("{n} values")
            }
        };
        return Err(format!(
            "the file has {}, and the target takes {}",
            count(values.len()),
            count(arity)
        ));
    }
    Ok(input_text(&values))
}

/// Whether `a` is simpler than `b`: shorter, or as long and smaller at
/// the first choice that differs.
fn simpler(a: &[u64], b: &[u64]) -> bool {
    (a.len(), a) < (b.len(), b)
}

/// The simplest choices found, from `choices`, that still fail: `fails`
/// runs the target on the input they give. Gives up after `budget`.
pub fn shrink(
    schema: &Schema,
    choices: Vec<u64>,
    budget: Duration,
    fails: &mut dyn FnMut(&str) -> bool,
) -> Vec<u64> {
    let started = Instant::now();
    let mut best = choices;
    let mut attempt = |candidate: Vec<u64>, best: &mut Vec<u64>| -> bool {
        let mut source = Source::replay(candidate);
        let values = generate(schema, &mut source);
        let used = source.used();
        if !simpler(&used, best) || !fails(&input_text(&values)) {
            return false;
        }
        *best = used;
        true
    };
    loop {
        let mut improved = false;
        // Leave out runs of choices: half of them, a quarter, … then one.
        let mut sizes = Vec::new();
        let mut size = best.len() / 2;
        while size > 8 {
            sizes.push(size);
            size /= 2;
        }
        sizes.extend([8, 4, 2, 1]);
        for size in sizes {
            let mut i = best.len();
            while i >= size && size > 0 {
                if started.elapsed() > budget {
                    return best;
                }
                let start = i - size;
                let mut candidate = best.clone();
                candidate.drain(start..start + size);
                if attempt(candidate, &mut best) {
                    improved = true;
                }
                i = start.min(best.len());
                if i == 0 {
                    break;
                }
            }
        }
        // Lower each choice as far as it still fails, by halving the
        // range (failing is close enough to monotone in a choice), then
        // by two, past a number of the other sign (zigzag).
        for i in 0..best.len() {
            if started.elapsed() > budget || i >= best.len() || best[i] == 0 {
                continue;
            }
            let (mut low, mut high) = (0u64, best[i]);
            while low < high {
                if started.elapsed() > budget || i >= best.len() {
                    break;
                }
                let middle = low + (high - low) / 2;
                let mut candidate = best.clone();
                candidate[i] = middle;
                if attempt(candidate, &mut best) {
                    improved = true;
                    high = middle;
                } else {
                    low = middle + 1;
                }
            }
            for _ in 0..8 {
                if i >= best.len() || best[i] < 2 {
                    break;
                }
                let mut candidate = best.clone();
                candidate[i] -= 2;
                if !attempt(candidate, &mut best) {
                    break;
                }
                improved = true;
            }
        }
        // A length one less, with the choices of one element after it left
        // out: `"ax"` becomes `"x"`, `[g, r]` becomes `[r]`.
        for i in 0..best.len() {
            for skip in i + 1..best.len().min(i + 32) {
                for size in 1..=4 {
                    if started.elapsed() > budget || best.get(i).is_none_or(|v| *v == 0) {
                        break;
                    }
                    if skip + size > best.len() {
                        break;
                    }
                    let mut candidate = best.clone();
                    candidate[i] -= 1;
                    candidate.drain(skip..skip + size);
                    if attempt(candidate, &mut best) {
                        improved = true;
                    }
                }
            }
        }
        if !improved || started.elapsed() > budget {
            return best;
        }
    }
}

/// The file name of a corpus file: 16 hex digits of the SHA-256 of its
/// text, as Go names them.
pub fn corpus_name(text: &str) -> String {
    let digest = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, text.as_bytes());
    digest.as_ref()[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORDS: &str = r#"{"args":["string",{"array":"int"}],"types":[]}"#;
    const TREE: &str = r#"{"args":[{"ref":0}],"types":[{"variant":[
        {"name":"Node","payload":{"many":[{"ref":0},"int",{"ref":0}]}},
        {"name":"Leaf","payload":null}]}]}"#;
    const USER: &str = r#"{"args":[{"ref":0}],"types":[{"record":[
        {"key":"name","type":"string","optional":false},
        {"key":"age","type":"int","optional":true},
        {"key":"tags","type":{"option":{"tuple":["bool","char"]}},"optional":false},
        {"key":"data","type":"bytes","optional":false},
        {"key":"r","type":{"result":["float","int"]},"optional":false}]}]}"#;

    #[test]
    fn choice_zero_is_the_simplest() {
        for (text, want) in [
            (WORDS, vec!["\"\"", "[]"]),
            (TREE, vec!["\"Leaf\""]),
            (
                USER,
                vec![r#"{"name":"","tags":null,"data":"","r":{"tag":"Ok","value":0.0}}"#],
            ),
        ] {
            let schema = Schema::parse(text).unwrap();
            let values = generate(&schema, &mut Source::replay(Vec::new()));
            assert_eq!(values, want);
        }
    }

    #[test]
    fn values_follow_the_choices() {
        let schema = Schema::parse(WORDS).unwrap();
        // "ab", then [1, -1]: lengths, chars, and ints zigzagged.
        let values = generate(&schema, &mut Source::replay(vec![2, 0, 1, 2, 2, 1]));
        assert_eq!(values, vec!["\"ab\"", "[1,-1]"]);
        assert_eq!(input_text(&values), "[\"ab\",[1,-1]]");
        let tree = Schema::parse(TREE).unwrap();
        // The recursive case is second in the order: choice 1.
        let values = generate(&tree, &mut Source::replay(vec![1, 0, 2, 0]));
        assert_eq!(values, vec![r#"{"tag":"Node","value":["Leaf",1,"Leaf"]}"#]);
    }

    #[test]
    fn random_values_are_valid_json_and_end() {
        for text in [WORDS, TREE, USER] {
            let schema = Schema::parse(text).unwrap();
            let mut rng = Rng::new(7);
            for _ in 0..500 {
                let mut source = Source::random(Rng::new(rng.draw()));
                let values = generate(&schema, &mut source);
                for v in values {
                    let parsed: Result<Json, _> = sonic_rs::from_str(&v);
                    assert!(parsed.is_ok(), "{v}");
                }
            }
        }
    }

    #[test]
    fn shrinking_finds_the_simplest_failure() {
        // Fails when the string holds an `x` and the array a number above
        // 100: the simplest is "x" and [101].
        let schema = Schema::parse(WORDS).unwrap();
        let fails = &mut |input: &str| {
            let json: Json = sonic_rs::from_str(input).unwrap();
            use sonic_rs::{JsonContainerTrait, JsonValueTrait};
            let s = json[0].as_str().unwrap().to_string();
            let big = json[1]
                .as_array()
                .unwrap()
                .iter()
                .any(|n| n.as_i64().unwrap() > 100);
            s.contains('x') && big
        };
        let mut rng = Rng::new(3);
        let found = loop {
            let mut source = Source::random(Rng::new(rng.draw()));
            let values = generate(&schema, &mut source);
            if fails(&input_text(&values)) {
                break source.used();
            }
        };
        let best = shrink(&schema, found, Duration::from_secs(10), fails);
        let values = generate(&schema, &mut Source::replay(best));
        assert_eq!(values, vec!["\"x\"", "[101]"]);
    }

    #[test]
    fn corpus_files() {
        let values = vec!["\"a\"".to_string(), "[1]".to_string()];
        let text = corpus_file(&values);
        assert_eq!(text, "hex fuzz v1\n\"a\"\n[1]\n");
        assert_eq!(corpus_input(&text, 2).unwrap(), "[\"a\",[1]]");
        assert!(corpus_input(&text, 1).is_err());
        assert!(corpus_input("go test fuzz v1\n", 1).is_err());
        assert_eq!(corpus_name(&text).len(), 16);
        assert_eq!(base64(b"hi!?"), "aGkhPw==");
    }
}
