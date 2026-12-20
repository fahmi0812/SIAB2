#![forbid(unsafe_code)]
//! Streaming CSV (`csv::ByteRecord` reuse) and XLSX (`calamine`) importer matching SIAB2 `import-file.parser.ts`.

use crate::DocError;
use calamine::{Data, Range, Reader, open_workbook_auto};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{BufRead, Cursor, Read};
use std::path::Path;

pub const XLSX_HEADER_HINTS: &[&str] = &[
    "username",
    "fullname",
    "full name",
    "nama",
    "nis",
    "nisn",
    "nkd",
    "nomor kartu digital",
    "nip",
    "role",
    "kelas",
    "jabatan",
    "tipe user",
    "code",
    "name",
    "yearlabel",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportSummary {
    pub headers: Vec<String>,
    pub total_rows: usize,
    pub valid_rows: usize,
    pub invalid_rows: usize,
    pub sheet_count: usize,
    pub delimiter: Option<char>,
}

fn strip_utf8_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes)
}

fn parse_sep_directive(line: &[u8]) -> Option<u8> {
    let text = std::str::from_utf8(line).ok()?.trim();
    if text.len() == 5 && text[..4].eq_ignore_ascii_case("sep=") {
        let delim = text.as_bytes()[4];
        if delim == b',' || delim == b';' {
            return Some(delim);
        }
    }
    None
}

fn detect_csv_delimiter(header_line: &[u8]) -> u8 {
    let mut in_quotes = false;
    let mut commas = 0usize;
    let mut semicolons = 0usize;

    for &b in header_line {
        match b {
            b'"' => in_quotes = !in_quotes,
            b',' if !in_quotes => commas += 1,
            b';' if !in_quotes => semicolons += 1,
            _ => {}
        }
    }

    if semicolons > commas { b';' } else { b',' }
}

fn read_next_non_empty_line<R: BufRead>(
    reader: &mut R,
    strip_bom: bool,
) -> Result<Option<Vec<u8>>, DocError> {
    let mut buf = Vec::new();
    let mut first = strip_bom;
    loop {
        buf.clear();
        let n = reader.read_until(b'\n', &mut buf)?;
        if n == 0 {
            return Ok(None);
        }
        let slice = if first {
            first = false;
            strip_utf8_bom(&buf)
        } else {
            &buf
        };
        let is_blank = slice
            .iter()
            .all(|&b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'));
        if !is_blank {
            return Ok(Some(slice.to_vec()));
        }
    }
}

/// Default CSV row validator: valid UTF-8 and at least one non-empty trimmed cell.
pub fn csv_record_is_valid(_headers: &[String], record: &csv::ByteRecord) -> bool {
    let mut has_non_empty = false;
    for field in record.iter() {
        let Ok(s) = std::str::from_utf8(field) else {
            return false;
        };
        if !s.trim().is_empty() {
            has_non_empty = true;
        }
    }
    has_non_empty
}

/// Stream CSV rows using a single reusable `csv::ByteRecord` without loading all rows into RAM.
///
/// Strips UTF-8 BOM and optional `sep=,` / `sep=;` directive, supports `,` and `;` delimiters.
pub fn import_csv_streaming<R, F>(mut reader: R, mut on_row: F) -> Result<ImportSummary, DocError>
where
    R: BufRead,
    F: FnMut(&[String], &csv::ByteRecord) -> bool,
{
    let Some(first_line) = read_next_non_empty_line(&mut reader, true)? else {
        return Ok(ImportSummary {
            headers: Vec::new(),
            total_rows: 0,
            valid_rows: 0,
            invalid_rows: 0,
            sheet_count: 1,
            delimiter: None,
        });
    };

    let (delimiter, header_line) = if let Some(delim) = parse_sep_directive(&first_line) {
        let Some(next_line) = read_next_non_empty_line(&mut reader, false)? else {
            return Ok(ImportSummary {
                headers: Vec::new(),
                total_rows: 0,
                valid_rows: 0,
                invalid_rows: 0,
                sheet_count: 1,
                delimiter: Some(delim as char),
            });
        };
        (delim, next_line)
    } else {
        let delim = detect_csv_delimiter(&first_line);
        (delim, first_line)
    };

    let chained = Cursor::new(header_line).chain(reader);
    let mut csv_reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .flexible(true)
        .trim(csv::Trim::All)
        .has_headers(true)
        .from_reader(chained);

    let headers: Vec<String> = csv_reader
        .byte_headers()?
        .iter()
        .map(|h| String::from_utf8_lossy(h).trim().to_owned())
        .collect();

    let mut record = csv::ByteRecord::new();
    let mut total_rows = 0usize;
    let mut valid_rows = 0usize;
    let mut invalid_rows = 0usize;

    while csv_reader.read_byte_record(&mut record)? {
        total_rows += 1;
        if on_row(&headers, &record) {
            valid_rows += 1;
        } else {
            invalid_rows += 1;
        }
    }

    Ok(ImportSummary {
        headers,
        total_rows,
        valid_rows,
        invalid_rows,
        sheet_count: 1,
        delimiter: Some(delimiter as char),
    })
}

/// Collect CSV rows into `Vec<BTreeMap<String, String>>` (for tests and small imports).
pub fn import_csv_collect<R: BufRead>(
    reader: R,
) -> Result<(ImportSummary, Vec<BTreeMap<String, String>>), DocError> {
    let mut rows = Vec::new();
    let summary = import_csv_streaming(reader, |headers, record| {
        let valid = csv_record_is_valid(headers, record);
        if valid {
            let mut map = BTreeMap::new();
            for (idx, header) in headers.iter().enumerate() {
                if header.is_empty() {
                    continue;
                }
                let val = record
                    .get(idx)
                    .map(|b| String::from_utf8_lossy(b).trim().to_owned())
                    .unwrap_or_default();
                map.insert(header.clone(), val);
            }
            rows.push(map);
        }
        valid
    })?;
    Ok((summary, rows))
}

fn normalize_calamine_cell(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.trim().to_owned(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) => {
            if f.is_finite() && f.fract() == 0.0 && f.abs() < 9_007_199_254_740_992.0 {
                format!("{}", *f as i64)
            } else {
                f.to_string()
            }
        }
        Data::Bool(b) => b.to_string(),
        Data::DateTime(dt) => dt.as_f64().to_string(),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.trim().to_owned(),
        Data::Error(e) => format!("{e:?}"),
    }
}

pub fn header_score(values: &[String]) -> usize {
    let joined = values.join(" ").to_ascii_lowercase();
    let non_empty = values.iter().filter(|v| !v.is_empty()).count();
    let hint_hits = XLSX_HEADER_HINTS
        .iter()
        .filter(|&&hint| joined.contains(hint))
        .count();
    hint_hits * 10 + non_empty.min(10)
}

fn detect_header_row(range: &Range<Data>) -> usize {
    let max_rows = range.height().min(10);
    let mut best_row = 0usize;
    let mut best_score = -1isize;

    for row_idx in 0..max_rows {
        let values: Vec<String> = range
            .rows()
            .nth(row_idx)
            .map(|r| r.iter().map(normalize_calamine_cell).collect())
            .unwrap_or_default();
        let score = header_score(&values) as isize;
        if score > best_score {
            best_score = score;
            best_row = row_idx;
        }
    }

    best_row
}

/// Stream rows across all sheets of an XLSX workbook via `calamine` with 10-row header detection.
pub fn import_xlsx_streaming<F>(path: &Path, mut on_row: F) -> Result<ImportSummary, DocError>
where
    F: FnMut(&str, &[String], &[String]) -> bool,
{
    let mut workbook = open_workbook_auto(path)?;
    let sheet_names = workbook.sheet_names().to_vec();
    let mut first_headers = Vec::new();
    let mut total_rows = 0usize;
    let mut valid_rows = 0usize;
    let mut invalid_rows = 0usize;
    let mut values_buf = Vec::new();

    for sheet_name in &sheet_names {
        let range = match workbook.worksheet_range(sheet_name) {
            Ok(r) => r,
            Err(_) => continue,
        };
        if range.is_empty() {
            continue;
        }

        let header_idx = detect_header_row(&range);
        let headers: Vec<String> = range
            .rows()
            .nth(header_idx)
            .map(|r| r.iter().map(normalize_calamine_cell).collect())
            .unwrap_or_default();

        if headers.iter().all(|h| h.is_empty()) {
            continue;
        }
        if first_headers.is_empty() {
            first_headers = headers.clone();
        }

        for row in range.rows().skip(header_idx + 1) {
            values_buf.clear();
            let mut has_data = false;
            for (col_idx, header) in headers.iter().enumerate() {
                let text = row
                    .get(col_idx)
                    .map(normalize_calamine_cell)
                    .unwrap_or_default();
                if !header.is_empty() && !text.is_empty() {
                    has_data = true;
                }
                values_buf.push(text);
            }
            if !has_data {
                continue;
            }
            total_rows += 1;
            if on_row(sheet_name, &headers, &values_buf) {
                valid_rows += 1;
            } else {
                invalid_rows += 1;
            }
        }
    }

    Ok(ImportSummary {
        headers: first_headers,
        total_rows,
        valid_rows,
        invalid_rows,
        sheet_count: sheet_names.len(),
        delimiter: None,
    })
}

/// Collect XLSX rows across all sheets, injecting `__sheetName` matching `import-file.parser.ts`.
pub fn import_xlsx_collect(
    path: &Path,
) -> Result<(ImportSummary, Vec<BTreeMap<String, String>>), DocError> {
    let mut rows = Vec::new();
    let summary = import_xlsx_streaming(path, |sheet_name, headers, values| {
        let mut item = BTreeMap::new();
        item.insert("__sheetName".to_owned(), sheet_name.to_owned());
        for (idx, header) in headers.iter().enumerate() {
            if header.is_empty() {
                continue;
            }
            let val = values.get(idx).cloned().unwrap_or_default();
            item.insert(header.clone(), val);
        }
        rows.push(item);
        true
    })?;
    Ok((summary, rows))
}
