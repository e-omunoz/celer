//! Exportación de resultados a CSV, TSV, JSON, SQL (INSERT), Markdown, HTML, XML y Excel, en streaming.

use std::fs::File;
use std::io::{BufWriter, Write};

use anyhow::{bail, Result};
use serde::Deserialize;

use crate::model::*;
use crate::session::Driver;

const PAGE: usize = 5000;
const XLSX_MAX_ROWS: u32 = 1_048_575;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExportOptions {
    /// csv | tsv | json | sql | markdown | html | xml | xlsx
    pub format: String,
    pub path: String,
    pub delimiter: String,
    pub header: bool,
    pub bom: bool,
    pub table_name: String,
    pub null_text: String,
    /// SQL: rows per INSERT statement (1 = one statement per row).
    pub sql_batch: usize,
    /// The grid's column order, when its headers were dragged: the file follows what is on screen.
    pub column_order: Option<ColumnOrder>,
}

/// A grid's column order: `order[i]` is the query column shown i-th. `names` are the query's columns it was made
/// for; a query that now returns other columns is exported in its own order.
#[derive(Debug, Clone, Deserialize)]
pub struct ColumnOrder {
    pub names: Vec<String>,
    pub order: Vec<usize>,
}

/// The order to write the columns in, when `wanted` fits these columns and is not their own.
fn column_order(cols: &[ColumnInfo], wanted: Option<&ColumnOrder>) -> Option<Vec<usize>> {
    let wanted = wanted?;
    let n = cols.len();
    if wanted.names.len() != n || wanted.order.len() != n || cols.iter().zip(&wanted.names).any(|(c, name)| &c.name != name) {
        return None;
    }
    let mut seen = vec![false; n];
    for &i in &wanted.order {
        if i >= n || std::mem::replace(&mut seen[i], true) {
            return None;
        }
    }
    if wanted.order.iter().enumerate().all(|(at, &i)| at == i) {
        return None;
    }
    Some(wanted.order.clone())
}

impl Default for ExportOptions {
    fn default() -> Self {
        ExportOptions {
            format: "csv".into(),
            path: String::new(),
            delimiter: ";".into(),
            header: true,
            bom: true,
            table_name: "tabla".into(),
            null_text: String::new(),
            sql_batch: 1,
            column_order: None,
        }
    }
}

enum Sink {
    Text {
        w: BufWriter<File>,
        first: bool,
        /// Rows written in the current multi-row INSERT.
        batch: usize,
    },
    Xlsx {
        wb: rust_xlsxwriter::Workbook,
        row: u32,
        /// Widest text per column in the header and the first rows, for the column widths (`autofit` needs the
        /// whole sheet in memory, and the sheet is written row by row).
        widths: Vec<usize>,
        /// Number formats of the date and time cells, by `DateFmt`.
        date_formats: Vec<rust_xlsxwriter::Format>,
    },
}

/// What a date or time cell shows in Excel; the index into `Sink::Xlsx::date_formats`.
#[derive(Debug, Clone, Copy, PartialEq)]
enum DateFmt {
    Date,
    DateTime,
    DateTimeMs,
    Time,
    TimeMs,
}

const DATE_FORMATS: [&str; 5] = ["yyyy-mm-dd", "yyyy-mm-dd hh:mm:ss", "yyyy-mm-dd hh:mm:ss.000", "hh:mm:ss", "hh:mm:ss.000"];

/// A date, date-time or time of day as the engines print it (`2024-03-15`, `2024-03-15 10:20[:30[.123]]`, with a
/// space or a `T`, or `10:20:30`) as an Excel serial number and its format. None for anything Excel cannot hold
/// exactly, which stays text: a time zone, BC or infinity, an interval, more than milliseconds, a day before
/// 1900-03-01 (Excel's 1900 calendar has a 29 February that never was).
fn excel_datetime(s: &str) -> Option<(f64, DateFmt)> {
    use chrono::{NaiveDate, NaiveTime, Timelike};
    let (date, time) = match s.split_once([' ', 'T']) {
        Some((d, t)) => (Some(d), Some(t)),
        None if s.contains(':') => (None, Some(s)),
        None => (Some(s), None),
    };
    let day = match date {
        Some(d) => {
            if d.len() != 10 {
                return None;
            }
            let d = NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()?;
            let n = d.signed_duration_since(NaiveDate::from_ymd_opt(1899, 12, 30)?).num_days();
            if n < 61 {
                return None;
            }
            n as f64
        }
        None => 0.0,
    };
    let Some(t) = time else {
        return Some((day, DateFmt::Date));
    };
    let (hms, frac) = t.split_once('.').unwrap_or((t, ""));
    let hms = match hms.len() {
        8 => NaiveTime::parse_from_str(hms, "%H:%M:%S").ok()?,
        5 => NaiveTime::parse_from_str(hms, "%H:%M").ok()?,
        _ => return None,
    };
    if !frac.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let frac = frac.trim_end_matches('0');
    if frac.len() > 3 {
        return None;
    }
    let ms = if frac.is_empty() { 0 } else { frac.parse::<u32>().ok()? * 10u32.pow(3 - frac.len() as u32) };
    let secs = hms.num_seconds_from_midnight() as f64 + ms as f64 / 1000.0;
    let fmt = match (date.is_some(), ms > 0) {
        (true, false) => DateFmt::DateTime,
        (true, true) => DateFmt::DateTimeMs,
        (false, false) => DateFmt::Time,
        (false, true) => DateFmt::TimeMs,
    };
    Some((day + secs / 86_400.0, fmt))
}

/// Rows measured for the Excel column widths.
const XLSX_FIT_ROWS: u32 = 1000;

/// Error text of an export stopped with `cancel(export_id)`; the UI recognises it by "cancelada".
pub const CANCELLED: &str = "Exportación cancelada";

/// Ejecuta `sql` y escribe todas las filas del primer resultado en el fichero.
/// `cancelled` is polled before each page and every few hundred rows: a driver's own cancel only reaches a
/// statement that is running, not the pauses between fetches.
pub fn export(
    d: &mut dyn Driver,
    sql: &str,
    o: &ExportOptions,
    engine: DbKind,
    progress: &dyn Fn(u64),
    cancelled: &dyn Fn() -> bool,
) -> Result<u64> {
    // Whole binary values, not the grid's 4 KB preview.
    crate::model::set_full_binary(true);
    let documents = engine == DbKind::Mongo && o.format == "json";
    crate::model::set_whole_documents(documents);
    // Written next to the destination and moved over it at the end: a failed or cancelled export leaves the old
    // file as it was and no half file.
    let partial = format!("{}.partial", o.path);
    let written = export_rows(d, sql, o, engine, progress, cancelled, &partial)
        .and_then(|n| Ok(std::fs::rename(&partial, &o.path).map(|_| n)?));
    crate::model::set_full_binary(false);
    crate::model::set_whole_documents(false);
    if written.is_err() {
        let _ = d.close_cursor();
        let _ = std::fs::remove_file(&partial);
    }
    written
}

#[allow(clippy::too_many_arguments)]
fn export_rows(
    d: &mut dyn Driver,
    sql: &str,
    o: &ExportOptions,
    engine: DbKind,
    progress: &dyn Fn(u64),
    cancelled: &dyn Fn() -> bool,
    out_path: &str,
) -> Result<u64> {
    let out = d.execute(sql, PAGE)?;
    let Some(first) = out.results.into_iter().find(|r| !r.columns.is_empty()) else {
        bail!("La consulta no devuelve filas para exportar");
    };
    let mut cols = first.columns;
    let order = column_order(&cols, o.column_order.as_ref());
    if let Some(order) = &order {
        cols = order.iter().map(|&i| cols[i].clone()).collect();
    }
    let mut has_more = first.has_more;
    let sql_cols = cols
        .iter()
        .map(|c| d.quote_ident(&c.name))
        .collect::<Vec<_>>()
        .join(", ");
    let mut sink = open_sink(&mut cols, o, out_path)?;
    // XML: one element per column, named after it when the name is a valid XML name.
    let xml_tags = cols.iter().map(|c| xml_name(&c.name)).collect::<Vec<_>>();
    let mut total = 0u64;
    let mut rows = first.rows;
    // A row in the grid's column order (reused from row to row).
    let mut shown: Vec<Cell> = Vec::new();
    loop {
        for (i, r) in rows.iter().enumerate() {
            if i % 500 == 0 && cancelled() {
                bail!(CANCELLED);
            }
            let r: &[Cell] = match &order {
                Some(order) => {
                    shown.clear();
                    shown.extend(order.iter().map(|&c| r.get(c).cloned().unwrap_or(Cell::Null)));
                    &shown
                }
                None => r,
            };
            write_row(&mut sink, &cols, r, o, &sql_cols, &xml_tags, engine)?;
        }
        total += rows.len() as u64;
        progress(total);
        if !has_more {
            break;
        }
        if cancelled() {
            bail!(CANCELLED);
        }
        let f = d.fetch(PAGE)?;
        rows = f.rows;
        has_more = f.has_more;
    }
    let _ = d.close_cursor();
    close_sink(sink, o, out_path)?;
    Ok(total)
}

/// The file's sink, with the header written. JSON: one key per column, so columns that share a name (a join's two
/// `id`) become id, id_2… in `cols`.
fn open_sink(cols: &mut [ColumnInfo], o: &ExportOptions, out_path: &str) -> Result<Sink> {
    if o.format == "json" {
        let keys = unique_names(cols.iter().map(|c| c.name.as_str()));
        for (c, key) in cols.iter_mut().zip(keys) {
            c.name = key;
        }
    }
    let mut sink = match o.format.as_str() {
        "xlsx" => Sink::Xlsx {
            wb: rust_xlsxwriter::Workbook::new(),
            row: 0,
            widths: vec![0; cols.len()],
            date_formats: DATE_FORMATS.iter().map(|f| rust_xlsxwriter::Format::new().set_num_format(*f)).collect(),
        },
        _ => {
            let mut w = BufWriter::with_capacity(1 << 20, File::create(out_path)?);
            if o.bom && matches!(o.format.as_str(), "csv" | "tsv") {
                w.write_all("\u{feff}".as_bytes())?;
            }
            Sink::Text { w, first: true, batch: 0 }
        }
    };
    write_header(&mut sink, cols, o)?;
    Ok(sink)
}

/// Rows the grid already holds (a selection: rows that need not be next to each other, in screen order) written as
/// a file with the same formats and options as an export of the query. `quoted` are the column names quoted for
/// the engine (SQL INSERT). Binary values are the grid's, so a selection holding a long one (its preview, cut with
/// "…") is refused: written, it would be text in a binary column (SQL) or a cut value (the other formats) (#230).
pub fn export_grid(mut cols: Vec<ColumnInfo>, rows: &[Vec<Cell>], quoted: &[String], o: &ExportOptions, engine: DbKind) -> Result<u64> {
    if quoted.len() != cols.len() || rows.iter().any(|r| r.len() != cols.len()) {
        bail!("Las filas a exportar no casan con sus columnas");
    }
    // By its shape, not the column's kind: SQLite gives an expression or an untyped column holding a blob `Other`.
    let cut = |c: &Cell| {
        matches!(c, Cell::Text(s) if s.strip_prefix("0x").and_then(|h| h.strip_suffix('…'))
            .is_some_and(|h| !h.is_empty() && h.bytes().all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))))
    };
    if rows.iter().flatten().any(cut) {
        bail!("La selección tiene valores binarios recortados (más de 4 KB): exporta el resultado completo para tenerlos enteros");
    }
    let partial = format!("{}.partial", o.path);
    let written = (|| -> Result<u64> {
        let sql_cols = quoted.join(", ");
        let mut sink = open_sink(&mut cols, o, &partial)?;
        let xml_tags = cols.iter().map(|c| xml_name(&c.name)).collect::<Vec<_>>();
        for r in rows {
            write_row(&mut sink, &cols, r, o, &sql_cols, &xml_tags, engine)?;
        }
        close_sink(sink, o, &partial)?;
        std::fs::rename(&partial, &o.path)?;
        Ok(rows.len() as u64)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    written
}

/// Ends the file: closing tags, the last multi-row INSERT, the Excel column widths.
fn close_sink(sink: Sink, o: &ExportOptions, out_path: &str) -> Result<()> {
    match sink {
        Sink::Text { mut w, batch, .. } => {
            match o.format.as_str() {
                "json" => w.write_all(b"\n]\n")?,
                "html" => w.write_all(b"</tbody>\n</table>\n</body>\n</html>\n")?,
                "xml" => writeln!(w, "</{}>", xml_root(&o.table_name))?,
                "sql" if batch > 0 => w.write_all(b";\n")?,
                _ => {}
            }
            w.flush()?;
        }
        Sink::Xlsx { mut wb, widths, .. } => {
            let ws = wb.worksheet_from_index(0)?;
            for (i, w) in widths.iter().enumerate() {
                ws.set_column_width(i as u16, (*w as f64 * 1.1 + 2.0).clamp(6.0, 80.0))?;
            }
            wb.save(out_path)?;
        }
    }
    Ok(())
}

fn csv_field(s: &str, delim: &str) -> String {
    if s.contains(delim) || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn text_of(c: &Cell, null_text: &str) -> String {
    match c {
        Cell::Null => null_text.to_string(),
        Cell::Bool(b) => (if *b { "true" } else { "false" }).into(),
        Cell::Int(i) => i.to_string(),
        Cell::Num(f) => f.to_string(),
        Cell::Text(s) => s.clone(),
    }
}

/// The names made unique: a repeated name gets `_2`, `_3`… (skipping names already taken).
fn unique_names<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let names: Vec<&str> = names.collect();
    let mut taken: std::collections::HashSet<String> = names.iter().map(|n| n.to_string()).collect();
    let mut seen = std::collections::HashSet::new();
    names
        .iter()
        .map(|&name| {
            if seen.insert(name) {
                return name.to_string();
            }
            let mut n = 2;
            while taken.contains(&format!("{name}_{n}")) {
                n += 1;
            }
            let key = format!("{name}_{n}");
            taken.insert(key.clone());
            key
        })
        .collect()
}

fn json_value(c: &Cell) -> serde_json::Value {
    match c {
        Cell::Null => serde_json::Value::Null,
        Cell::Bool(b) => (*b).into(),
        Cell::Int(i) => (*i).into(),
        Cell::Num(f) => serde_json::Number::from_f64(*f)
            .map(Into::into)
            .unwrap_or(serde_json::Value::Null),
        Cell::Text(s) => s.clone().into(),
    }
}

/// A value as a literal the same engine reads back as it was.
fn sql_literal(c: &Cell, kind: ColKind, engine: DbKind) -> String {
    let mssql = engine == DbKind::Mssql;
    match c {
        Cell::Null => "NULL".into(),
        Cell::Bool(b) if mssql => (if *b { "1" } else { "0" }).into(),
        Cell::Bool(b) => (if *b { "TRUE" } else { "FALSE" }).into(),
        Cell::Int(i) => i.to_string(),
        Cell::Num(f) if f.is_finite() => f.to_string(),
        // NaN and the infinities (PostgreSQL) only as quoted text: bare they are column names.
        Cell::Text(s) if kind == ColKind::Number && s.parse::<f64>().is_ok_and(f64::is_finite) => s.clone(),
        Cell::Text(s) if kind == ColKind::Binary => match binary_literal(s, engine) {
            Some(lit) => lit,
            None => text_literal(s, engine),
        },
        Cell::Num(f) => text_literal(&f.to_string(), engine),
        Cell::Text(s) => text_literal(s, engine),
    }
}

fn text_literal(s: &str, engine: DbKind) -> String {
    match engine {
        DbKind::Mssql => format!("N'{}'", s.replace('\'', "''")),
        // MySQL reads \ as an escape in a string (unless NO_BACKSLASH_ESCAPES), as mysqldump writes it.
        DbKind::Mysql => format!("'{}'", s.replace('\\', "\\\\").replace('\'', "''")),
        _ => format!("'{}'", s.replace('\'', "''")),
    }
}

/// A binary value as the grid shows it (0x…) as the engine's binary literal; None for a cut preview or an engine
/// without one.
fn binary_literal(s: &str, engine: DbKind) -> Option<String> {
    let hex = s.strip_prefix("0x")?;
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    match engine {
        DbKind::Mssql => Some(s.to_string()),
        DbKind::Mysql | DbKind::Sqlite => Some(format!("X'{hex}'")),
        DbKind::Postgres => Some(format!("decode('{hex}', 'hex')")),
        _ => None,
    }
}

fn write_header(sink: &mut Sink, cols: &[ColumnInfo], o: &ExportOptions) -> Result<()> {
    match sink {
        Sink::Text { w, .. } => match o.format.as_str() {
            "csv" | "tsv" => {
                if o.header {
                    let delim = if o.format == "tsv" {
                        "\t"
                    } else {
                        o.delimiter.as_str()
                    };
                    let line = cols
                        .iter()
                        .map(|c| csv_field(&c.name, delim))
                        .collect::<Vec<_>>()
                        .join(delim);
                    w.write_all(line.as_bytes())?;
                    w.write_all(b"\r\n")?;
                }
            }
            "json" => w.write_all(b"[")?,
            "markdown" => {
                let head = cols.iter().map(|c| md_cell(&c.name)).collect::<Vec<_>>().join(" | ");
                let rule = cols
                    .iter()
                    .map(|c| if c.kind == ColKind::Number { "---:" } else { "---" })
                    .collect::<Vec<_>>()
                    .join(" | ");
                writeln!(w, "| {head} |\n| {rule} |")?;
            }
            "xml" => {
                writeln!(w, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<{}>", xml_root(&o.table_name))?;
            }
            "html" => {
                w.write_all(HTML_HEAD.as_bytes())?;
                w.write_all(b"<thead><tr>")?;
                for c in cols {
                    write!(w, "<th>{}</th>", html_escape(&c.name))?;
                }
                w.write_all(b"</tr></thead>\n<tbody>\n")?;
            }
            _ => {}
        },
        Sink::Xlsx { wb, row, widths, .. } => {
            // Fails when the temp file that holds the streamed rows cannot be created (constant_memory).
            let ws = wb.add_worksheet_with_constant_memory()?;
            let bold = rust_xlsxwriter::Format::new().set_bold();
            for (i, c) in cols.iter().enumerate() {
                ws.write_string_with_format(0, i as u16, &c.name, &bold)?;
                widths[i] = c.name.chars().count();
            }
            ws.set_freeze_panes(1, 0)?;
            *row = 1;
        }
    }
    Ok(())
}

fn write_row(
    sink: &mut Sink,
    cols: &[ColumnInfo],
    r: &[Cell],
    o: &ExportOptions,
    sql_cols: &str,
    xml_tags: &[String],
    engine: DbKind,
) -> Result<()> {
    match sink {
        Sink::Text { w, first, batch } => match o.format.as_str() {
            "csv" | "tsv" => {
                let delim = if o.format == "tsv" {
                    "\t"
                } else {
                    o.delimiter.as_str()
                };
                let line = r
                    .iter()
                    .map(|c| csv_field(&text_of(c, &o.null_text), delim))
                    .collect::<Vec<_>>()
                    .join(delim);
                w.write_all(line.as_bytes())?;
                w.write_all(b"\r\n")?;
            }
            "json" if engine == DbKind::Mongo && crate::model::whole_documents() => {
                // A whole MongoDB document, already Extended JSON (model::set_whole_documents).
                w.write_all(if *first { b"\n  " } else { b",\n  " })?;
                if let Some(Cell::Text(doc)) = r.first() {
                    w.write_all(doc.as_bytes())?;
                }
                *first = false;
            }
            "json" => {
                // Written by hand so the keys keep the result's column order (a serde_json Map sorts them).
                w.write_all(if *first { b"\n  {" } else { b",\n  {" })?;
                for (i, (c, v)) in cols.iter().zip(r).enumerate() {
                    if i > 0 {
                        w.write_all(b",")?;
                    }
                    serde_json::to_writer(&mut *w, &c.name)?;
                    w.write_all(b":")?;
                    serde_json::to_writer(&mut *w, &json_value(v))?;
                }
                w.write_all(b"}")?;
                *first = false;
            }
            "sql" => {
                let vals = r
                    .iter()
                    .zip(cols)
                    .map(|(c, col)| sql_literal(c, col.kind, engine))
                    .collect::<Vec<_>>()
                    .join(", ");
                let per = o.sql_batch.clamp(1, 1000);
                if per == 1 {
                    writeln!(w, "INSERT INTO {} ({}) VALUES ({});", o.table_name, sql_cols, vals)?;
                } else {
                    if *batch == 0 {
                        write!(w, "INSERT INTO {} ({}) VALUES\n  ({})", o.table_name, sql_cols, vals)?;
                    } else {
                        write!(w, ",\n  ({})", vals)?;
                    }
                    *batch += 1;
                    if *batch >= per {
                        w.write_all(b";\n")?;
                        *batch = 0;
                    }
                }
            }
            "markdown" => {
                let line = r.iter().map(|c| md_cell(&text_of(c, if o.null_text.is_empty() { "NULL" } else { &o.null_text }))).collect::<Vec<_>>().join(" | ");
                writeln!(w, "| {line} |")?;
            }
            "xml" => {
                w.write_all(b"  <row>")?;
                for (c, (tag, col)) in r.iter().zip(xml_tags.iter().zip(cols)) {
                    // A column whose name is not a valid XML name keeps it in an attribute.
                    let open = if *tag == col.name { tag.clone() } else { format!("{tag} name=\"{}\"", xml_escape(&col.name)) };
                    match c {
                        Cell::Null => write!(w, "<{open} null=\"true\"/>")?,
                        _ => write!(w, "<{open}>{}</{tag}>", xml_escape(&text_of(c, "")))?,
                    }
                }
                w.write_all(b"</row>\n")?;
            }
            "html" => {
                w.write_all(b"<tr>")?;
                for (c, col) in r.iter().zip(cols) {
                    match c {
                        Cell::Null => w.write_all(b"<td class=\"null\">NULL</td>")?,
                        _ if col.kind == ColKind::Number => write!(w, "<td class=\"num\">{}</td>", html_escape(&text_of(c, "")))?,
                        _ => write!(w, "<td>{}</td>", html_escape(&text_of(c, "")))?,
                    }
                }
                w.write_all(b"</tr>\n")?;
            }
            _ => {}
        },
        Sink::Xlsx { wb, row, widths, date_formats } => {
            // Said at the first row too many, before reading the rest of the result.
            if *row > XLSX_MAX_ROWS {
                bail!("Excel admite como máximo {XLSX_MAX_ROWS} filas: exporta a CSV o filtra la consulta");
            }
            let ws = wb.worksheet_from_index(0)?;
            if *row <= XLSX_FIT_ROWS {
                for (w, c) in widths.iter_mut().zip(r) {
                    *w = (*w).max(text_of(c, "").chars().count());
                }
            }
            for (i, c) in r.iter().enumerate() {
                let col = i as u16;
                match c {
                    Cell::Null => {}
                    Cell::Bool(b) => {
                        ws.write_boolean(*row, col, *b)?;
                    }
                    Cell::Int(v) => {
                        ws.write_number(*row, col, *v as f64)?;
                    }
                    Cell::Num(v) => {
                        ws.write_number(*row, col, *v)?;
                    }
                    Cell::Text(s) => {
                        if cols[i].kind == ColKind::Number {
                            if let Ok(v) = s.parse::<f64>() {
                                ws.write_number(*row, col, v)?;
                                continue;
                            }
                        }
                        // Dates as Excel dates (sortable, filterable, usable in formulas), not text.
                        if cols[i].kind == ColKind::Date {
                            if let Some((v, f)) = excel_datetime(s) {
                                ws.write_number_with_format(*row, col, v, &date_formats[f as usize])?;
                                continue;
                            }
                        }
                        let s = if s.len() > 32_000 {
                            &s[..s.char_indices().nth(32_000).map(|x| x.0).unwrap_or(s.len())]
                        } else {
                            s.as_str()
                        };
                        ws.write_string(*row, col, s)?;
                    }
                }
            }
            *row += 1;
        }
    }
    Ok(())
}

fn md_cell(s: &str) -> String {
    s.replace('|', "\\|").replace(['\r', '\n'], " ")
}

/// Escapes text for XML and drops what XML 1.0 does not allow (control characters, U+FFFE, U+FFFF).
fn xml_escape(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A column name as an XML element name: kept when valid, otherwise "column" (the real name goes in an
/// attribute).
fn xml_name(name: &str) -> String {
    // XML 1.0 name characters (without ":"): º, ª, ² are not allowed although Unicode calls them letters.
    fn start(c: char) -> bool {
        matches!(c, 'A'..='Z' | '_' | 'a'..='z' | '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{F6}' | '\u{F8}'..='\u{2FF}'
            | '\u{370}'..='\u{37D}' | '\u{37F}'..='\u{1FFF}' | '\u{200C}'..='\u{200D}' | '\u{2070}'..='\u{218F}'
            | '\u{2C00}'..='\u{2FEF}' | '\u{3001}'..='\u{D7FF}' | '\u{F900}'..='\u{FDCF}' | '\u{FDF0}'..='\u{FFFD}'
            | '\u{10000}'..='\u{EFFFF}')
    }
    fn rest(c: char) -> bool {
        start(c) || matches!(c, '-' | '.' | '0'..='9' | '\u{B7}' | '\u{300}'..='\u{36F}' | '\u{203F}'..='\u{2040}')
    }
    let mut chars = name.chars();
    let valid_start = chars.next().is_some_and(start);
    let valid_rest = name.chars().all(rest);
    if valid_start && valid_rest && !name.to_ascii_lowercase().starts_with("xml") {
        name.to_string()
    } else {
        "column".to_string()
    }
}

/// The root element: the table name when it is a valid XML name, else "rows".
fn xml_root(table: &str) -> String {
    let name = xml_name(table.rsplit('.').next().unwrap_or(table).trim_matches(['"', '`', '[', ']']));
    if name == "column" { "rows".into() } else { name }
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

const HTML_HEAD: &str = "<!doctype html>\n<html lang=\"es\">\n<head>\n<meta charset=\"utf-8\">\n<title>Celer export</title>\n<style>\nbody{font:13px/1.45 system-ui,sans-serif;margin:24px;color:#1f1e1c;background:#faf9f5}\ntable{border-collapse:collapse;font-size:12.5px}\nth,td{border:1px solid #e5e2d8;padding:5px 9px;text-align:left;vertical-align:top}\nth{background:#f1efe8;font-weight:600;position:sticky;top:0}\ntd.num{text-align:right;font-variant-numeric:tabular-nums}\ntd.null{color:#9f9b8f;font-style:italic}\ntr:nth-child(even) td{background:#f8f7f3}\n</style>\n</head>\n<body>\n<table>\n";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literals_and_escaping() {
        assert_eq!(sql_literal(&Cell::Bool(true), ColKind::Bool, DbKind::Postgres), "TRUE");
        assert_eq!(sql_literal(&Cell::Bool(false), ColKind::Bool, DbKind::Mssql), "0");
        assert_eq!(sql_literal(&Cell::Text("O'Hara".into()), ColKind::Text, DbKind::Postgres), "'O''Hara'");
        // Round trip in the same engine: MySQL backslashes, binary values, PostgreSQL NaN and infinities.
        let path = Cell::Text(r"C:\dir\new".into());
        assert_eq!(sql_literal(&path, ColKind::Text, DbKind::Mysql), r"'C:\\dir\\new'");
        assert_eq!(sql_literal(&path, ColKind::Text, DbKind::Postgres), r"'C:\dir\new'");
        let bin = Cell::Text("0x00FF10AB".into());
        assert_eq!(sql_literal(&bin, ColKind::Binary, DbKind::Mysql), "X'00FF10AB'");
        assert_eq!(sql_literal(&bin, ColKind::Binary, DbKind::Sqlite), "X'00FF10AB'");
        assert_eq!(sql_literal(&bin, ColKind::Binary, DbKind::Postgres), "decode('00FF10AB', 'hex')");
        assert_eq!(sql_literal(&bin, ColKind::Binary, DbKind::Mssql), "0x00FF10AB");
        assert_eq!(sql_literal(&Cell::Text("NaN".into()), ColKind::Number, DbKind::Postgres), "'NaN'");
        assert_eq!(sql_literal(&Cell::Text("-Infinity".into()), ColKind::Number, DbKind::Postgres), "'-Infinity'");
        assert_eq!(sql_literal(&Cell::Text("12.50".into()), ColKind::Number, DbKind::Postgres), "12.50");
        assert_eq!(md_cell("a|b\nc"), "a\\|b c");
        assert_eq!(html_escape("<b>&\"</b>"), "&lt;b&gt;&amp;&quot;&lt;/b&gt;");
    }

    #[test]
    fn xml_names_and_escaping() {
        assert_eq!(xml_name("customer_id"), "customer_id");
        assert_eq!(xml_name("Año"), "Año");
        assert_eq!(xml_name("first name"), "column");
        assert_eq!(xml_name("1st"), "column");
        assert_eq!(xml_name("xmlns"), "column");
        assert_eq!(xml_name("nº"), "column");
        assert_eq!(xml_name("m²"), "column");
        assert_eq!(xml_name("año"), "año");
        assert_eq!(xml_root("public.events"), "events");
        assert_eq!(xml_root("\"Mixed Case\""), "rows");
        assert_eq!(xml_escape("a<b & \"c\"\u{1}"), "a&lt;b &amp; &quot;c&quot;");
    }

    #[test]
    fn exports_whole_binary_values() {
        let mut cfg = ConnConfig::default();
        cfg.kind = DbKind::Sqlite;
        cfg.file_path = ":memory:".into();
        let mut d = crate::sqlite::SqliteDriver::connect(cfg).unwrap();
        d.execute("CREATE TABLE b (v BLOB); INSERT INTO b VALUES (zeroblob(5000))", 10).unwrap();
        let path = std::env::temp_dir().join(format!("celer-export-bin-{}.csv", std::process::id()));
        let o = ExportOptions { path: path.to_string_lossy().into_owned(), header: false, bom: false, ..ExportOptions::default() };
        export(&mut d, "SELECT v FROM b", &o, DbKind::Sqlite, &|_| {}, &|| false).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(text.trim_end().len(), 2 + 10_000, "{}…", &text[..40]);
        // The grid still gets the preview afterwards.
        let out = d.execute("SELECT v FROM b", 10).unwrap();
        assert!(matches!(&out.results[0].rows[0][0], Cell::Text(s) if s.ends_with('…')));
    }

    #[test]
    fn cancel_stops_between_pages() {
        let mut cfg = ConnConfig::default();
        cfg.kind = DbKind::Sqlite;
        cfg.file_path = ":memory:".into();
        let mut d = crate::sqlite::SqliteDriver::connect(cfg).unwrap();
        let path = std::env::temp_dir().join(format!("celer-export-cancel-{}.csv", std::process::id()));
        let o = ExportOptions { path: path.to_string_lossy().into_owned(), header: false, bom: false, ..ExportOptions::default() };
        std::fs::write(&path, "old report").unwrap();
        let pages = std::cell::Cell::new(0u64);
        let sql = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 50000) SELECT i FROM n";
        let res = export(&mut d, sql, &o, DbKind::Sqlite, &|rows| pages.set(rows), &|| pages.get() > 0);
        assert_eq!(res.unwrap_err().to_string(), CANCELLED);
        assert_eq!(pages.get(), PAGE as u64, "stopped after the first page");
        // The file that was there is untouched and no partial file is left.
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "old report");
        assert!(!std::path::Path::new(&format!("{}.partial", o.path)).exists());
        // The session is usable afterwards, and a finished export replaces the file.
        export(&mut d, "SELECT 7", &o, DbKind::Sqlite, &|_| {}, &|| false).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "7\r\n");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn grid_selection_exports_exactly_its_rows() {
        // Rows 2, 5 and 9 of a grid, as the UI sends them (JSON), in screen order.
        let cols: Vec<ColumnInfo> = serde_json::from_str(r#"[{"name":"id","typeName":"int","kind":"number"},{"name":"name","typeName":"text","kind":"text"},{"name":"id","typeName":"int","kind":"number"}]"#).unwrap();
        let rows: Vec<Vec<Cell>> = serde_json::from_str(r#"[[9,"O'Hara",1.5],[2,null,true],[5,"x;y","12345678901234567890"]]"#).unwrap();
        assert!(matches!(rows[0][2], Cell::Num(_)) && matches!(rows[1][2], Cell::Bool(true)) && matches!(rows[1][1], Cell::Null));
        let quoted = vec!["[id]".to_string(), "[name]".to_string(), "[id]".to_string()];
        let dir = std::env::temp_dir();
        let path = |ext: &str| dir.join(format!("celer-grid-{}.{ext}", std::process::id())).to_string_lossy().into_owned();
        let run = |format: &str, engine: DbKind| {
            let o = ExportOptions { format: format.into(), path: path(format), bom: false, ..ExportOptions::default() };
            assert_eq!(export_grid(cols.clone(), &rows, &quoted, &o, engine).unwrap(), 3);
            assert!(!std::path::Path::new(&format!("{}.partial", o.path)).exists());
            let text = if format == "xlsx" { String::new() } else { std::fs::read_to_string(&o.path).unwrap() };
            let _ = std::fs::remove_file(&o.path);
            text
        };
        assert_eq!(run("csv", DbKind::Postgres), "id;name;id\r\n9;O'Hara;1.5\r\n2;;true\r\n5;\"x;y\";12345678901234567890\r\n");
        assert_eq!(
            run("sql", DbKind::Mssql),
            "INSERT INTO tabla ([id], [name], [id]) VALUES (9, N'O''Hara', 1.5);\nINSERT INTO tabla ([id], [name], [id]) VALUES (2, NULL, 1);\nINSERT INTO tabla ([id], [name], [id]) VALUES (5, N'x;y', 12345678901234567890);\n"
        );
        let json: serde_json::Value = serde_json::from_str(&run("json", DbKind::Sqlite)).unwrap();
        assert_eq!(json[0]["id_2"], 1.5);
        assert_eq!(json[2]["id"], 5);
        run("xlsx", DbKind::Sqlite);
        // Rows that do not fit the columns are refused, and nothing is written.
        let o = ExportOptions { path: path("bad"), ..ExportOptions::default() };
        assert!(export_grid(cols.clone(), &[vec![Cell::Int(1)]], &quoted, &o, DbKind::Sqlite).is_err());
        assert!(!std::path::Path::new(&o.path).exists());
    }

    #[test]
    fn grid_selection_refuses_cut_binary_values() {
        // A blob over the grid's 4 KB preview comes back as "0x…" cut with "…" (#230).
        let mut cfg = ConnConfig::default();
        cfg.kind = DbKind::Sqlite;
        cfg.file_path = ":memory:".into();
        let mut d = crate::sqlite::SqliteDriver::connect(cfg).unwrap();
        d.execute("CREATE TABLE b (id INTEGER, v BLOB); INSERT INTO b VALUES (1, zeroblob(5000)), (2, x'CAFE')", 10).unwrap();
        let out = d.execute("SELECT id, v FROM b ORDER BY id", 10).unwrap();
        let (cols, rows) = (out.results[0].columns.clone(), out.results[0].rows.clone());
        assert_eq!(cols[1].kind, ColKind::Binary);
        // Text that only looks alike is exported.
        let o = ExportOptions { format: "csv".into(), path: std::env::temp_dir().join(format!("celer-grid-txt-{}.csv", std::process::id())).to_string_lossy().into_owned(), ..ExportOptions::default() };
        assert!(export_grid(cols.clone(), &[vec![Cell::Int(3), Cell::Text("0x…".into())], vec![Cell::Int(4), Cell::Text("0xmore…".into())]], &["a".into(), "b".into()], &o, DbKind::Sqlite).is_ok());
        let _ = std::fs::remove_file(&o.path);
        let quoted = vec!["\"id\"".to_string(), "\"v\"".to_string()];
        let dir = std::env::temp_dir();
        for format in ["sql", "csv", "json"] {
            let o = ExportOptions { format: format.into(), path: dir.join(format!("celer-grid-cut-{}.{format}", std::process::id())).to_string_lossy().into_owned(), bom: false, ..ExportOptions::default() };
            let e = export_grid(cols.clone(), &rows, &quoted, &o, DbKind::Sqlite).unwrap_err().to_string();
            assert!(e.contains("binarios recortados"), "{e}");
            assert!(!std::path::Path::new(&o.path).exists() && !std::path::Path::new(&format!("{}.partial", o.path)).exists());
        }
        // A short binary value is whole in the grid: written as the engine's binary literal.
        let o = ExportOptions { format: "sql".into(), path: dir.join(format!("celer-grid-bin-{}.sql", std::process::id())).to_string_lossy().into_owned(), ..ExportOptions::default() };
        assert_eq!(export_grid(cols.clone(), &rows[1..], &quoted, &o, DbKind::Sqlite).unwrap(), 1);
        let text = std::fs::read_to_string(&o.path).unwrap();
        let _ = std::fs::remove_file(&o.path);
        assert!(text.contains("VALUES (2, X'CAFE')"), "{text}");
    }

    #[test]
    fn xlsx_export_writes_the_workbook() {
        let mut cfg = ConnConfig::default();
        cfg.kind = DbKind::Sqlite;
        cfg.file_path = ":memory:".into();
        let mut d = crate::sqlite::SqliteDriver::connect(cfg).unwrap();
        let path = std::env::temp_dir().join(format!("celer-export-{}.xlsx", std::process::id()));
        let o = ExportOptions { format: "xlsx".into(), path: path.to_string_lossy().into_owned(), ..ExportOptions::default() };
        let n = export(&mut d, "SELECT 1 AS a, 'x' AS b UNION ALL SELECT 2, NULL", &o, DbKind::Sqlite, &|_| {}, &|| false).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(n, 2);
        assert!(bytes.starts_with(b"PK"), "a zip file");
        assert!(!std::path::Path::new(&format!("{}.partial", o.path)).exists());
        use calamine::Reader;
        let mut book: calamine::Xlsx<_> = calamine::open_workbook_from_rs(std::io::Cursor::new(bytes)).unwrap();
        let range = book.worksheet_range_at(0).unwrap().unwrap();
        let cells: Vec<String> = range.rows().flatten().map(|c| c.to_string()).collect();
        assert_eq!(cells, ["a", "b", "1", "x", "2", ""]);
    }

    #[test]
    fn excel_dates_from_engine_text() {
        assert_eq!(excel_datetime("2024-03-15"), Some((45366.0, DateFmt::Date)));
        assert_eq!(excel_datetime("1900-03-01"), Some((61.0, DateFmt::Date)));
        assert_eq!(excel_datetime("2024-03-15 12:00:00"), Some((45366.5, DateFmt::DateTime)));
        assert_eq!(excel_datetime("2024-03-15T12:00"), Some((45366.5, DateFmt::DateTime)));
        assert_eq!(excel_datetime("2024-03-15 12:00:00.000000"), Some((45366.5, DateFmt::DateTime)));
        assert_eq!(excel_datetime("2024-03-15 00:00:00.5").map(|x| x.1), Some(DateFmt::DateTimeMs));
        assert_eq!(excel_datetime("06:00:00"), Some((0.25, DateFmt::Time)));
        assert_eq!(excel_datetime("06:00:00.250").map(|x| x.1), Some(DateFmt::TimeMs));
        // Left as text: what Excel cannot hold exactly.
        for s in [
            "2024-03-15 10:20:30+01",
            "2024-03-15 10:20:30.123456",
            "1900-02-28",
            "0044-03-15 BC",
            "infinity",
            "838:59:59",
            "-10:00:00",
            "1 10:00:00",
            "12345-01-01",
            "2024-3-5",
            "",
        ] {
            assert_eq!(excel_datetime(s), None, "{s}");
        }
    }

    /// Date columns land as Excel dates, which the import reads back as the same values.
    #[test]
    fn xlsx_export_types_dates() {
        let mut cfg = ConnConfig::default();
        cfg.kind = DbKind::Sqlite;
        cfg.file_path = ":memory:".into();
        let mut d = crate::sqlite::SqliteDriver::connect(cfg).unwrap();
        d.execute(
            "CREATE TABLE t (d DATE, ts DATETIME, ms DATETIME, tm TIME, tz DATETIME); \
             INSERT INTO t VALUES ('2024-03-15', '2024-03-15 10:20:30', '2024-03-15 10:20:30.125', '06:30:00', '2024-03-15 10:20:30+01')",
            10,
        )
        .unwrap();
        let path = std::env::temp_dir().join(format!("celer-export-dates-{}.xlsx", std::process::id()));
        let o = ExportOptions { format: "xlsx".into(), path: path.to_string_lossy().into_owned(), ..ExportOptions::default() };
        export(&mut d, "SELECT * FROM t", &o, DbKind::Sqlite, &|_| {}, &|| false).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        use calamine::Reader;
        let mut book: calamine::Xlsx<_> = calamine::open_workbook_from_rs(std::io::Cursor::new(bytes)).unwrap();
        let range = book.worksheet_range_at(0).unwrap().unwrap();
        let row: Vec<&calamine::Data> = range.rows().nth(1).unwrap().iter().collect();
        assert!(row[..4].iter().all(|c| matches!(c, calamine::Data::DateTime(_))), "{row:?}");
        let typed: Vec<crate::sheets::SheetCell> = row.iter().map(|c| crate::sheets::typed(c)).collect();
        use crate::sheets::SheetCell;
        assert_eq!(
            typed,
            [
                SheetCell::Date { d: "2024-03-15".into() },
                SheetCell::Date { d: "2024-03-15 10:20:30".into() },
                SheetCell::Date { d: "2024-03-15 10:20:30.125".into() },
                SheetCell::Time { t: "06:30:00".into() },
                SheetCell::Text("2024-03-15 10:20:30+01".into()),
            ]
        );
    }

    /// Past Excel's row limit the export stops at the first row too many, without reading the rest.
    #[test]
    fn xlsx_row_limit_stops_early() {
        let mut cfg = ConnConfig::default();
        cfg.kind = DbKind::Sqlite;
        cfg.file_path = ":memory:".into();
        let mut d = crate::sqlite::SqliteDriver::connect(cfg).unwrap();
        let path = std::env::temp_dir().join(format!("celer-export-limit-{}.xlsx", std::process::id()));
        let o = ExportOptions { format: "xlsx".into(), path: path.to_string_lossy().into_owned(), ..ExportOptions::default() };
        let read = std::cell::Cell::new(0u64);
        let sql = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 2000000) SELECT i FROM n";
        let e = export(&mut d, sql, &o, DbKind::Sqlite, &|n| read.set(n), &|| false).unwrap_err();
        assert!(e.to_string().contains("como máximo"), "{e}");
        assert!(read.get() < XLSX_MAX_ROWS as u64 + PAGE as u64, "{}", read.get());
        assert!(!path.exists() && !std::path::Path::new(&format!("{}.partial", o.path)).exists());
    }

    /// The same against PostgreSQL (CELER_PG_TEST), where the export reads a server cursor page by page.
    #[test]
    fn pg_cancel_stops_between_pages() {
        let Ok(spec) = std::env::var("CELER_PG_TEST") else { return };
        let mut cfg = ConnConfig::default();
        cfg.kind = DbKind::Postgres;
        cfg.encryption = "off".into();
        for (k, v) in spec.split_whitespace().filter_map(|p| p.split_once('=')) {
            match k {
                "host" => cfg.host = v.into(),
                "port" => cfg.port = v.parse().ok(),
                "user" => cfg.user = v.into(),
                "password" => cfg.password = Some(v.into()),
                "dbname" => cfg.database = v.into(),
                _ => {}
            }
        }
        let mut d = crate::postgres::PostgresDriver::connect(cfg).unwrap();
        let path = std::env::temp_dir().join(format!("celer-export-pgcancel-{}.csv", std::process::id()));
        let o = ExportOptions { path: path.to_string_lossy().into_owned(), ..ExportOptions::default() };
        let rows = std::cell::Cell::new(0u64);
        let res = export(&mut d, "SELECT * FROM generate_series(1, 5000000)", &o, DbKind::Postgres, &|n| rows.set(n), &|| rows.get() >= 20_000);
        let _ = std::fs::remove_file(&path);
        assert_eq!(res.unwrap_err().to_string(), CANCELLED);
        assert_eq!(rows.get(), 20_000);
        assert!(d.execute("SELECT 1", 10).is_ok());
    }

    #[test]
    fn json_keeps_column_order() {
        let mut cfg = ConnConfig::default();
        cfg.kind = DbKind::Sqlite;
        cfg.file_path = ":memory:".into();
        let mut d = crate::sqlite::SqliteDriver::connect(cfg).unwrap();
        let path = std::env::temp_dir().join(format!("celer-export-json-{}.json", std::process::id()));
        let o = ExportOptions { format: "json".into(), path: path.to_string_lossy().into_owned(), ..ExportOptions::default() };
        export(&mut d, "SELECT 1 AS zeta, 'x\"y' AS alfa, NULL AS id, 2.5 AS id", &o, DbKind::Sqlite, &|_| {}, &|| false).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(text, "[\n  {\"zeta\":1,\"alfa\":\"x\\\"y\",\"id\":null,\"id_2\":2.5}\n]\n");
        let back: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(back[0]["id_2"], 2.5);
    }

    #[test]
    fn follows_the_grids_column_order() {
        let mut cfg = ConnConfig::default();
        cfg.kind = DbKind::Sqlite;
        cfg.file_path = ":memory:".into();
        let mut d = crate::sqlite::SqliteDriver::connect(cfg).unwrap();
        let path = std::env::temp_dir().join(format!("celer-export-order-{}.csv", std::process::id()));
        let sql = "SELECT 1 AS a, 'x' AS b, NULL AS c";
        let order = |names: &[&str], order: &[usize]| ColumnOrder { names: names.iter().map(|n| n.to_string()).collect(), order: order.to_vec() };
        let run = |column_order: Option<ColumnOrder>, d: &mut crate::sqlite::SqliteDriver| {
            let o = ExportOptions { path: path.to_string_lossy().into_owned(), bom: false, null_text: "-".into(), column_order, ..ExportOptions::default() };
            export(d, sql, &o, DbKind::Sqlite, &|_| {}, &|| false).unwrap();
            let text = std::fs::read_to_string(&path).unwrap();
            let _ = std::fs::remove_file(&path);
            text
        };
        assert_eq!(run(Some(order(&["a", "b", "c"], &[2, 0, 1])), &mut d), "c;a;b\r\n-;1;x\r\n");
        assert_eq!(run(None, &mut d), "a;b;c\r\n1;x;-\r\n");
        // Made for other columns, or not a permutation: the query's own order.
        assert_eq!(run(Some(order(&["a", "b", "z"], &[2, 0, 1])), &mut d), "a;b;c\r\n1;x;-\r\n");
        assert_eq!(run(Some(order(&["a", "b", "c"], &[2, 2, 1])), &mut d), "a;b;c\r\n1;x;-\r\n");
        assert_eq!(run(Some(order(&["a", "b", "c"], &[0, 1, 3])), &mut d), "a;b;c\r\n1;x;-\r\n");
    }

    #[test]
    fn json_keys_are_unique() {
        assert_eq!(unique_names(["id", "name", "id", "id"].into_iter()), ["id", "name", "id_2", "id_3"]);
        assert_eq!(unique_names(["id", "id", "id_2"].into_iter()), ["id", "id_3", "id_2"]);
        assert_eq!(unique_names(["a", "b"].into_iter()), ["a", "b"]);
    }
}
