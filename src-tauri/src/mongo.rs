//! MongoDB driver (official `mongodb` crate, sync API on the session thread).
//!
//! The editor speaks a subset of mongosh: `db.<coll>.find(…).sort(…).skip(…).limit(…)`, `aggregate`, the CRUD and
//! index helpers, `db.runCommand({…})`, `use <db>`, `show dbs|collections`. Arguments are relaxed Extended JSON / JS
//! object literals (unquoted keys, single quotes, `ObjectId("…")`, `ISODate("…")`, `NumberLong`, `/re/i`), parsed
//! into BSON here: nothing is ever evaluated as JavaScript.
//!
//! Results are documents flattened one level: the columns are the top-level fields of the first batch in the order
//! they first appear (`_id` first); nested documents and arrays travel as compact relaxed Extended JSON text.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Result};
use mongodb::bson::{doc, oid::ObjectId, Bson, Document};
use mongodb::options::{ClientOptions, Credential, Tls, TlsOptions};
use mongodb::sync::{Client, Cursor};

use crate::model::*;
use crate::session::{Canceller, Driver};

pub const DEFAULT_PORT: u16 = 27017;
const SAMPLE: i64 = 100;
pub const READ_ONLY_ERROR: &str = "La conexión es de solo lectura: no se permiten sentencias que modifiquen datos o estructura.";

// ---------------------------------------------------------------------------------------------------------------
// Literal parser: JS object literals / relaxed Extended JSON → BSON.
// ---------------------------------------------------------------------------------------------------------------

struct Lex {
    c: Vec<char>,
    i: usize,
}

impl Lex {
    fn new(s: &str) -> Lex {
        Lex { c: s.chars().collect(), i: 0 }
    }
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }
    fn at(&self, k: usize) -> Option<char> {
        self.c.get(self.i + k).copied()
    }
    fn ws(&mut self) {
        loop {
            match (self.peek(), self.at(1)) {
                (Some(ch), _) if ch.is_whitespace() => self.i += 1,
                (Some('/'), Some('/')) => {
                    while self.peek().is_some_and(|c| c != '\n') {
                        self.i += 1;
                    }
                }
                (Some('/'), Some('*')) => {
                    self.i += 2;
                    while self.peek().is_some() && !(self.peek() == Some('*') && self.at(1) == Some('/')) {
                        self.i += 1;
                    }
                    self.i = (self.i + 2).min(self.c.len());
                }
                _ => break,
            }
        }
    }
    fn eat(&mut self, ch: char) -> bool {
        self.ws();
        if self.peek() == Some(ch) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn expect(&mut self, ch: char) -> Result<()> {
        if self.eat(ch) {
            Ok(())
        } else {
            bail!("Se esperaba «{ch}» {}", self.near())
        }
    }
    fn near(&self) -> String {
        let rest: String = self.c[self.i.min(self.c.len())..].iter().take(24).collect();
        if rest.is_empty() {
            "al final".into()
        } else {
            format!("cerca de «{rest}»")
        }
    }
    fn ident(&mut self) -> Option<String> {
        self.ws();
        let start = self.i;
        while self.peek().is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '$') {
            self.i += 1;
        }
        (self.i > start).then(|| self.c[start..self.i].iter().collect())
    }
    fn string(&mut self) -> Result<String> {
        let q = self.peek().ok_or_else(|| anyhow!("Se esperaba un texto"))?;
        self.i += 1;
        let mut out = String::new();
        loop {
            let Some(ch) = self.peek() else { bail!("Texto sin cerrar") };
            self.i += 1;
            if ch == q {
                return Ok(out);
            }
            if ch != '\\' {
                out.push(ch);
                continue;
            }
            let Some(e) = self.peek() else { bail!("Texto sin cerrar") };
            self.i += 1;
            match e {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                'b' => out.push('\u{8}'),
                'f' => out.push('\u{c}'),
                '0' => out.push('\0'),
                'u' | 'x' => {
                    let n = if e == 'u' { 4 } else { 2 };
                    let hex: String = self.c[self.i..(self.i + n).min(self.c.len())].iter().collect();
                    let v = u32::from_str_radix(&hex, 16).map_err(|_| anyhow!("Secuencia \\{e} no válida"))?;
                    self.i += n;
                    out.push(char::from_u32(v).unwrap_or('\u{fffd}'));
                }
                '\n' => {}
                other => out.push(other),
            }
        }
    }
    fn number(&mut self) -> Result<Bson> {
        let start = self.i;
        if matches!(self.peek(), Some('-' | '+')) {
            self.i += 1;
        }
        if self.peek() == Some('0') && matches!(self.at(1), Some('x' | 'X')) {
            self.i += 2;
            let s = self.i;
            while self.peek().is_some_and(|c| c.is_ascii_hexdigit()) {
                self.i += 1;
            }
            let hex: String = self.c[s..self.i].iter().collect();
            let v = i64::from_str_radix(&hex, 16)?;
            let v = if self.c[start] == '-' { -v } else { v };
            return Ok(int_bson(v));
        }
        while self.peek().is_some_and(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E'))
            || (matches!(self.peek(), Some('-' | '+')) && matches!(self.c.get(self.i - 1), Some('e' | 'E')))
        {
            self.i += 1;
        }
        let text: String = self.c[start..self.i].iter().collect();
        if text.contains(['.', 'e', 'E']) {
            Ok(Bson::Double(text.parse().map_err(|_| anyhow!("Número no válido: {text}"))?))
        } else {
            match text.parse::<i64>() {
                Ok(v) => Ok(int_bson(v)),
                Err(_) => Ok(Bson::Double(text.parse().map_err(|_| anyhow!("Número no válido: {text}"))?)),
            }
        }
    }
    fn regex(&mut self) -> Result<Bson> {
        self.i += 1;
        let mut pat = String::new();
        let mut class = false;
        loop {
            let Some(ch) = self.peek() else { bail!("Expresión regular sin cerrar") };
            self.i += 1;
            match ch {
                '\\' => {
                    pat.push('\\');
                    if let Some(n) = self.peek() {
                        pat.push(n);
                        self.i += 1;
                    }
                }
                '[' => {
                    class = true;
                    pat.push(ch)
                }
                ']' => {
                    class = false;
                    pat.push(ch)
                }
                '/' if !class => break,
                _ => pat.push(ch),
            }
        }
        let mut flags = String::new();
        while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            flags.push(self.peek().unwrap());
            self.i += 1;
        }
        Ok(regex(pat, flags))
    }

    /// One value.
    fn value(&mut self) -> Result<Bson> {
        self.ws();
        match self.peek() {
            Some('{') => Ok(ext_json(self.object()?)),
            Some('[') => {
                self.i += 1;
                let mut out = Vec::new();
                loop {
                    if self.eat(']') {
                        return Ok(Bson::Array(out));
                    }
                    out.push(self.value()?);
                    if !self.eat(',') {
                        self.expect(']')?;
                        return Ok(Bson::Array(out));
                    }
                }
            }
            Some('"' | '\'' | '`') => Ok(Bson::String(self.string()?)),
            Some('/') => self.regex(),
            Some(c) if c.is_ascii_digit() || matches!(c, '-' | '+' | '.') => {
                if c == '-' && self.c.get(self.i + 1..self.i + 9).is_some_and(|s| s.iter().collect::<String>() == "Infinity") {
                    self.i += 9;
                    return Ok(Bson::Double(f64::NEG_INFINITY));
                }
                self.number()
            }
            Some(_) => {
                let Some(mut word) = self.ident() else { bail!("Valor no válido {}", self.near()) };
                if word == "new" {
                    word = self.ident().ok_or_else(|| anyhow!("Se esperaba un constructor tras «new»"))?;
                }
                match word.as_str() {
                    "true" => return Ok(Bson::Boolean(true)),
                    "false" => return Ok(Bson::Boolean(false)),
                    "null" => return Ok(Bson::Null),
                    "undefined" => return Ok(Bson::Undefined),
                    "NaN" => return Ok(Bson::Double(f64::NAN)),
                    "Infinity" => return Ok(Bson::Double(f64::INFINITY)),
                    "MinKey" | "MaxKey" if !self.lookahead('(') => return Ok(if word == "MinKey" { Bson::MinKey } else { Bson::MaxKey }),
                    "function" => bail!("Celer no ejecuta JavaScript: usa documentos y operadores ($where y funciones no están soportados)"),
                    _ => {}
                }
                if !self.eat('(') {
                    bail!("Identificador no reconocido: {word} (usa comillas para los textos)");
                }
                let args = self.args(')')?;
                constructor(&word, args)
            }
            None => bail!("Falta un valor al final"),
        }
    }
    fn lookahead(&mut self, ch: char) -> bool {
        let save = self.i;
        let found = self.eat(ch);
        self.i = save;
        found
    }
    fn object(&mut self) -> Result<Document> {
        self.expect('{')?;
        let mut d = Document::new();
        loop {
            self.ws();
            if self.eat('}') {
                return Ok(d);
            }
            let key = match self.peek() {
                Some('"' | '\'' | '`') => self.string()?,
                _ => {
                    let start = self.i;
                    while self.peek().is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '$' | '.')) {
                        self.i += 1;
                    }
                    if self.i == start {
                        bail!("Clave no válida {}", self.near());
                    }
                    self.c[start..self.i].iter().collect()
                }
            };
            self.expect(':')?;
            let v = self.value()?;
            d.insert(key, v);
            if !self.eat(',') {
                self.expect('}')?;
                return Ok(d);
            }
        }
    }
    /// Arguments up to `close`, already past the opening bracket.
    fn args(&mut self, close: char) -> Result<Vec<Bson>> {
        let mut out = Vec::new();
        loop {
            if self.eat(close) {
                return Ok(out);
            }
            out.push(self.value()?);
            if !self.eat(',') {
                self.expect(close)?;
                return Ok(out);
            }
        }
    }
}

/// A regular expression with its flags sorted, as BSON wants them (JS's "g" means nothing to the server).
fn regex(pattern: String, flags: String) -> Bson {
    let mut f: Vec<char> = flags.chars().filter(|c| *c != 'g').collect();
    f.sort_unstable();
    f.dedup();
    Bson::RegularExpression(mongodb::bson::Regex { pattern, options: f.into_iter().collect() })
}

fn int_bson(v: i64) -> Bson {
    match i32::try_from(v) {
        Ok(i) => Bson::Int32(i),
        Err(_) => Bson::Int64(v),
    }
}

/// A canonical Extended JSON wrapper ({"$oid": …}, {"$date": …}, …) as the value it stands for.
fn ext_json(d: Document) -> Bson {
    const EXT: &[&str] = &[
        "$oid", "$date", "$numberLong", "$numberInt", "$numberDouble", "$numberDecimal", "$binary", "$uuid", "$timestamp",
        "$minKey", "$maxKey", "$regularExpression", "$symbol",
    ];
    if d.len() == 1 && d.keys().all(|k| EXT.contains(&k.as_str())) {
        // A date given as text the way mongosh prints it ("2024-01-02T03:04:05Z") or as plain date.
        if let Ok(s) = d.get_str("$date") {
            if let Ok(dt) = parse_date(s) {
                return Bson::DateTime(dt);
            }
        }
        if let Ok(b) = Bson::try_from(Bson::Document(d.clone()).into_relaxed_extjson()) {
            return b;
        }
    }
    Bson::Document(d)
}

fn parse_date(s: &str) -> Result<mongodb::bson::DateTime> {
    use chrono::{NaiveDate, NaiveDateTime};
    let s = s.trim();
    let ms = if let Ok(d) = chrono::DateTime::parse_from_rfc3339(s) {
        d.timestamp_millis()
    } else if let Some(d) = ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M"]
        .iter()
        .find_map(|f| NaiveDateTime::parse_from_str(s.trim_end_matches('Z'), f).ok())
    {
        d.and_utc().timestamp_millis()
    } else if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        d.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp_millis()
    } else {
        bail!("Fecha no válida: «{s}» (usa ISODate(\"2024-01-31T10:00:00Z\"))")
    };
    Ok(mongodb::bson::DateTime::from_millis(ms))
}

fn constructor(name: &str, args: Vec<Bson>) -> Result<Bson> {
    let text = |i: usize| -> Option<String> {
        match args.get(i) {
            Some(Bson::String(s)) => Some(s.clone()),
            Some(Bson::Int32(v)) => Some(v.to_string()),
            Some(Bson::Int64(v)) => Some(v.to_string()),
            Some(Bson::Double(v)) => Some(v.to_string()),
            _ => None,
        }
    };
    let num = |i: usize| -> Option<i64> {
        match args.get(i) {
            Some(Bson::Int32(v)) => Some(*v as i64),
            Some(Bson::Int64(v)) => Some(*v),
            Some(Bson::Double(v)) => Some(*v as i64),
            Some(Bson::String(s)) => s.trim().parse().ok(),
            _ => None,
        }
    };
    Ok(match name {
        "ObjectId" => match text(0) {
            Some(s) => Bson::ObjectId(ObjectId::parse_str(&s).map_err(|_| anyhow!("ObjectId no válido: «{s}»"))?),
            None => Bson::ObjectId(ObjectId::new()),
        },
        "ISODate" | "Date" => match args.first() {
            None => Bson::DateTime(mongodb::bson::DateTime::now()),
            Some(Bson::String(s)) => Bson::DateTime(parse_date(s)?),
            Some(_) => Bson::DateTime(mongodb::bson::DateTime::from_millis(num(0).unwrap_or(0))),
        },
        "NumberLong" | "Long" => Bson::Int64(num(0).ok_or_else(|| anyhow!("{name} necesita un número"))?),
        "NumberInt" | "Int32" => Bson::Int32(num(0).ok_or_else(|| anyhow!("{name} necesita un número"))? as i32),
        "Double" => Bson::Double(text(0).and_then(|s| s.parse().ok()).ok_or_else(|| anyhow!("Double necesita un número"))?),
        "NumberDecimal" | "Decimal128" => {
            let s = text(0).ok_or_else(|| anyhow!("{name} necesita un número"))?;
            Bson::Decimal128(s.parse().map_err(|_| anyhow!("Decimal no válido: «{s}»"))?)
        }
        "UUID" => {
            let s = text(0).ok_or_else(|| anyhow!("UUID necesita un texto"))?;
            let u = mongodb::bson::Uuid::parse_str(&s).map_err(|_| anyhow!("UUID no válido: «{s}»"))?;
            Bson::Binary(mongodb::bson::Binary::from_uuid(u))
        }
        "Timestamp" => Bson::Timestamp(mongodb::bson::Timestamp { time: num(0).unwrap_or(0) as u32, increment: num(1).unwrap_or(0) as u32 }),
        "BinData" => {
            use base64::Engine;
            let sub = num(0).unwrap_or(0) as u8;
            let bytes = base64::engine::general_purpose::STANDARD.decode(text(1).unwrap_or_default()).map_err(|_| anyhow!("BinData: base64 no válido"))?;
            Bson::Binary(mongodb::bson::Binary { subtype: sub.into(), bytes })
        }
        "RegExp" => regex(text(0).unwrap_or_default(), text(1).unwrap_or_default()),
        "MinKey" => Bson::MinKey,
        "MaxKey" => Bson::MaxKey,
        _ => bail!("Constructor no soportado: {name}()"),
    })
}

/// Parses one literal value (a document, an array, …).
#[cfg(test)]
fn parse_value(s: &str) -> Result<Bson> {
    let mut l = Lex::new(s);
    let v = l.value()?;
    l.ws();
    if l.peek().is_some() {
        bail!("Sobra texto {}", l.near());
    }
    Ok(v)
}

// ---------------------------------------------------------------------------------------------------------------
// Statements
// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Call {
    pub name: String,
    pub args: Vec<Bson>,
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Use(String),
    Show(String),
    Db { db: Option<String>, call: Call },
    Coll { db: Option<String>, coll: String, call: Call, chain: Vec<Call> },
}

/// Commands `runCommand` may run on a read-only connection.
const READ_COMMANDS: &[&str] = &[
    "find", "aggregate", "count", "distinct", "listCollections", "listIndexes", "listDatabases", "dbStats", "collStats",
    "buildInfo", "buildinfo", "serverStatus", "ping", "hello", "isMaster", "ismaster", "explain", "connectionStatus",
    "hostInfo", "getParameter", "getCmdLineOpts", "replSetGetStatus", "currentOp", "top", "validate", "dataSize",
    "listCommands", "whatsmyuri", "getLog", "usersInfo", "rolesInfo", "getMore", "lockInfo", "features",
];

const WRITE_METHODS: &[&str] = &[
    "insertOne", "insertMany", "insert", "updateOne", "updateMany", "update", "replaceOne", "deleteOne", "deleteMany",
    "remove", "createIndex", "createIndexes", "dropIndex", "dropIndexes", "drop", "renameCollection", "findOneAndUpdate",
    "findOneAndReplace", "findOneAndDelete", "bulkWrite",
];

fn pipeline_writes(p: Option<&Bson>) -> bool {
    match p {
        Some(Bson::Array(stages)) => stages.iter().any(|s| matches!(s, Bson::Document(d) if d.contains_key("$out") || d.contains_key("$merge"))),
        _ => false,
    }
}

impl Stmt {
    /// The statement changes data or structure (refused on read-only connections and by the MCP server).
    pub fn writes(&self) -> bool {
        match self {
            Stmt::Use(_) | Stmt::Show(_) => false,
            Stmt::Coll { call, .. } if call.name == "aggregate" => {
                pipeline_writes(call.args.first()) || call.args.iter().any(|a| matches!(a, Bson::Document(d) if d.contains_key("$out") || d.contains_key("$merge")))
            }
            Stmt::Coll { call, .. } => WRITE_METHODS.contains(&call.name.as_str()),
            Stmt::Db { call, .. } => match call.name.as_str() {
                "runCommand" | "adminCommand" => match call.args.first() {
                    Some(Bson::Document(d)) => {
                        let first = d.keys().next().map(String::as_str).unwrap_or("");
                        !READ_COMMANDS.contains(&first) || (first == "aggregate" && pipeline_writes(d.get("pipeline")))
                            || (first == "explain" && matches!(d.get("explain"), Some(Bson::Document(inner)) if !inner.keys().next().is_some_and(|k| READ_COMMANDS.contains(&k.as_str()))))
                    }
                    _ => true,
                },
                "aggregate" => pipeline_writes(call.args.first()),
                "getCollectionNames" | "getCollectionInfos" | "stats" | "getName" | "version" | "serverStatus" | "hostInfo" => false,
                _ => true,
            },
        }
    }
}

/// Splits a script into statements: `;` or a line break at nesting level 0, unless the next line goes on with
/// `.method(…)` or the line ends in an operator that needs more.
pub fn split(script: &str) -> Vec<String> {
    let c: Vec<char> = script.chars().collect();
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    let mut i = 0;
    let mut last_sig = ' ';
    let flush = |cur: &mut String, out: &mut Vec<String>| {
        let t = cur.trim().to_string();
        if !t.is_empty() {
            out.push(t);
        }
        cur.clear();
    };
    while i < c.len() {
        let ch = c[i];
        match ch {
            '"' | '\'' | '`' => {
                let q = ch;
                cur.push(ch);
                i += 1;
                while i < c.len() && c[i] != q {
                    if c[i] == '\\' && i + 1 < c.len() {
                        cur.push(c[i]);
                        i += 1;
                    }
                    cur.push(c[i]);
                    i += 1;
                }
                if i < c.len() {
                    cur.push(c[i]);
                }
                last_sig = q;
                i += 1;
                continue;
            }
            '/' if c.get(i + 1) == Some(&'/') => {
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
                continue;
            }
            '/' if c.get(i + 1) == Some(&'*') => {
                i += 2;
                while i < c.len() && !(c[i] == '*' && c.get(i + 1) == Some(&'/')) {
                    i += 1;
                }
                i += 2;
                continue;
            }
            '/' if matches!(last_sig, '(' | ',' | ':' | '[' | '{' | '=' | ' ') && depth > 0 => {
                // A regular expression literal.
                cur.push(ch);
                i += 1;
                let mut class = false;
                while i < c.len() && (c[i] != '/' || class) && c[i] != '\n' {
                    if c[i] == '\\' && i + 1 < c.len() {
                        cur.push(c[i]);
                        i += 1;
                    } else if c[i] == '[' {
                        class = true;
                    } else if c[i] == ']' {
                        class = false;
                    }
                    cur.push(c[i]);
                    i += 1;
                }
                if i < c.len() {
                    cur.push(c[i]);
                    i += 1;
                }
                last_sig = '/';
                continue;
            }
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ';' if depth <= 0 => {
                flush(&mut cur, &mut out);
                depth = 0;
                last_sig = ' ';
                i += 1;
                continue;
            }
            '\n' if depth <= 0 => {
                // Does the statement go on in the next line?
                let mut j = i + 1;
                loop {
                    while j < c.len() && c[j].is_whitespace() {
                        j += 1;
                    }
                    if c.get(j) == Some(&'/') && c.get(j + 1) == Some(&'/') {
                        while j < c.len() && c[j] != '\n' {
                            j += 1;
                        }
                        continue;
                    }
                    break;
                }
                let continues = c.get(j) == Some(&'.') || matches!(last_sig, '.' | ',' | '(' | '=');
                if !continues {
                    flush(&mut cur, &mut out);
                    depth = 0;
                    last_sig = ' ';
                    i += 1;
                    continue;
                }
            }
            _ => {}
        }
        cur.push(ch);
        if !ch.is_whitespace() {
            last_sig = ch;
        }
        i += 1;
    }
    flush(&mut cur, &mut out);
    out
}

/// Parses one statement.
pub fn parse_stmt(s: &str) -> Result<Stmt> {
    let mut l = Lex::new(s);
    let first = l.ident().ok_or_else(|| anyhow!("Sentencia no reconocida: se espera db.<colección>.<método>(…), use <base> o show …"))?;
    match first.as_str() {
        "use" => {
            l.ws();
            let rest: String = l.c[l.i..].iter().collect();
            let name = rest.trim().trim_matches(['"', '\'']).to_string();
            if name.is_empty() || name.contains(char::is_whitespace) {
                bail!("use: indica el nombre de una base");
            }
            return Ok(Stmt::Use(name));
        }
        "show" => {
            let what = l.ident().unwrap_or_default();
            return Ok(Stmt::Show(what));
        }
        "db" => {}
        other => bail!("Sentencia no reconocida: «{other}» (Celer acepta db.<colección>.<método>(…), use y show; no ejecuta JavaScript)"),
    }
    let mut db: Option<String> = None;
    let mut segments: Vec<String> = Vec::new();
    loop {
        l.ws();
        if l.eat('[') {
            let v = l.value()?;
            l.expect(']')?;
            let Bson::String(name) = v else { bail!("db[…] necesita el nombre de la colección entre comillas") };
            segments.push(name);
            continue;
        }
        if !l.eat('.') {
            bail!("Sentencia incompleta {}", l.near());
        }
        let name = l.ident().ok_or_else(|| anyhow!("Se esperaba un nombre {}", l.near()))?;
        if l.eat('(') {
            let args = l.args(')')?;
            if segments.is_empty() && name == "getSiblingDB" {
                match args.first() {
                    Some(Bson::String(d)) => db = Some(d.clone()),
                    _ => bail!("getSiblingDB necesita el nombre de la base"),
                }
                continue;
            }
            if segments.is_empty() && name == "getCollection" {
                match args.first() {
                    Some(Bson::String(c)) => segments.push(c.clone()),
                    _ => bail!("getCollection necesita el nombre de la colección"),
                }
                continue;
            }
            let call = Call { name, args };
            if segments.is_empty() {
                l.ws();
                if l.peek().is_some() {
                    bail!("Sobra texto {}", l.near());
                }
                return Ok(Stmt::Db { db, call });
            }
            let mut chain = Vec::new();
            loop {
                if !l.eat('.') {
                    break;
                }
                let m = l.ident().ok_or_else(|| anyhow!("Se esperaba un método {}", l.near()))?;
                l.expect('(')?;
                chain.push(Call { name: m, args: l.args(')')? });
            }
            l.ws();
            if l.peek().is_some() {
                bail!("Sobra texto {}", l.near());
            }
            return Ok(Stmt::Coll { db, coll: segments.join("."), call, chain });
        }
        segments.push(name);
    }
}

pub fn parse_script(script: &str) -> Result<Vec<Stmt>> {
    split(script).iter().map(|s| parse_stmt(s).map_err(|e| anyhow!("{e}\nEn: {}", s.chars().take(120).collect::<String>()))).collect()
}

/// True when any statement of the script writes. A script that does not parse does not run either: false.
pub fn writes(script: &str) -> bool {
    parse_script(script).map(|v| v.iter().any(Stmt::writes)).unwrap_or(false)
}

/// Filter of the MCP server's `run_query`: one statement that only reads, with no server-side JavaScript.
pub fn check_read_query(sql: &str) -> std::result::Result<(), String> {
    let parts = split(sql);
    let [one] = parts.as_slice() else {
        return Err(if parts.is_empty() { "La sentencia está vacía".into() } else { "Solo se admite una sentencia".into() });
    };
    let st = parse_stmt(one).map_err(|e| e.to_string())?;
    if st.writes() {
        return Err("En MongoDB los asistentes solo pueden leer: find, findOne, aggregate (sin $out ni $merge), countDocuments, distinct".into());
    }
    if let Stmt::Db { call, .. } = &st {
        if matches!(call.name.as_str(), "runCommand" | "adminCommand" | "serverStatus" | "hostInfo") {
            return Err("runCommand y adminCommand no están permitidos para asistentes: usa find, aggregate, countDocuments o distinct".into());
        }
    }
    let mut js = false;
    visit(&st, &mut |k, _| js |= matches!(k, "$where" | "$function" | "$accumulator"));
    if js {
        return Err("$where, $function y $accumulator ejecutan JavaScript en el servidor: no están permitidos".into());
    }
    Ok(())
}

/// Every key and "$field" path a statement names, each dotted part on its own (lowercase): what the MCP server
/// compares with the protected fields.
pub fn field_refs(sql: &str) -> Vec<String> {
    let mut out = Vec::new();
    for st in parse_script(sql).unwrap_or_default() {
        visit(&st, &mut |k, v| {
            for name in [Some(k), v.and_then(|s| s.strip_prefix('$'))].into_iter().flatten() {
                for part in name.trim_start_matches('$').split('.') {
                    if !part.is_empty() && !out.iter().any(|o: &String| o == &part.to_lowercase()) {
                        out.push(part.to_lowercase());
                    }
                }
            }
        });
        if let Stmt::Coll { call, .. } = &st {
            if call.name == "distinct" {
                if let Some(Bson::String(f)) = call.args.first() {
                    out.extend(f.split('.').map(str::to_lowercase));
                }
            }
        }
    }
    out
}

/// Calls `f(key, string value)` for every key of every document in a statement's arguments (and `f("", s)` for
/// strings in arrays).
fn visit(st: &Stmt, f: &mut dyn FnMut(&str, Option<&str>)) {
    fn walk(v: &Bson, key: &str, f: &mut dyn FnMut(&str, Option<&str>)) {
        f(key, v.as_str());
        match v {
            Bson::Document(d) => {
                for (k, v) in d {
                    walk(v, k, f);
                }
            }
            Bson::Array(a) => {
                for x in a {
                    walk(x, "", f);
                }
            }
            _ => {}
        }
    }
    let calls: Vec<&Call> = match st {
        Stmt::Coll { call, chain, .. } => std::iter::once(call).chain(chain.iter()).collect(),
        Stmt::Db { call, .. } => vec![call],
        _ => vec![],
    };
    for c in calls {
        for a in &c.args {
            walk(a, "", f);
        }
    }
}

/// The connection names its server with a mongodb:// or mongodb+srv:// string.
pub fn uses_uri(cfg: &ConnConfig) -> bool {
    [cfg.odbc_conn_str.trim(), cfg.host.trim()].iter().any(|s| s.starts_with("mongodb://") || s.starts_with("mongodb+srv://"))
}

// ---------------------------------------------------------------------------------------------------------------
// BSON → grid
// ---------------------------------------------------------------------------------------------------------------

pub fn type_name(v: &Bson) -> &'static str {
    match v {
        Bson::Double(_) => "double",
        Bson::String(_) => "string",
        Bson::Document(_) => "object",
        Bson::Array(_) => "array",
        Bson::Binary(_) => "binData",
        Bson::Undefined => "undefined",
        Bson::ObjectId(_) => "objectId",
        Bson::Boolean(_) => "bool",
        Bson::DateTime(_) => "date",
        Bson::Null => "null",
        Bson::RegularExpression(_) => "regex",
        Bson::JavaScriptCode(_) | Bson::JavaScriptCodeWithScope(_) => "javascript",
        Bson::Int32(_) => "int",
        Bson::Timestamp(_) => "timestamp",
        Bson::Int64(_) => "long",
        Bson::Decimal128(_) => "decimal",
        Bson::MinKey => "minKey",
        Bson::MaxKey => "maxKey",
        Bson::Symbol(_) => "symbol",
        Bson::DbPointer(_) => "dbPointer",
    }
}

fn kind_of(t: &str) -> ColKind {
    match t {
        "double" | "int" | "long" | "decimal" => ColKind::Number,
        "string" | "objectId" | "symbol" => ColKind::Text,
        "bool" => ColKind::Bool,
        "date" => ColKind::Date,
        "binData" => ColKind::Binary,
        _ => ColKind::Other,
    }
}

fn fmt_date(d: mongodb::bson::DateTime) -> String {
    match chrono::DateTime::from_timestamp_millis(d.timestamp_millis()) {
        Some(t) if d.timestamp_millis() % 1000 == 0 => t.format("%Y-%m-%d %H:%M:%S").to_string(),
        Some(t) => t.format("%Y-%m-%d %H:%M:%S%.3f").to_string(),
        None => d.timestamp_millis().to_string(),
    }
}

/// Compact relaxed Extended JSON, as mongosh users read it.
pub fn to_json(v: &Bson) -> String {
    v.clone().into_relaxed_extjson().to_string()
}

pub fn cell(v: &Bson) -> Cell {
    match v {
        Bson::Null | Bson::Undefined => Cell::Null,
        Bson::Boolean(b) => Cell::Bool(*b),
        Bson::Int32(i) => Cell::Int(*i as i64),
        Bson::Int64(i) => Cell::int(*i),
        Bson::Double(f) => Cell::num(*f),
        Bson::Decimal128(d) => Cell::Text(d.to_string()),
        Bson::String(s) | Bson::Symbol(s) => Cell::Text(s.clone()),
        Bson::ObjectId(o) => Cell::Text(o.to_hex()),
        Bson::DateTime(d) => Cell::Text(fmt_date(*d)),
        Bson::Binary(b) if b.subtype == mongodb::bson::spec::BinarySubtype::Uuid => {
            Cell::Text(mongodb::bson::Uuid::from_bytes(b.bytes.clone().try_into().unwrap_or([0; 16])).to_string())
        }
        Bson::Binary(b) => Cell::hex(&b.bytes, 256),
        Bson::RegularExpression(r) => Cell::Text(format!("/{}/{}", r.pattern, r.options)),
        Bson::Timestamp(t) => Cell::Text(format!("Timestamp({}, {})", t.time, t.increment)),
        other => Cell::Text(to_json(other)),
    }
}

/// Columns of a batch: the union of the top-level fields in first-seen order, `_id` first, each with the type its
/// values share ("mixed" when they differ, the widest one when they are all numbers).
fn columns_of(docs: &[Document]) -> Vec<ColumnInfo> {
    if crate::model::whole_documents() {
        return vec![ColumnInfo { name: DOCUMENT_COL.into(), type_name: "object".into(), kind: ColKind::Other }];
    }
    let mut names: Vec<String> = Vec::new();
    let mut types: HashMap<String, &'static str> = HashMap::new();
    for d in docs {
        for (k, v) in d {
            if !types.contains_key(k) && !names.contains(k) {
                names.push(k.clone());
            }
            if matches!(v, Bson::Null | Bson::Undefined) {
                continue;
            }
            let t = type_name(v);
            types
                .entry(k.clone())
                .and_modify(|cur| {
                    // Numbers of different types take the widest one (int < long < double < decimal), so an
                    // edit written back for the column keeps a NumberLong a long instead of narrowing it to int.
                    let rank = |x: &str| ["int", "long", "double", "decimal"].iter().position(|n| *n == x);
                    if *cur != t {
                        *cur = match (rank(cur), rank(t)) {
                            (Some(a), Some(b)) if b > a => t,
                            (Some(_), Some(_)) => cur,
                            _ => "mixed",
                        };
                    }
                })
                .or_insert(t);
        }
    }
    if let Some(p) = names.iter().position(|n| n == "_id") {
        let id = names.remove(p);
        names.insert(0, id);
    }
    names
        .into_iter()
        .map(|n| {
            let t = types.get(&n).copied().unwrap_or("null");
            ColumnInfo { name: n, type_name: t.into(), kind: kind_of(t) }
        })
        .collect()
}

/// The one column of a whole-document export (see `model::set_whole_documents`).
pub const DOCUMENT_COL: &str = "document";

fn row_of(d: &Document, cols: &[String]) -> Vec<Cell> {
    if crate::model::whole_documents() {
        return vec![Cell::Text(to_json(&Bson::Document(d.clone())))];
    }
    cols.iter().map(|c| d.get(c).map(cell).unwrap_or(Cell::Null)).collect()
}

// ---------------------------------------------------------------------------------------------------------------
// Driver
// ---------------------------------------------------------------------------------------------------------------

struct Open {
    cursor: Cursor<Document>,
    cols: Vec<String>,
    peeked: Option<Document>,
    warned: bool,
}

struct CancelState {
    client: Client,
    tag: String,
    busy: AtomicBool,
    cancelled: AtomicBool,
}

pub struct MongoDriver {
    client: Client,
    db: String,
    read_only: bool,
    open: Option<Open>,
    cancel: Arc<CancelState>,
    broken: bool,
}

/// The connection's URI and its credential: a mongodb:// or mongodb+srv:// string (the connection string field, or
/// the host field), or one built from host, port, database and the extra options ("k=v" by & ; or lines).
pub fn client_options(cfg: &ConnConfig) -> Result<ClientOptions> {
    let uri_field = [cfg.odbc_conn_str.trim(), cfg.host.trim()].into_iter().find(|s| s.starts_with("mongodb://") || s.starts_with("mongodb+srv://"));
    debug_assert_eq!(uri_field.is_some(), uses_uri(cfg));
    let tunnelled = !cfg.ssh.forwarded_to.is_empty();
    let mut opts = match uri_field {
        Some(uri) if !tunnelled => ClientOptions::parse(uri).run().map_err(|e| anyhow!("Cadena de conexión de MongoDB no válida: {e}"))?,
        _ => {
            let host = if uri_field.is_some() || cfg.host.trim().is_empty() { "localhost" } else { cfg.host.trim() };
            let host = if host.contains(':') && !host.starts_with('[') { format!("[{host}]") } else { host.to_string() };
            let port = cfg.port.unwrap_or(DEFAULT_PORT);
            let extra: Vec<String> = cfg.extra.split(['&', ';', '\n']).map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect();
            let mut uri = format!("mongodb://{host}:{port}/");
            if !extra.is_empty() {
                uri.push('?');
                uri.push_str(&extra.join("&"));
            }
            let mut o = ClientOptions::parse(&uri).run().map_err(|e| anyhow!("Opciones de MongoDB no válidas: {e}"))?;
            let tls = matches!(cfg.encryption.as_str(), "required" | "require" | "verify-full" | "verify-ca" | "strict" | "tls" | "on");
            if tls && o.tls.is_none() {
                o.tls = Some(Tls::Enabled(TlsOptions::builder().allow_invalid_certificates(cfg.trust_cert).build()));
            }
            if tunnelled {
                // Through the tunnel there is one reachable member: talk to it directly.
                o.direct_connection = Some(true);
            }
            o
        }
    };
    let user = cfg.user.trim();
    let password = cfg.password.clone().filter(|p| !p.is_empty());
    match opts.credential.as_mut() {
        Some(c) => {
            if c.password.is_none() {
                c.password = password;
            }
        }
        None if !user.is_empty() => {
            let source = if cfg.extra.to_ascii_lowercase().contains("authsource=") { None } else { Some("admin".to_string()) };
            opts.credential = Some(Credential::builder().username(user.to_string()).password(password).source(source).build());
        }
        None => {}
    }
    opts.app_name = Some("Celer".into());
    opts.connect_timeout.get_or_insert(Duration::from_secs(10));
    opts.server_selection_timeout.get_or_insert(Duration::from_secs(10));
    Ok(opts)
}

/// The database a connection opens in: the database field, else the URI's, else "test" (as mongosh).
fn default_db(cfg: &ConnConfig, opts: &ClientOptions) -> String {
    if !cfg.database.trim().is_empty() {
        return cfg.database.trim().to_string();
    }
    opts.default_database.clone().filter(|d| !d.is_empty()).unwrap_or_else(|| "test".into())
}

fn mongo_err(e: mongodb::error::Error) -> anyhow::Error {
    use mongodb::error::ErrorKind;
    match *e.kind {
        ErrorKind::Command(ref c) => anyhow!("{} ({}, código {})", c.message, c.code_name, c.code),
        ErrorKind::Write(mongodb::error::WriteFailure::WriteError(ref w)) => anyhow!("{} (código {})", w.message, w.code),
        ErrorKind::ServerSelection { .. } => anyhow!("No se pudo contactar con el servidor MongoDB: {e}"),
        ErrorKind::Authentication { ref message, .. } => anyhow!("Autenticación fallida: {message}"),
        _ => anyhow!("{e}"),
    }
}

fn int_of(v: Option<&Bson>) -> i64 {
    match v {
        Some(Bson::Int32(i)) => *i as i64,
        Some(Bson::Int64(i)) => *i,
        Some(Bson::Double(f)) => *f as i64,
        _ => 0,
    }
}

fn doc_arg(c: &Call, i: usize) -> Result<Document> {
    match c.args.get(i) {
        None | Some(Bson::Null) | Some(Bson::Undefined) => Ok(Document::new()),
        Some(Bson::Document(d)) => Ok(d.clone()),
        Some(other) => bail!("{}: el argumento {} debe ser un documento {{…}}, no {}", c.name, i + 1, type_name(other)),
    }
}

fn index_name(keys: &Document) -> String {
    keys.iter()
        .map(|(k, v)| {
            let v = match v {
                Bson::String(s) => s.clone(),
                other => int_of(Some(other)).to_string(),
            };
            format!("{k}_{v}")
        })
        .collect::<Vec<_>>()
        .join("_")
}

fn is_ident(s: &str) -> bool {
    let mut ch = s.chars();
    ch.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == '$') && ch.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}

fn quote(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| format!("\"{s}\""))
}

impl MongoDriver {
    pub fn connect(cfg: ConnConfig) -> Result<MongoDriver> {
        let opts = client_options(&cfg)?;
        let db = default_db(&cfg, &opts);
        let client = Client::with_options(opts).map_err(mongo_err)?;
        // The client connects lazily: a ping now turns a wrong host or password into an error at connect time.
        client.database(&db).run_command(doc! { "ping": 1 }).run().map_err(mongo_err)?;
        let tag = format!("celer-{}", uuid::Uuid::new_v4().simple());
        let cancel = Arc::new(CancelState { client: client.clone(), tag, busy: AtomicBool::new(false), cancelled: AtomicBool::new(false) });
        let mut d = MongoDriver { client, db, read_only: cfg.read_only, open: None, cancel, broken: false };
        let startup = cfg.startup_sql.trim();
        if !startup.is_empty() {
            d.execute(startup, 1).map_err(|e| anyhow!("Script de inicio: {e}"))?;
        }
        Ok(d)
    }

    fn command(&mut self, db: &str, mut cmd: Document) -> Result<Document> {
        cmd.insert("comment", self.cancel.tag.clone());
        let r = self.client.database(db).run_command(cmd).run();
        self.track(r)
    }

    fn track<T>(&mut self, r: std::result::Result<T, mongodb::error::Error>) -> Result<T> {
        r.map_err(|e| {
            // No server to select mid-session is a lost connection too: through an SSH tunnel whose bastion restarted,
            // the driver only sees its local port refused until the session opens a new tunnel.
            if matches!(
                *e.kind,
                mongodb::error::ErrorKind::Io(_)
                    | mongodb::error::ErrorKind::ConnectionPoolCleared { .. }
                    | mongodb::error::ErrorKind::ServerSelection { .. }
            ) {
                self.broken = true;
            }
            if self.cancel.cancelled.load(Ordering::Relaxed) {
                anyhow!("Consulta cancelada")
            } else {
                mongo_err(e)
            }
        })
    }

    fn cursor(&mut self, db: &str, mut cmd: Document, batch: usize) -> Result<Cursor<Document>> {
        cmd.insert("comment", self.cancel.tag.clone());
        let r = self.client.database(db).run_cursor_command(cmd).batch_size(batch.clamp(1, 100_000) as u32).comment(Bson::String(self.cancel.tag.clone())).run();
        self.track(r)
    }

    /// Reads up to `n` documents of `cur` (one more is peeked to know if there are more).
    fn read(&mut self, cursor: &mut Cursor<Document>, peeked: &mut Option<Document>, n: usize) -> Result<(Vec<Document>, bool)> {
        let mut docs = Vec::with_capacity(n.min(10_000));
        if let Some(d) = peeked.take() {
            docs.push(d);
        }
        while docs.len() < n {
            match cursor.next() {
                Some(r) => docs.push(self.track(r)?),
                None => return Ok((docs, false)),
            }
        }
        match cursor.next() {
            Some(r) => {
                *peeked = Some(self.track(r)?);
                Ok((docs, true))
            }
            None => Ok((docs, false)),
        }
    }

    /// A cursor read into a result: the first one with more rows stays open, later ones are cut at `fetch`.
    fn cursor_result(&mut self, mut cursor: Cursor<Document>, fetch: usize, out: &mut ExecOutput) -> Result<()> {
        let mut peeked = None;
        let (docs, more) = self.read(&mut cursor, &mut peeked, fetch)?;
        let mut columns = columns_of(&docs);
        if columns.is_empty() {
            // No documents: still a result (an empty grid), not a statement without one.
            columns.push(ColumnInfo { name: "_id".into(), type_name: "null".into(), kind: ColKind::Other });
        }
        let cols: Vec<String> = columns.iter().map(|c| c.name.clone()).collect();
        let rows = docs.iter().map(|d| row_of(d, &cols)).collect();
        let keep = more && self.open.is_none();
        if more && !keep {
            out.messages.push(format!("Resultado cortado en {fetch} documentos: solo el primer resultado de un script se puede seguir leyendo."));
        }
        out.results.push(ResultSet { columns, rows, has_more: keep, rows_affected: None });
        if keep {
            self.open = Some(Open { cursor, cols, peeked, warned: false });
        }
        Ok(())
    }

    fn docs_result(&mut self, docs: Vec<Document>, out: &mut ExecOutput) {
        let columns = columns_of(&docs);
        let cols: Vec<String> = columns.iter().map(|c| c.name.clone()).collect();
        let rows = docs.iter().map(|d| row_of(d, &cols)).collect();
        out.results.push(ResultSet { columns, rows, has_more: false, rows_affected: None });
    }

    fn values_result(&mut self, name: &str, values: Vec<Bson>, out: &mut ExecOutput) {
        let docs = values.into_iter().map(|v| doc! { name: v }).collect();
        self.docs_result(docs, out);
    }

    fn write_result(&mut self, reply: &Document, n: i64, out: &mut ExecOutput) -> Result<()> {
        if let Ok(errs) = reply.get_array("writeErrors") {
            let msgs: Vec<String> = errs.iter().filter_map(|e| e.as_document()).map(|e| format!("{} (código {})", e.get_str("errmsg").unwrap_or(""), int_of(e.get("code")))).collect();
            bail!("{}", msgs.join("\n"));
        }
        if let Ok(wce) = reply.get_document("writeConcernError") {
            out.messages.push(format!("Aviso de write concern: {}", wce.get_str("errmsg").unwrap_or("")));
        }
        out.results.push(ResultSet::count(n));
        Ok(())
    }

    fn run(&mut self, st: Stmt, fetch: usize, out: &mut ExecOutput) -> Result<()> {
        match st {
            Stmt::Use(db) => {
                self.db = db.clone();
                out.messages.push(format!("Base actual: {db}"));
                Ok(())
            }
            Stmt::Show(what) => match what.as_str() {
                "dbs" | "databases" => {
                    let names = self.databases()?;
                    self.values_result("name", names.into_iter().map(Bson::String).collect(), out);
                    Ok(())
                }
                "collections" | "tables" => {
                    let names = self.collection_names(&self.db.clone(), None)?;
                    self.values_result("name", names.into_iter().map(|(n, _)| Bson::String(n)).collect(), out);
                    Ok(())
                }
                other => bail!("show {other}: Celer entiende show dbs y show collections"),
            },
            Stmt::Db { db, call } => self.run_db(db, call, fetch, out),
            Stmt::Coll { db, coll, call, chain } => self.run_coll(db, coll, call, chain, fetch, out),
        }
    }

    fn run_db(&mut self, db: Option<String>, call: Call, fetch: usize, out: &mut ExecOutput) -> Result<()> {
        let dbn = db.clone().unwrap_or_else(|| self.db.clone());
        match call.name.as_str() {
            "getCollectionNames" => {
                let names = self.collection_names(&dbn, None)?;
                self.values_result("name", names.into_iter().map(|(n, _)| Bson::String(n)).collect(), out);
            }
            "getCollectionInfos" => {
                let filter = doc_arg(&call, 0)?;
                let c = self.cursor(&dbn, doc! { "listCollections": 1, "filter": filter }, fetch + 1)?;
                self.cursor_result(c, fetch, out)?;
            }
            "getName" => self.values_result("name", vec![Bson::String(dbn)], out),
            "aggregate" => {
                // Database-level stages ($currentOp, $listLocalSessions, $documents).
                let pipeline = match call.args.first() {
                    Some(Bson::Array(a)) => a.clone(),
                    _ => bail!("db.aggregate necesita un pipeline [ … ]"),
                };
                let target = if pipeline.first().and_then(Bson::as_document).is_some_and(|d| d.contains_key("$currentOp")) { "admin".to_string() } else { dbn };
                let mut cmd = doc! { "aggregate": 1, "pipeline": pipeline, "cursor": { "batchSize": (fetch + 1) as i64 } };
                cmd.extend(doc_arg(&call, 1)?);
                let c = self.cursor(&target, cmd, fetch + 1)?;
                self.cursor_result(c, fetch, out)?;
            }
            "stats" => {
                let r = self.command(&dbn, doc! { "dbStats": 1 })?;
                self.docs_result(vec![r], out);
            }
            "version" => {
                let v = self.version()?;
                self.values_result("version", vec![Bson::String(v)], out);
            }
            "serverStatus" | "hostInfo" => {
                let r = self.command("admin", doc! { call.name.clone(): 1 })?;
                self.docs_result(vec![r], out);
            }
            "runCommand" | "adminCommand" => {
                let cmd = doc_arg(&call, 0)?;
                let target = if call.name == "adminCommand" { "admin".to_string() } else { dbn };
                let first = cmd.keys().next().cloned().unwrap_or_default();
                if matches!(first.as_str(), "find" | "aggregate" | "listCollections" | "listIndexes") {
                    let mut cmd = cmd;
                    if first == "aggregate" && !cmd.contains_key("cursor") {
                        cmd.insert("cursor", doc! {});
                    }
                    let c = self.cursor(&target, cmd, fetch + 1)?;
                    self.cursor_result(c, fetch, out)?;
                } else {
                    let r = self.command(&target, cmd)?;
                    self.docs_result(vec![r], out);
                }
            }
            "createCollection" => {
                let Some(Bson::String(name)) = call.args.first() else { bail!("createCollection necesita el nombre") };
                let mut cmd = doc! { "create": name.clone() };
                cmd.extend(doc_arg(&call, 1)?);
                self.command(&dbn, cmd)?;
                out.messages.push(format!("Colección {name} creada"));
                out.results.push(ResultSet::count(0));
            }
            "createView" => {
                let (Some(Bson::String(name)), Some(Bson::String(source))) = (call.args.first(), call.args.get(1)) else {
                    bail!("createView(nombre, origen, [etapas])")
                };
                let pipeline = call.args.get(2).cloned().unwrap_or(Bson::Array(vec![]));
                let mut cmd = doc! { "create": name.clone(), "viewOn": source.clone(), "pipeline": pipeline };
                cmd.extend(doc_arg(&call, 3)?);
                self.command(&dbn, cmd)?;
                out.messages.push(format!("Vista {name} creada"));
                out.results.push(ResultSet::count(0));
            }
            "dropDatabase" => {
                self.command(&dbn, doc! { "dropDatabase": 1 })?;
                out.messages.push(format!("Base {dbn} eliminada"));
                out.results.push(ResultSet::count(0));
            }
            other => bail!("db.{other}() no está soportado"),
        }
        Ok(())
    }

    fn run_coll(&mut self, db: Option<String>, coll: String, call: Call, chain: Vec<Call>, fetch: usize, out: &mut ExecOutput) -> Result<()> {
        let dbn = db.unwrap_or_else(|| self.db.clone());
        let name = call.name.as_str();
        if !chain.is_empty() && !matches!(name, "find" | "aggregate") {
            bail!("{name}() no admite métodos encadenados");
        }
        match name {
            "find" | "findOne" => {
                let mut cmd = doc! { "find": coll.clone(), "filter": doc_arg(&call, 0)? };
                let proj = doc_arg(&call, 1)?;
                if !proj.is_empty() {
                    cmd.insert("projection", proj);
                }
                let mut count = false;
                if name == "findOne" {
                    // No singleBatch: on a view the server runs the find as an aggregation, which refuses it.
                    cmd.insert("limit", 1);
                }
                for m in &chain {
                    let arg = m.args.first().cloned();
                    match m.name.as_str() {
                        "sort" => {
                            cmd.insert("sort", doc_arg(m, 0)?);
                        }
                        "projection" | "project" => {
                            cmd.insert("projection", doc_arg(m, 0)?);
                        }
                        "skip" => {
                            cmd.insert("skip", int_of(arg.as_ref()));
                        }
                        "limit" => {
                            let n = int_of(arg.as_ref());
                            if n != 0 {
                                cmd.insert("limit", n.abs());
                            }
                        }
                        "hint" => {
                            cmd.insert("hint", arg.unwrap_or(Bson::Null));
                        }
                        "collation" => {
                            cmd.insert("collation", doc_arg(m, 0)?);
                        }
                        "maxTimeMS" => {
                            cmd.insert("maxTimeMS", int_of(arg.as_ref()));
                        }
                        "min" | "max" => {
                            cmd.insert(m.name.clone(), doc_arg(m, 0)?);
                        }
                        "allowDiskUse" => {
                            cmd.insert("allowDiskUse", true);
                        }
                        "count" | "itcount" | "size" => count = true,
                        "toArray" | "pretty" | "batchSize" | "comment" => {}
                        other => bail!("find().{other}() no está soportado"),
                    }
                }
                if count {
                    let mut pipeline = vec![Bson::Document(doc! { "$match": cmd.get_document("filter").cloned().unwrap_or_default() })];
                    if let Some(s) = cmd.get("skip") {
                        pipeline.push(Bson::Document(doc! { "$skip": s.clone() }));
                    }
                    if let Some(l) = cmd.get("limit") {
                        pipeline.push(Bson::Document(doc! { "$limit": l.clone() }));
                    }
                    let n = self.count_pipeline(&dbn, &coll, pipeline)?;
                    self.values_result("count", vec![Bson::Int64(n)], out);
                    return Ok(());
                }
                let limit = int_of(cmd.get("limit"));
                let batch = if limit > 0 { (limit as usize).min(fetch + 1) } else { fetch + 1 };
                cmd.insert("batchSize", batch as i64);
                let c = self.cursor(&dbn, cmd, fetch + 1)?;
                self.cursor_result(c, fetch, out)?;
            }
            "aggregate" => {
                let pipeline = match call.args.first() {
                    Some(Bson::Array(a)) => a.clone(),
                    None => vec![],
                    _ => call.args.iter().filter(|a| matches!(a, Bson::Document(_))).cloned().collect(),
                };
                let mut cmd = doc! { "aggregate": coll.clone(), "pipeline": pipeline, "cursor": { "batchSize": (fetch + 1) as i64 } };
                if matches!(call.args.first(), Some(Bson::Array(_))) {
                    cmd.extend(doc_arg(&call, 1)?);
                }
                for m in &chain {
                    if !matches!(m.name.as_str(), "toArray" | "pretty") {
                        bail!("aggregate().{}() no está soportado", m.name);
                    }
                }
                let c = self.cursor(&dbn, cmd, fetch + 1)?;
                self.cursor_result(c, fetch, out)?;
            }
            "countDocuments" | "count" => {
                let mut pipeline = vec![Bson::Document(doc! { "$match": doc_arg(&call, 0)? })];
                let opts = doc_arg(&call, 1)?;
                if let Some(s) = opts.get("skip") {
                    pipeline.push(Bson::Document(doc! { "$skip": s.clone() }));
                }
                if let Some(l) = opts.get("limit") {
                    pipeline.push(Bson::Document(doc! { "$limit": l.clone() }));
                }
                let n = self.count_pipeline(&dbn, &coll, pipeline)?;
                self.values_result("count", vec![Bson::Int64(n)], out);
            }
            "estimatedDocumentCount" => {
                let r = self.command(&dbn, doc! { "count": coll.clone() })?;
                self.values_result("count", vec![Bson::Int64(int_of(r.get("n")))], out);
            }
            "distinct" => {
                let Some(Bson::String(key)) = call.args.first() else { bail!("distinct necesita el nombre del campo") };
                let key = key.clone();
                let r = self.command(&dbn, doc! { "distinct": coll.clone(), "key": key.clone(), "query": doc_arg(&call, 1)? })?;
                let values = r.get_array("values").cloned().unwrap_or_default();
                self.values_result(&key, values, out);
            }
            "getIndexes" => {
                let c = self.cursor(&dbn, doc! { "listIndexes": coll.clone() }, fetch + 1)?;
                self.cursor_result(c, fetch, out)?;
            }
            "insertOne" | "insertMany" | "insert" => {
                let docs: Vec<Document> = match (name, call.args.first()) {
                    ("insertOne", Some(Bson::Document(d))) => vec![d.clone()],
                    ("insertMany" | "insert", Some(Bson::Array(a))) => a.iter().map(|v| v.as_document().cloned().ok_or_else(|| anyhow!("{name}: cada elemento debe ser un documento"))).collect::<Result<_>>()?,
                    ("insert", Some(Bson::Document(d))) => vec![d.clone()],
                    _ => bail!("{name}: falta el documento"),
                };
                let mut ids = Vec::new();
                let docs: Vec<Bson> = docs
                    .into_iter()
                    .map(|mut d| {
                        if !d.contains_key("_id") {
                            let mut with = doc! { "_id": ObjectId::new() };
                            with.extend(d);
                            d = with;
                        }
                        ids.push(d.get("_id").cloned().unwrap_or(Bson::Null));
                        Bson::Document(d)
                    })
                    .collect();
                let mut cmd = doc! { "insert": coll.clone(), "documents": docs };
                cmd.extend(doc_arg(&call, 1)?);
                let r = self.command(&dbn, cmd)?;
                let n = int_of(r.get("n"));
                if ids.len() <= 5 {
                    out.messages.push(format!("Insertados: {}", ids.iter().map(|i| match i {
                        Bson::ObjectId(o) => format!("ObjectId(\"{o}\")"),
                        other => to_json(other),
                    }).collect::<Vec<_>>().join(", ")));
                }
                self.write_result(&r, n, out)?;
            }
            "updateOne" | "updateMany" | "replaceOne" | "update" => {
                let filter = doc_arg(&call, 0)?;
                let u = call.args.get(1).cloned().ok_or_else(|| anyhow!("{name}: falta la modificación"))?;
                match (&u, name) {
                    (Bson::Document(d), "replaceOne") if d.keys().any(|k| k.starts_with('$')) => bail!("replaceOne: el documento de reemplazo no puede llevar operadores $"),
                    (Bson::Document(d), "updateOne" | "updateMany") if !d.keys().all(|k| k.starts_with('$')) => {
                        bail!("{name}: la modificación necesita operadores ($set, $unset, $inc…); para sustituir el documento usa replaceOne")
                    }
                    (Bson::Document(_) | Bson::Array(_), _) => {}
                    _ => bail!("{name}: la modificación debe ser un documento o un pipeline"),
                }
                let opts = doc_arg(&call, 2)?;
                let multi = name == "updateMany" || (name == "update" && opts.get_bool("multi").unwrap_or(false));
                let mut stmt = doc! { "q": filter, "u": u, "multi": multi };
                for k in ["upsert", "arrayFilters", "hint", "collation"] {
                    if let Some(v) = opts.get(k) {
                        stmt.insert(k, v.clone());
                    }
                }
                let r = self.command(&dbn, doc! { "update": coll.clone(), "updates": [stmt] })?;
                let matched = int_of(r.get("n"));
                let modified = int_of(r.get("nModified"));
                let upserted = r.get_array("upserted").map(|a| a.len()).unwrap_or(0);
                out.messages.push(format!("Coincidencias: {matched} · modificados: {modified}{}", if upserted > 0 { format!(" · insertados (upsert): {upserted}") } else { String::new() }));
                self.write_result(&r, matched, out)?;
            }
            "deleteOne" | "deleteMany" | "remove" => {
                let filter = doc_arg(&call, 0)?;
                let one = name == "deleteOne" || (name == "remove" && matches!(call.args.get(1), Some(Bson::Boolean(true))));
                let mut stmt = doc! { "q": filter, "limit": if one { 1 } else { 0 } };
                let opts = doc_arg(&call, 1).unwrap_or_default();
                for k in ["hint", "collation"] {
                    if let Some(v) = opts.get(k) {
                        stmt.insert(k, v.clone());
                    }
                }
                let r = self.command(&dbn, doc! { "delete": coll.clone(), "deletes": [stmt] })?;
                let n = int_of(r.get("n"));
                self.write_result(&r, n, out)?;
            }
            "createIndex" | "createIndexes" => {
                let keys: Vec<Document> = match (name, call.args.first()) {
                    ("createIndex", Some(Bson::Document(d))) => vec![d.clone()],
                    ("createIndexes", Some(Bson::Array(a))) => a.iter().filter_map(|v| v.as_document().cloned()).collect(),
                    _ => bail!("{name}: faltan las claves del índice"),
                };
                let opts = doc_arg(&call, 1)?;
                let single = keys.len() == 1;
                let indexes: Vec<Bson> = keys
                    .into_iter()
                    .map(|k| {
                        let mut ix = doc! { "key": k.clone() };
                        ix.extend(opts.clone());
                        // A name given in the options names a single index; several get one each from their keys.
                        if !single || !ix.contains_key("name") {
                            ix.insert("name", index_name(&k));
                        }
                        Bson::Document(ix)
                    })
                    .collect();
                let names: Vec<String> = indexes.iter().filter_map(|i| i.as_document().and_then(|d| d.get_str("name").ok()).map(String::from)).collect();
                self.command(&dbn, doc! { "createIndexes": coll.clone(), "indexes": indexes })?;
                out.messages.push(format!("Índice creado: {}", names.join(", ")));
                out.results.push(ResultSet::count(0));
            }
            "dropIndex" | "dropIndexes" => {
                let index = match call.args.first() {
                    Some(v @ (Bson::String(_) | Bson::Document(_) | Bson::Array(_))) => v.clone(),
                    None if name == "dropIndexes" => Bson::String("*".into()),
                    _ => bail!("{name}: indica el nombre o las claves del índice"),
                };
                self.command(&dbn, doc! { "dropIndexes": coll.clone(), "index": index })?;
                out.messages.push("Índice eliminado".into());
                out.results.push(ResultSet::count(0));
            }
            "drop" => {
                self.command(&dbn, doc! { "drop": coll.clone() })?;
                out.messages.push(format!("Colección {coll} eliminada"));
                out.results.push(ResultSet::count(0));
            }
            "renameCollection" => {
                let Some(Bson::String(to)) = call.args.first() else { bail!("renameCollection necesita el nombre nuevo") };
                let drop_target = matches!(call.args.get(1), Some(Bson::Boolean(true)));
                self.command("admin", doc! { "renameCollection": format!("{dbn}.{coll}"), "to": format!("{dbn}.{to}"), "dropTarget": drop_target })?;
                out.messages.push(format!("Colección renombrada a {to}"));
                out.results.push(ResultSet::count(0));
            }
            other => bail!("{other}() no está soportado (Celer entiende find, findOne, aggregate, countDocuments, distinct, insert/update/replace/delete, createIndex, dropIndex, drop)"),
        }
        Ok(())
    }

    fn count_pipeline(&mut self, db: &str, coll: &str, mut pipeline: Vec<Bson>) -> Result<i64> {
        pipeline.push(Bson::Document(doc! { "$count": "n" }));
        let mut c = self.cursor(db, doc! { "aggregate": coll, "pipeline": pipeline, "cursor": {} }, 1)?;
        let mut peek = None;
        let (docs, _) = self.read(&mut c, &mut peek, 1)?;
        Ok(docs.first().map(|d| int_of(d.get("n"))).unwrap_or(0))
    }

    fn collection_names(&mut self, db: &str, kind: Option<&str>) -> Result<Vec<(String, String)>> {
        let mut filter = Document::new();
        if let Some(k) = kind {
            filter.insert("type", k);
        }
        let mut c = self.cursor(db, doc! { "listCollections": 1, "filter": filter, "nameOnly": true, "authorizedCollections": true }, 1000)?;
        let mut peek = None;
        let (docs, _) = self.read(&mut c, &mut peek, usize::MAX - 1)?;
        let mut out: Vec<(String, String)> = docs.iter().filter_map(|d| Some((d.get_str("name").ok()?.to_string(), d.get_str("type").unwrap_or("collection").to_string()))).collect();
        out.sort();
        Ok(out)
    }

    fn sample(&mut self, db: &str, coll: &str, n: i64) -> Result<Vec<Document>> {
        let mut c = self.cursor(db, doc! { "aggregate": coll, "pipeline": [{ "$sample": { "size": n } }], "cursor": {} }, n as usize)?;
        let mut peek = None;
        Ok(self.read(&mut c, &mut peek, n as usize)?.0)
    }

    /// Fields of a sample: (name, types seen with their counts, documents that have it), `_id` first.
    fn fields(&mut self, db: &str, coll: &str) -> Result<(Vec<(String, Vec<(String, usize)>, usize)>, usize)> {
        let docs = self.sample(db, coll, SAMPLE)?;
        let mut order: Vec<String> = Vec::new();
        let mut stats: HashMap<String, (Vec<(String, usize)>, usize)> = HashMap::new();
        for d in &docs {
            for (k, v) in d {
                let e = stats.entry(k.clone()).or_insert_with(|| {
                    order.push(k.clone());
                    (Vec::new(), 0)
                });
                e.1 += 1;
                let t = type_name(v);
                match e.0.iter_mut().find(|(n, _)| n == t) {
                    Some(x) => x.1 += 1,
                    None => e.0.push((t.to_string(), 1)),
                }
            }
        }
        if let Some(p) = order.iter().position(|n| n == "_id") {
            let id = order.remove(p);
            order.insert(0, id);
        }
        let out = order
            .into_iter()
            .map(|n| {
                let (mut types, seen) = stats.remove(&n).unwrap_or_default();
                types.sort_by(|a, b| b.1.cmp(&a.1));
                (n, types, seen)
            })
            .collect();
        Ok((out, docs.len()))
    }

    fn version(&mut self) -> Result<String> {
        let r = self.command("admin", doc! { "buildInfo": 1 })?;
        Ok(r.get_str("version").unwrap_or("?").to_string())
    }

    fn indexes(&mut self, db: &str, coll: &str) -> Result<Vec<Document>> {
        let mut c = self.cursor(db, doc! { "listIndexes": coll }, 1000)?;
        let mut peek = None;
        Ok(self.read(&mut c, &mut peek, usize::MAX - 1)?.0)
    }

    #[cfg(test)]
    pub fn collection_names_for_test(&mut self, db: &str) -> Vec<String> {
        self.collection_names(db, None).unwrap().into_iter().map(|(n, _)| n).collect()
    }

    fn busy(&self) -> BusyGuard {
        self.cancel.cancelled.store(false, Ordering::Relaxed);
        self.cancel.busy.store(true, Ordering::Relaxed);
        BusyGuard(self.cancel.clone())
    }
}

struct BusyGuard(Arc<CancelState>);

impl Drop for BusyGuard {
    fn drop(&mut self) {
        self.0.busy.store(false, Ordering::Relaxed);
    }
}

fn shell_of(coll: &str) -> String {
    if is_ident(coll) {
        format!("db.{coll}")
    } else {
        format!("db.getCollection({})", quote(coll))
    }
}

impl Driver for MongoDriver {
    fn execute(&mut self, sql: &str, fetch: usize) -> Result<ExecOutput> {
        self.close_cursor()?;
        let start = Instant::now();
        let stmts = parse_script(sql)?;
        if self.read_only && stmts.iter().any(Stmt::writes) {
            bail!(READ_ONLY_ERROR);
        }
        let _busy = self.busy();
        let mut out = ExecOutput::default();
        let fetch = fetch.max(1);
        for st in stmts {
            if self.cancel.cancelled.load(Ordering::Relaxed) {
                bail!("Consulta cancelada");
            }
            self.run(st, fetch, &mut out)?;
        }
        out.elapsed_ms = start.elapsed().as_millis() as u64;
        Ok(out)
    }

    fn fetch(&mut self, n: usize) -> Result<FetchOutput> {
        let Some(mut open) = self.open.take() else { bail!(crate::session::CURSOR_CLOSED) };
        let _busy = self.busy();
        let (docs, more) = self.read(&mut open.cursor, &mut open.peeked, n.max(1))?;
        let mut messages = Vec::new();
        if !open.warned && !crate::model::whole_documents() {
            let new: Vec<&String> = docs.iter().flat_map(|d| d.keys()).filter(|k| !open.cols.contains(k)).collect();
            if !new.is_empty() {
                open.warned = true;
                let mut names: Vec<String> = new.into_iter().cloned().collect();
                names.dedup();
                names.truncate(5);
                messages.push(format!("Hay documentos con campos que no salían en el primer lote ({}): no se muestran; añade una proyección para verlos.", names.join(", ")));
            }
        }
        let rows = docs.iter().map(|d| row_of(d, &open.cols)).collect();
        if more {
            self.open = Some(open);
        }
        Ok(FetchOutput { rows, has_more: more, extra: vec![], messages })
    }

    fn close_cursor(&mut self) -> Result<()> {
        // Dropping the cursor kills it on the server (in the driver's background runtime).
        self.open = None;
        Ok(())
    }

    fn set_autocommit(&mut self, _on: bool) -> Result<bool> {
        // Every statement is its own write: there are no manual transactions in Celer's MongoDB sessions.
        Ok(false)
    }

    fn commit(&mut self) -> Result<bool> {
        Ok(false)
    }

    fn rollback(&mut self) -> Result<bool> {
        Ok(false)
    }

    fn children(&mut self, path: &[String]) -> Result<Vec<MetaNode>> {
        self.close_cursor()?;
        let _busy = self.busy();
        match path {
            [] => Ok(self.databases()?.into_iter().map(|d| MetaNode::branch(d.clone(), "database", vec![d])).collect()),
            [db] => Ok([("Colecciones", "collections"), ("Vistas", "views")]
                .into_iter()
                .map(|(label, key)| MetaNode::branch(label, "folder", vec![db.clone(), key.into()]))
                .collect()),
            [db, folder] => {
                let kind = if folder == "views" { "view" } else { "collection" };
                let names = self.collection_names(db, Some(kind))?;
                let many = names.len() > 300;
                let mut out = Vec::new();
                for (name, _) in names {
                    if name.starts_with("system.") {
                        continue;
                    }
                    let detail = if kind == "collection" && !many {
                        self.command(db, doc! { "count": name.clone() }).ok().map(|r| fmt_count(int_of(r.get("n"))))
                    } else {
                        None
                    };
                    let obj = ObjectRef::new(db, "", &name, kind);
                    out.push(MetaNode::branch(name.clone(), kind, vec![db.clone(), folder.clone(), name]).with_obj(obj).with_detail(detail));
                }
                Ok(out)
            }
            [db, folder, name] => {
                let (fields, total) = self.fields(db, name)?;
                let mut out: Vec<MetaNode> = fields
                    .into_iter()
                    .map(|(f, types, seen)| {
                        let types_s = types.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>().join(" | ");
                        let detail = if total > 0 && seen < total { format!("{types_s} · {}%", seen * 100 / total) } else { types_s };
                        let kind = if f == "_id" { "pkcolumn" } else { "column" };
                        MetaNode::leaf(f, kind, Some(detail))
                    })
                    .collect();
                if folder != "views" {
                    out.push(MetaNode::branch("Índices", "folder", vec![db.clone(), folder.clone(), name.clone(), "indexes".into()]));
                }
                Ok(out)
            }
            [db, _folder, name, sub] if sub == "indexes" => Ok(self
                .indexes(db, name)?
                .into_iter()
                .map(|ix| {
                    let key = ix.get_document("key").map(|k| to_json(&Bson::Document(k.clone()))).unwrap_or_default();
                    let unique = if ix.get_bool("unique").unwrap_or(false) { " · único" } else { "" };
                    MetaNode::leaf(ix.get_str("name").unwrap_or("?").to_string(), "index", Some(format!("{key}{unique}")))
                })
                .collect()),
            _ => Ok(vec![]),
        }
    }

    fn table_columns(&mut self, obj: &ObjectRef) -> Result<Vec<TableColumn>> {
        self.close_cursor()?;
        let _busy = self.busy();
        let db = if obj.database.is_empty() { self.db.clone() } else { obj.database.clone() };
        let (fields, _) = self.fields(&db, &obj.name)?;
        Ok(fields
            .into_iter()
            .map(|(name, types, _)| {
                let non_null: Vec<&str> = types.iter().map(|(t, _)| t.as_str()).filter(|t| *t != "null").collect();
                // Numbers of several types read as the widest one, like the grid's columns (int < long < double < decimal).
                let rank = |x: &str| ["int", "long", "double", "decimal"].iter().position(|n| *n == x);
                let widest = non_null.iter().map(|t| rank(t)).collect::<Option<Vec<_>>>().and_then(|r| r.into_iter().max());
                let main = match (non_null.as_slice(), widest) {
                    ([], _) => "null",
                    ([one], _) => one,
                    (_, Some(w)) => ["int", "long", "double", "decimal"][w],
                    _ => "mixed",
                };
                TableColumn {
                    primary_key: name == "_id",
                    // No schema: any field but _id may be missing or null in the next document, whatever the sample saw.
                    nullable: name != "_id",
                    identity: false,
                    default: None,
                    kind: kind_of(main),
                    // Mixed non-numeric types are listed ("string/int"), never with "|", which breaks Markdown tables.
                    type_name: if main == "mixed" { non_null.join("/") } else { main.to_string() },
                    name,
                }
            })
            .collect())
    }

    fn schema_foreign_keys(&mut self, _path: &[String]) -> Result<Vec<SchemaForeignKey>> {
        Ok(vec![])
    }

    fn ddl(&mut self, obj: &ObjectRef) -> Result<String> {
        self.close_cursor()?;
        let _busy = self.busy();
        let db = if obj.database.is_empty() { self.db.clone() } else { obj.database.clone() };
        let mut c = self.cursor(&db, doc! { "listCollections": 1, "filter": { "name": obj.name.clone() } }, 10)?;
        let mut peek = None;
        let (infos, _) = self.read(&mut c, &mut peek, 1)?;
        let info = infos.into_iter().next().ok_or_else(|| anyhow!("No existe la colección {}", obj.name))?;
        let options = info.get_document("options").cloned().unwrap_or_default();
        let mut out = format!("use {db}\n\n");
        if info.get_str("type") == Ok("view") {
            let source = options.get_str("viewOn").unwrap_or("");
            let pipeline = options.get("pipeline").cloned().unwrap_or(Bson::Array(vec![]));
            out.push_str(&format!("db.createView({}, {}, {})\n", quote(&obj.name), quote(source), to_json(&pipeline)));
            return Ok(out);
        }
        let mut create = Document::new();
        for (k, v) in options.iter() {
            if matches!(k.as_str(), "validator" | "validationLevel" | "validationAction" | "capped" | "size" | "max" | "timeseries" | "expireAfterSeconds" | "collation" | "clusteredIndex" | "changeStreamPreAndPostImages") {
                create.insert(k.clone(), v.clone());
            }
        }
        if create.is_empty() {
            out.push_str(&format!("db.createCollection({})\n", quote(&obj.name)));
        } else {
            out.push_str(&format!("db.createCollection({}, {})\n", quote(&obj.name), to_json(&Bson::Document(create))));
        }
        let target = shell_of(&obj.name);
        for ix in self.indexes(&db, &obj.name)? {
            let name = ix.get_str("name").unwrap_or("");
            if name == "_id_" {
                continue;
            }
            let key = ix.get_document("key").cloned().unwrap_or_default();
            let mut opts = Document::new();
            for (k, v) in ix.iter() {
                if !matches!(k.as_str(), "v" | "key" | "ns") {
                    opts.insert(k.clone(), v.clone());
                }
            }
            out.push_str(&format!("{target}.createIndex({}, {})\n", to_json(&Bson::Document(key)), to_json(&Bson::Document(opts))));
        }
        Ok(out)
    }

    fn completion(&mut self, database: &str) -> Result<CompletionSchema> {
        self.close_cursor()?;
        let _busy = self.busy();
        let db = if database.is_empty() { self.db.clone() } else { database.to_string() };
        let mut tables = Vec::new();
        for (name, _) in self.collection_names(&db, None)?.into_iter().take(200) {
            if name.starts_with("system.") {
                continue;
            }
            let mut c = self.cursor(&db, doc! { "find": name.clone(), "limit": 20, "batchSize": 20 }, 20)?;
            let mut peek = None;
            let docs = self.read(&mut c, &mut peek, 20).map(|r| r.0).unwrap_or_default();
            let columns = columns_of(&docs).into_iter().map(|c| c.name).collect();
            tables.push(CompletionTable { schema: String::new(), name, columns });
        }
        Ok(CompletionSchema { tables })
    }

    fn databases(&mut self) -> Result<Vec<String>> {
        match self.command("admin", doc! { "listDatabases": 1, "nameOnly": true, "authorizedDatabases": true }) {
            Ok(r) => {
                let mut v: Vec<String> = r.get_array("databases").map(|a| a.iter().filter_map(|d| d.as_document()?.get_str("name").ok().map(String::from)).collect()).unwrap_or_default();
                if !v.contains(&self.db) {
                    v.push(self.db.clone());
                }
                v.sort();
                Ok(v)
            }
            // A user without listDatabases still sees the database it works in.
            Err(_) => Ok(vec![self.db.clone()]),
        }
    }

    fn current_database(&mut self) -> Result<String> {
        Ok(self.db.clone())
    }

    fn use_database(&mut self, db: &str) -> Result<()> {
        self.close_cursor()?;
        if !db.trim().is_empty() {
            self.db = db.trim().to_string();
        }
        Ok(())
    }

    fn qualified_name(&self, obj: &ObjectRef) -> String {
        if !obj.database.is_empty() && obj.database != self.db {
            format!("db.getSiblingDB({}).getCollection({})", quote(&obj.database), quote(&obj.name))
        } else {
            shell_of(&obj.name)
        }
    }

    fn quote_ident(&self, s: &str) -> String {
        quote(s)
    }

    fn server_info(&mut self) -> Result<String> {
        Ok(format!("MongoDB {}", self.version()?))
    }

    fn canceller(&self) -> Canceller {
        let state = self.cancel.clone();
        Arc::new(move || {
            if !state.busy.load(Ordering::Relaxed) {
                return;
            }
            state.cancelled.store(true, Ordering::Relaxed);
            // The sync client blocks on its own runtime: never from an async thread, so in a thread of its own.
            let state = state.clone();
            std::thread::spawn(move || {
                let admin = state.client.database("admin");
                let ops = admin
                    .aggregate([doc! { "$currentOp": { "allUsers": false, "idleConnections": false } }, doc! { "$match": { "command.comment": state.tag.clone() } }])
                    .run();
                if let Ok(cur) = ops {
                    for op in cur.flatten() {
                        if let Some(id) = op.get("opid") {
                            let _ = admin.run_command(doc! { "killOp": 1, "op": id.clone() }).run();
                        }
                    }
                }
            });
        })
    }

    fn ping(&mut self) -> Result<()> {
        let db = self.db.clone();
        self.command(&db, doc! { "ping": 1 }).map(|_| ())
    }

    fn broken(&self) -> bool {
        self.broken
    }
}

fn fmt_count(n: i64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 && ch != '-' {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literals_become_bson() {
        let v = parse_value(r#"{ name: 'Ana', "age": 31, n: NumberLong(5), big: 9999999999, f: 1.5, ok: true, no: null,
            id: ObjectId("65a1b2c3d4e5f60718293a4b"), d: ISODate("2024-01-31T10:00:00Z"), d2: new Date("2024-02-01"),
            re: /^a.b\/c/i, tags: ['x', "y",], $and: [{ a: { $gt: -2 } }], ext: { "$oid": "65a1b2c3d4e5f60718293a4b" },
            dl: { $date: "2024-03-01T00:00:00Z" }, 'a.b': 1, dec: NumberDecimal("1.10") /* c */ }"#)
        .unwrap();
        let d = v.as_document().unwrap();
        assert_eq!(d.get_str("name").unwrap(), "Ana");
        assert_eq!(d.get_i32("age").unwrap(), 31);
        assert_eq!(d.get_i64("n").unwrap(), 5);
        assert_eq!(d.get_i64("big").unwrap(), 9_999_999_999);
        assert_eq!(d.get_f64("f").unwrap(), 1.5);
        assert!(matches!(d.get("no"), Some(Bson::Null)));
        assert_eq!(d.get_object_id("id").unwrap().to_hex(), "65a1b2c3d4e5f60718293a4b");
        assert_eq!(d.get_object_id("ext").unwrap().to_hex(), "65a1b2c3d4e5f60718293a4b");
        assert_eq!(d.get_datetime("d").unwrap().timestamp_millis(), 1_706_695_200_000);
        assert!(d.get_datetime("d2").is_ok() && d.get_datetime("dl").is_ok());
        let Some(Bson::RegularExpression(re)) = d.get("re") else { panic!() };
        assert_eq!((re.pattern.as_str(), re.options.as_str()), ("^a.b\\/c", "i"));
        assert_eq!(d.get_array("tags").unwrap().len(), 2);
        assert!(d.contains_key("$and") && d.contains_key("a.b"));
        assert!(matches!(d.get("dec"), Some(Bson::Decimal128(_))));
        assert!(parse_value("{ a: function() { return 1 } }").is_err());
        assert!(parse_value("{ a: foo }").is_err());
        assert!(parse_value("{ a: 1 } x").is_err());
    }

    #[test]
    fn scripts_split_and_parse() {
        let s = "use shop\ndb.orders.find({ status: 'A;B' })\n  .sort({ ts: -1 })\n  .limit(5); db.orders.countDocuments({})\n// comment\ndb.getCollection('a b').insertOne({ x: /;/ })\nshow collections";
        let parts = split(s);
        assert_eq!(parts.len(), 5, "{parts:?}");
        let stmts = parse_script(s).unwrap();
        assert!(matches!(&stmts[0], Stmt::Use(d) if d == "shop"));
        let Stmt::Coll { coll, call, chain, .. } = &stmts[1] else { panic!() };
        assert_eq!((coll.as_str(), call.name.as_str(), chain.len()), ("orders", "find", 2));
        assert!(matches!(&stmts[3], Stmt::Coll { coll, .. } if coll == "a b"));
        assert!(matches!(&stmts[4], Stmt::Show(w) if w == "collections"));
        let Stmt::Coll { coll, db, .. } = parse_stmt("db.getSiblingDB('x').system.users.find()").unwrap() else { panic!() };
        assert_eq!((coll.as_str(), db.as_deref()), ("system.users", Some("x")));
        assert!(matches!(parse_stmt("db.runCommand({ ping: 1 })").unwrap(), Stmt::Db { .. }));
        assert!(parse_stmt("var x = 1").is_err());
        assert!(parse_stmt("db.c.find().forEach(printjson)").is_err());
        // A multi-line document keeps going until its brackets close.
        assert_eq!(split("db.c.insertOne({\n a: 1,\n b: 2\n})\ndb.c.find()").len(), 2);
    }

    #[test]
    fn writes_are_recognised() {
        assert!(!writes("db.c.find({ a: 1 }).sort({ a: 1 })"));
        assert!(!writes("use x\nshow dbs\ndb.getCollectionNames()"));
        assert!(!writes("db.c.aggregate([{ $match: {} }, { $group: { _id: '$a' } }])"));
        assert!(writes("db.c.aggregate([{ $match: {} }, { $out: 'other' }])"));
        assert!(writes("db.c.find(); db.c.deleteMany({})"));
        assert!(writes("db.c.updateOne({ _id: 1 }, { $set: { a: 2 } })"));
        assert!(writes("db.c.createIndex({ a: 1 })"));
        assert!(writes("db.c.drop()"));
        assert!(writes("db.dropDatabase()"));
        assert!(!writes("db.aggregate([{ $currentOp: {} }])"));
        assert!(writes("db.aggregate([{ $documents: [{ a: 1 }] }, { $out: 'x' }])"));
        assert!(!writes("db.runCommand({ ping: 1 })"));
        assert!(!writes("db.runCommand({ find: 'c', filter: {} })"));
        assert!(writes("db.runCommand({ delete: 'c', deletes: [] })"));
        assert!(writes("db.runCommand({ aggregate: 'c', pipeline: [{ $merge: 'x' }], cursor: {} })"));
        assert!(writes("db.adminCommand({ shutdown: 1 })"));
        assert!(writes("db.runCommand({ explain: { delete: 'c', deletes: [] } })"));
        assert!(!writes("db.runCommand({ explain: { find: 'c' } })"));
        // The MCP server: one read, no server-side JavaScript, no raw commands; the fields it names.
        assert!(check_read_query("db.c.find({ a: 1 })").is_ok());
        assert!(check_read_query("db.c.find(); db.c.find()").is_err());
        assert!(check_read_query("db.c.deleteOne({})").is_err());
        assert!(check_read_query("db.c.find({ $where: 'this.a > 1' })").is_err());
        assert!(check_read_query("db.c.aggregate([{ $group: { _id: 1, x: { $accumulator: {} } } }])").is_err());
        assert!(check_read_query("db.runCommand({ ping: 1 })").is_err());
        let refs = field_refs("db.c.aggregate([{ $match: { 'user.SSN': 1 } }, { $project: { x: '$card.number' } }])");
        assert!(["user", "ssn", "card", "number", "x"].iter().all(|f| refs.contains(&f.to_string())), "{refs:?}");
        assert!(field_refs("db.c.distinct('salary')").contains(&"salary".to_string()));
    }

    #[test]
    fn batches_become_columns_and_cells() {
        let docs = vec![
            doc! { "name": "a", "_id": ObjectId::parse_str("65a1b2c3d4e5f60718293a4b").unwrap(), "n": 1, "tags": ["x"] },
            doc! { "_id": 2, "n": 2.5, "when": mongodb::bson::DateTime::from_millis(1_706_695_200_000), "sub": { "k": 1 } },
        ];
        let cols = columns_of(&docs);
        let names: Vec<&str> = cols.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["_id", "name", "n", "tags", "when", "sub"]);
        assert_eq!(cols[0].type_name, "mixed");
        assert_eq!((cols[2].type_name.as_str(), cols[2].kind), ("double", ColKind::Number));
        assert_eq!(cols[4].kind, ColKind::Date);
        assert_eq!(cols[5].kind, ColKind::Other);
        let cn: Vec<String> = cols.iter().map(|c| c.name.clone()).collect();
        let r = row_of(&docs[1], &cn);
        assert!(matches!(&r[4], Cell::Text(t) if t == "2024-01-31 10:00:00"));
        assert!(matches!(&r[5], Cell::Text(t) if t == "{\"k\":1}"));
        assert!(matches!(&row_of(&docs[0], &cn)[0], Cell::Text(t) if t == "65a1b2c3d4e5f60718293a4b"));
        let ages = columns_of(&[doc! { "age": 30 }, doc! { "age": 28_i64 }]);
        assert_eq!(ages[0].type_name, "long", "int and long make a long column, so an edit keeps the long");
        crate::model::set_whole_documents(true);
        let whole = (columns_of(&docs), row_of(&docs[1], &[]));
        crate::model::set_whole_documents(false);
        assert_eq!(whole.0.len(), 1);
        assert!(matches!(&whole.1[0], Cell::Text(t) if t.contains("\"sub\":{\"k\":1}") && t.contains("\"$date\"")), "{:?}", whole.1);
    }

    #[test]
    fn connection_options() {
        let cfg = ConnConfig { kind: DbKind::Mongo, host: "db1".into(), port: Some(27018), user: "u".into(), password: Some("p".into()), encryption: "disable".into(), extra: "replicaSet=rs0".into(), ..Default::default() };
        let o = client_options(&cfg).unwrap();
        assert_eq!(o.hosts[0].to_string(), "db1:27018");
        assert_eq!(o.repl_set_name.as_deref(), Some("rs0"));
        let c = o.credential.unwrap();
        assert_eq!((c.username.as_deref(), c.password.as_deref(), c.source.as_deref()), (Some("u"), Some("p"), Some("admin")));
        let cfg = ConnConfig { kind: DbKind::Mongo, odbc_conn_str: "mongodb://ana@h1:27017,h2/app?authSource=app".into(), password: Some("s".into()), ..Default::default() };
        let o = client_options(&cfg).unwrap();
        assert_eq!(o.hosts.len(), 2);
        assert_eq!(default_db(&cfg, &o), "app");
        assert_eq!(o.credential.unwrap().password.as_deref(), Some("s"));
        assert!(o.tls.is_none());
    }
}
