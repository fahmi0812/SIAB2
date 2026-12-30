#![forbid(unsafe_code)]
//! Streaming CSV and XLSX report exporter matching SIAB2 `report-document-exporter.ts`.

use crate::DocError;
use crate::sanitize::sanitize_spreadsheet_text;
use rust_xlsxwriter::{
    Color, DocProperties, Format, FormatAlign, FormatBorder, Workbook, Worksheet,
};
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::fmt;
use std::io::{BufRead, BufWriter, Write};
use std::path::Path;

pub const MAX_PRINT_DOCUMENT_ROWS: usize = 1000;
pub const EMPTY_REPORT_MESSAGE: &str = "Tidak ada data pada periode ini.";
pub const REPORT_SHEET_NAME: &str = "Laporan Resmi";
pub const METADATA_SHEET_NAME: &str = "Metadata";

const BRAND_GREEN: u32 = 0x126B3A;
const BRAND_GOLD: u32 = 0xD7A928;
const LIGHT_GOLD: u32 = 0xFFF7D8;
const BORDER_COLOR: u32 = 0xC8D5CC;
const TEXT_COLOR: u32 = 0x1F2937;
const MUTED_COLOR: u32 = 0x64748B;
const ZEBRA_FILL: u32 = 0xF8FAFC;
const WARNING_TEXT: u32 = 0x92400E;
const WHITE: u32 = 0xFFFFFF;

/// Look up canonical Indonesian column label from SIAB2 `REPORT_COLUMN_LABELS`.
pub fn report_column_label(key: &str) -> Option<&'static str> {
    match key {
        "evidence_label" => Some("Label Bukti"),
        "class_id" => Some("ID Kelas"),
        "class_code" => Some("Kode Kelas"),
        "class_name" => Some("Nama Kelas"),
        "session_count" => Some("Jumlah Sesi"),
        "closed_session_count" | "closed_sessions" => Some("Sesi Ditutup"),
        "coverage_percent" => Some("Cakupan (%)"),
        "attendance_coverage_percent" => Some("Cakupan Presensi (%)"),
        "session_coverage_percent" => Some("Cakupan Sesi (%)"),
        "presence_percent" => Some("Kehadiran (%)"),
        "present_percent" => Some("Hadir (%)"),
        "teacher_count" => Some("Jumlah Guru"),
        "subject_count" => Some("Jumlah Mapel"),
        "class_count" => Some("Jumlah Kelas"),
        "student_id" => Some("ID Siswa"),
        "full_name" => Some("Nama Lengkap"),
        "username" => Some("Username"),
        "attendance_count" => Some("Jumlah Presensi"),
        "assessed_day_count" => Some("Hari Dinilai"),
        "complete_day_count" => Some("Hari Lengkap"),
        "completion_percent" => Some("Kelengkapan (%)"),
        "missing_arrival_day_count" => Some("Hari Belum Scan Datang"),
        "missing_departure_day_count" => Some("Hari Belum Scan Pulang"),
        "missing_class_attendance_day_count" => Some("Hari Belum Absen Kelas"),
        "missing_prayer_day_count" => Some("Hari Belum Scan Sholat"),
        "needs_verification_day_count" => Some("Hari Perlu Verifikasi"),
        "gate_arrival_day_count" | "arrival_day_count" => Some("Hari Scan Datang"),
        "gate_departure_day_count" | "departure_day_count" => Some("Hari Scan Pulang"),
        "required_prayer_count" => Some("Sholat Wajib"),
        "completed_prayer_count" => Some("Sholat Tercatat"),
        "defaulted_attendance_count" => Some("Presensi Belum Dikonfirmasi"),
        "scanned_day_count" => Some("Hari Ada Scan"),
        "first_scan_at" => Some("Scan Pertama"),
        "last_scan_at" => Some("Scan Terakhir"),
        "class_codes" => Some("Kode Kelas"),
        "subject_codes" | "subject_code" => Some("Kode Mapel"),
        "latest_at" => Some("Terakhir"),
        "subject_id" => Some("ID Mapel"),
        "subject_name" => Some("Nama Mapel"),
        "teacher_id" => Some("ID Guru"),
        "month" => Some("Bulan"),
        "hadir" => Some("Hadir"),
        "telat" => Some("Telat"),
        "izin" => Some("Izin"),
        "sakit" => Some("Sakit"),
        "alpa" => Some("Alpa"),
        "excused_absence" => Some("Izin/Sakit/Dinas"),
        "alpa_mengajar" => Some("Alpa Mengajar"),
        "session_id" => Some("ID Sesi"),
        "teacher_name" => Some("Nama Guru"),
        "role" => Some("Peran"),
        "date" => Some("Tanggal"),
        "time" => Some("Waktu"),
        "activity" => Some("Aktivitas"),
        "direction" => Some("Arah"),
        "datang" => Some("Datang"),
        "pulang" => Some("Pulang"),
        "gate_arrival_at" => Some("Scan Datang"),
        "gate_departure_at" => Some("Scan Pulang"),
        "class_attendance" => Some("Absensi Kelas"),
        "prayer_attendance" | "prayer_type" => Some("Sholat"),
        "final_status" => Some("Status Akhir"),
        "note" => Some("Keterangan"),
        "school_class" => Some("Kelas"),
        "scanned_at" => Some("Waktu Scan"),
        "reader" => Some("HP Scanner"),
        "dhuha_count" => Some("Jumlah Dhuha"),
        "dzuhur_count" => Some("Jumlah Dzuhur"),
        "ashar_count" => Some("Jumlah Ashar"),
        "period_summary" => Some("Ringkasan Periode"),
        "status" => Some("Status"),
        "starts_at" => Some("Mulai"),
        "ends_at" => Some("Selesai"),
        "started_at" => Some("Masuk Kelas"),
        "closed_at" => Some("Tutup Sesi"),
        "expected_actions" => Some("Aksi Wajib"),
        "recorded_actions" => Some("Aksi Terekam"),
        "missing_actions" => Some("Aksi Kurang"),
        _ => None,
    }
}

/// Label fallback matching TS `labelForKey(key)`.
pub fn label_for_key(key: &str) -> String {
    if let Some(label) = report_column_label(key) {
        return label.to_owned();
    }
    key.split('_')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => {
                    let mut out = String::with_capacity(word.len());
                    for up in first.to_uppercase() {
                        out.push(up);
                    }
                    out.push_str(chars.as_str());
                    out
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Ordered key-value pairs preserving JSON insertion order for metadata parity.
#[derive(Debug, Clone, Default, Serialize)]
pub struct OrderedEntries(pub Vec<(String, Value)>);

impl<'de> Deserialize<'de> for OrderedEntries {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct OrderedMapVisitor;

        impl<'de> Visitor<'de> for OrderedMapVisitor {
            type Value = OrderedEntries;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a JSON object")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut entries = Vec::with_capacity(map.size_hint().unwrap_or(0));
                while let Some((k, v)) = map.next_entry::<String, Value>()? {
                    entries.push((k, v));
                }
                Ok(OrderedEntries(entries))
            }
        }

        deserializer.deserialize_map(OrderedMapVisitor)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportColumn {
    pub key: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DateRange {
    pub from: String,
    pub to: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportDocumentMetadata {
    pub generated_at: String,
    pub generated_by: String,
    pub report_type: String,
    pub format: String,
    #[serde(default)]
    pub filters: OrderedEntries,
    pub warning: Option<String>,
    #[serde(default)]
    pub counts: OrderedEntries,
    pub range: DateRange,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportHeader {
    pub title: String,
    pub subtitle: String,
    pub institution: String,
    pub application_name: String,
    pub address_line: String,
    pub metadata: ReportDocumentMetadata,
    #[serde(default)]
    pub columns: Vec<ExportColumn>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum JsonlRecord {
    Header(Box<ReportHeader>),
    Row { data: Map<String, Value> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum XlsxMode {
    Auto,
    ConstantMemory,
    Standard,
}

impl XlsxMode {
    pub fn parse(raw: &str) -> Result<Self, DocError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "constant-memory" | "constant_memory" | "streaming" => Ok(Self::ConstantMemory),
            "standard" => Ok(Self::Standard),
            other => Err(DocError::InvalidArgument(format!(
                "unsupported xlsx mode '{other}', expected auto|constant-memory|standard"
            ))),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CsvExportStats {
    pub rows_written: usize,
    pub bytes_written: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XlsxExportStats {
    pub rows_written: usize,
    pub mode_used: XlsxMode,
    pub sheets: Vec<String>,
}

fn format_json_number(n: &serde_json::Number) -> String {
    if let Some(f) = n.as_f64() {
        if f.is_finite() && f.fract() == 0.0 && f.abs() < 9_007_199_254_740_992.0 {
            let i = f as i64;
            return if i == 0 {
                "0".to_owned()
            } else {
                i.to_string()
            };
        }
    }
    n.to_string()
}

fn format_metadata_value(value: &Value) -> String {
    match value {
        Value::Null => "-".to_owned(),
        Value::String(s) if s.is_empty() => "-".to_owned(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => format_json_number(n),
        Value::Array(items) => {
            if items.is_empty() {
                "-".to_owned()
            } else {
                items
                    .iter()
                    .map(format_metadata_value)
                    .collect::<Vec<_>>()
                    .join(" | ")
            }
        }
        Value::Object(map) => {
            if map.is_empty() {
                "-".to_owned()
            } else {
                map.iter()
                    .map(|(k, v)| format!("{}: {}", label_for_key(k), format_metadata_value(v)))
                    .collect::<Vec<_>>()
                    .join(" · ")
            }
        }
    }
}

fn object_metadata_rows(prefix: &str, entries: &OrderedEntries) -> Vec<(String, String)> {
    let filtered: Vec<&(String, Value)> = entries
        .0
        .iter()
        .filter(|(_, value)| !matches!(value, Value::Null) && value.as_str() != Some(""))
        .collect();
    if filtered.is_empty() {
        return vec![(prefix.to_owned(), "-".to_owned())];
    }
    filtered
        .into_iter()
        .map(|(key, value)| {
            (
                format!("{prefix} - {}", label_for_key(key)),
                format_metadata_value(value),
            )
        })
        .collect()
}

pub fn metadata_rows(header: &ReportHeader) -> Vec<(String, String)> {
    let mut rows = vec![
        ("Nama dokumen".to_owned(), header.title.clone()),
        ("Sistem".to_owned(), header.application_name.clone()),
        ("Institusi".to_owned(), header.institution.clone()),
        ("Periode".to_owned(), header.metadata.range.label.clone()),
        ("Dibuat pada".to_owned(), header.metadata.generated_at.clone()),
        ("Dibuat oleh".to_owned(), header.metadata.generated_by.clone()),
        (
            "Jenis laporan".to_owned(),
            header.metadata.report_type.clone(),
        ),
        (
            "Peringatan".to_owned(),
            header
                .metadata
                .warning
                .as_deref()
                .filter(|w| !w.is_empty())
                .unwrap_or("-")
                .to_owned(),
        ),
    ];
    rows.extend(object_metadata_rows("Filter", &header.metadata.filters));
    rows.extend(object_metadata_rows(
        "Ringkasan audit",
        &header.metadata.counts,
    ));
    rows
}

struct CountingWriter<W> {
    inner: W,
    bytes: u64,
}

impl<W: Write> CountingWriter<W> {
    fn new(inner: W) -> Self {
        Self { inner, bytes: 0 }
    }
}

impl<W: Write> Write for CountingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.bytes += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

fn write_escaped_csv_str<W: Write>(writer: &mut W, text: &str) -> std::io::Result<()> {
    let sanitized = sanitize_spreadsheet_text(text);
    let s = sanitized.as_ref();
    let needs_quotes = s.bytes().any(|b| matches!(b, b'"' | b',' | b'\n'));
    if !needs_quotes {
        return writer.write_all(s.as_bytes());
    }
    writer.write_all(b"\"")?;
    let mut first = true;
    for part in s.split('"') {
        if !first {
            writer.write_all(b"\"\"")?;
        }
        writer.write_all(part.as_bytes())?;
        first = false;
    }
    writer.write_all(b"\"")
}

fn write_escaped_csv_value<W: Write>(writer: &mut W, value: Option<&Value>) -> std::io::Result<()> {
    match value {
        None | Some(Value::Null) => Ok(()),
        Some(Value::String(s)) => write_escaped_csv_str(writer, s),
        Some(Value::Number(n)) => {
            let serialized = format_json_number(n);
            write_escaped_csv_str(writer, &serialized)
        }
        Some(other) => {
            let serialized = other.to_string();
            write_escaped_csv_str(writer, &serialized)
        }
    }
}

fn resolve_csv_headers(header: &ReportHeader, first_row: Option<&Map<String, Value>>) -> Vec<String> {
    let mut keys = Vec::with_capacity(header.columns.len() + 1);
    let mut seen = HashSet::with_capacity(header.columns.len() + 2);
    keys.push("evidence_label".to_owned());
    seen.insert("evidence_label".to_owned());

    if !header.columns.is_empty() {
        for col in &header.columns {
            if seen.insert(col.key.clone()) {
                keys.push(col.key.clone());
            }
        }
    } else if let Some(row) = first_row {
        for key in row.keys() {
            if seen.insert(key.clone()) {
                keys.push(key.clone());
            }
        }
    } else {
        keys.push("message".to_owned());
    }

    keys
}

/// Stream SIAB2 CSV directly to any `impl Write` (no `Seek` required, O(1) memory).
pub fn export_csv_stream<W, I>(
    header: &ReportHeader,
    rows: I,
    writer: W,
) -> Result<CsvExportStats, DocError>
where
    W: Write,
    I: IntoIterator<Item = Result<Map<String, Value>, DocError>>,
{
    let mut out = BufWriter::with_capacity(64 * 1024, CountingWriter::new(writer));
    // UTF-8 BOM + sep=, + CRLF
    out.write_all(&[0xEF, 0xBB, 0xBF])?;
    out.write_all(b"sep=,\r\n")?;

    // Metadata comment header block
    write_escaped_csv_str(&mut out, "# Metadata Laporan Resmi SIAB2")?;
    out.write_all(b",\r\n")?;
    for (label, value) in metadata_rows(header) {
        let prefixed = format!("# {label}");
        write_escaped_csv_str(&mut out, &prefixed)?;
        out.write_all(b",")?;
        write_escaped_csv_str(&mut out, &value)?;
        out.write_all(b"\r\n")?;
    }
    out.write_all(b"\r\n")?;

    let mut iter = rows.into_iter();
    let first_row = match iter.next() {
        Some(row_res) => Some(row_res?),
        None => None,
    };

    let Some(first) = first_row else {
        out.write_all(b"evidence_label,message\r\n")?;
        out.write_all(b"normal,")?;
        write_escaped_csv_str(&mut out, EMPTY_REPORT_MESSAGE)?;
        out.write_all(b"\r\n")?;
        out.flush()?;
        let counter = out.into_inner().map_err(|e| e.into_error())?;
        return Ok(CsvExportStats {
            rows_written: 0,
            bytes_written: counter.bytes,
        });
    };

    let csv_headers = resolve_csv_headers(header, Some(&first));
    for (idx, col_key) in csv_headers.iter().enumerate() {
        if idx > 0 {
            out.write_all(b",")?;
        }
        out.write_all(col_key.as_bytes())?;
    }
    out.write_all(b"\r\n")?;

    let default_evidence = Value::String("normal".to_owned());
    let mut rows_written = 0usize;

    let write_row = |out: &mut BufWriter<CountingWriter<W>>,
                     row: &Map<String, Value>,
                     headers: &[String]|
     -> std::io::Result<()> {
        for (idx, key) in headers.iter().enumerate() {
            if idx > 0 {
                out.write_all(b",")?;
            }
            let val = if key == "evidence_label" {
                row.get(key).or(Some(&default_evidence))
            } else {
                row.get(key)
            };
            write_escaped_csv_value(out, val)?;
        }
        out.write_all(b"\r\n")
    };

    write_row(&mut out, &first, &csv_headers)?;
    rows_written += 1;

    for row_res in iter {
        let row = row_res?;
        write_row(&mut out, &row, &csv_headers)?;
        rows_written += 1;
    }

    out.flush()?;
    let counter = out.into_inner().map_err(|e| e.into_error())?;
    Ok(CsvExportStats {
        rows_written,
        bytes_written: counter.bytes,
    })
}

/// Read header line and yield lazy row iterator from a JSONL reader.
pub fn parse_jsonl_stream<R: BufRead>(
    mut reader: R,
) -> Result<(ReportHeader, JsonlRowIter<R>), DocError> {
    let mut line = String::new();
    loop {
        line.clear();
        let read = reader.read_line(&mut line)?;
        if read == 0 {
            return Err(DocError::InvalidFormat(
                "JSONL input ended before header record".to_owned(),
            ));
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let record: JsonlRecord = serde_json::from_str(trimmed)?;
        match record {
            JsonlRecord::Header(header) => {
                return Ok((*header, JsonlRowIter { reader, buf: line }));
            }
            JsonlRecord::Row { .. } => {
                return Err(DocError::InvalidFormat(
                    "JSONL input must begin with a {\"type\":\"header\",...} record".to_owned(),
                ));
            }
        }
    }
}

pub struct JsonlRowIter<R> {
    reader: R,
    buf: String,
}

impl<R: BufRead> Iterator for JsonlRowIter<R> {
    type Item = Result<Map<String, Value>, DocError>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            self.buf.clear();
            match self.reader.read_line(&mut self.buf) {
                Ok(0) => return None,
                Ok(_) => {
                    let trimmed = self.buf.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    match serde_json::from_str::<JsonlRecord>(trimmed) {
                        Ok(JsonlRecord::Row { data }) => return Some(Ok(data)),
                        Ok(JsonlRecord::Header(_)) => {
                            return Some(Err(DocError::InvalidFormat(
                                "unexpected duplicate header record in JSONL stream".to_owned(),
                            )));
                        }
                        Err(err) => return Some(Err(DocError::Json(err))),
                    }
                }
                Err(err) => return Some(Err(DocError::Io(err))),
            }
        }
    }
}

/// Convenience streaming CSV export directly from a JSONL stream.
pub fn export_csv_from_jsonl<R: BufRead, W: Write>(
    reader: R,
    writer: W,
) -> Result<CsvExportStats, DocError> {
    let (header, rows) = parse_jsonl_stream(reader)?;
    export_csv_stream(&header, rows, writer)
}

fn resolve_xlsx_columns(
    header: &ReportHeader,
    first_row: Option<&Map<String, Value>>,
) -> Vec<ExportColumn> {
    if !header.columns.is_empty() {
        return header.columns.clone();
    }
    if let Some(row) = first_row {
        return row
            .keys()
            .map(|k| ExportColumn {
                key: k.clone(),
                label: label_for_key(k),
            })
            .collect();
    }
    vec![ExportColumn {
        key: "message".to_owned(),
        label: "Pesan".to_owned(),
    }]
}

fn write_xlsx_cell(
    worksheet: &mut Worksheet,
    row: u32,
    col: u16,
    value: Option<&Value>,
    fmt: &Format,
) -> Result<(), DocError> {
    match value {
        None | Some(Value::Null) => {
            worksheet.write_string_with_format(row, col, "", fmt)?;
        }
        Some(Value::String(s)) => {
            let clean = sanitize_spreadsheet_text(s);
            worksheet.write_string_with_format(row, col, clean.as_ref(), fmt)?;
        }
        Some(Value::Number(n)) => {
            if let Some(num) = n.as_f64() {
                worksheet.write_number_with_format(row, col, num, fmt)?;
            } else {
                let s = n.to_string();
                let clean = sanitize_spreadsheet_text(&s);
                worksheet.write_string_with_format(row, col, clean.as_ref(), fmt)?;
            }
        }
        Some(Value::Bool(b)) => {
            worksheet.write_boolean_with_format(row, col, *b, fmt)?;
        }
        Some(other) => {
            let serialized = other.to_string();
            let clean = sanitize_spreadsheet_text(&serialized);
            worksheet.write_string_with_format(row, col, clean.as_ref(), fmt)?;
        }
    }
    Ok(())
}

struct SheetFormats {
    title_green: Format,
    app_name: Format,
    address_muted: Format,
    gold_rule: Format,
    doc_title: Format,
    subtitle_muted: Format,
    meta_label: Format,
    meta_value: Format,
    warning_banner: Format,
    table_header: Format,
    row_even: Format,
    row_odd: Format,
    signature: Format,
}

impl SheetFormats {
    fn new() -> Self {
        Self {
            title_green: Format::new()
                .set_bold()
                .set_font_size(16)
                .set_font_color(Color::RGB(BRAND_GREEN)),
            app_name: Format::new()
                .set_font_size(11)
                .set_font_color(Color::RGB(TEXT_COLOR)),
            address_muted: Format::new()
                .set_font_size(10)
                .set_font_color(Color::RGB(MUTED_COLOR)),
            gold_rule: Format::new()
                .set_border_bottom(FormatBorder::Medium)
                .set_border_bottom_color(Color::RGB(BRAND_GOLD)),
            doc_title: Format::new()
                .set_bold()
                .set_font_size(14)
                .set_font_color(Color::RGB(TEXT_COLOR)),
            subtitle_muted: Format::new()
                .set_font_size(10)
                .set_font_color(Color::RGB(MUTED_COLOR)),
            meta_label: Format::new()
                .set_bold()
                .set_font_color(Color::RGB(TEXT_COLOR)),
            meta_value: Format::new()
                .set_font_color(Color::RGB(MUTED_COLOR))
                .set_text_wrap()
                .set_align(FormatAlign::Top),
            warning_banner: Format::new()
                .set_bold()
                .set_background_color(Color::RGB(LIGHT_GOLD))
                .set_font_color(Color::RGB(WARNING_TEXT)),
            table_header: Format::new()
                .set_bold()
                .set_font_color(Color::RGB(WHITE))
                .set_background_color(Color::RGB(BRAND_GREEN))
                .set_align(FormatAlign::Center)
                .set_align(FormatAlign::VerticalCenter)
                .set_text_wrap()
                .set_border(FormatBorder::Thin)
                .set_border_color(Color::RGB(BORDER_COLOR)),
            row_even: Format::new()
                .set_align(FormatAlign::Top)
                .set_text_wrap()
                .set_background_color(Color::RGB(ZEBRA_FILL))
                .set_border_bottom(FormatBorder::Hair)
                .set_border_bottom_color(Color::RGB(BORDER_COLOR)),
            row_odd: Format::new()
                .set_align(FormatAlign::Top)
                .set_text_wrap()
                .set_border_bottom(FormatBorder::Hair)
                .set_border_bottom_color(Color::RGB(BORDER_COLOR)),
            signature: Format::new()
                .set_align(FormatAlign::Top)
                .set_text_wrap(),
        }
    }
}

fn configure_report_page_and_columns(
    worksheet: &mut Worksheet,
    columns: &[ExportColumn],
) -> Result<(), DocError> {
    worksheet.set_name(REPORT_SHEET_NAME)?;
    worksheet.set_landscape();
    worksheet.set_paper_size(9); // A4
    worksheet.set_print_fit_to_pages(1, 0);

    for (idx, col) in columns.iter().enumerate() {
        let width = (col.label.chars().count() + 8).clamp(16, 42) as f64;
        worksheet.set_column_width(idx as u16, width)?;
    }
    for idx in columns.len()..8 {
        worksheet.set_column_width(idx as u16, 16.0)?;
    }
    Ok(())
}

fn write_metadata_sheet(
    workbook: &mut Workbook,
    header: &ReportHeader,
    formats: &SheetFormats,
) -> Result<(), DocError> {
    let sheet = workbook.add_worksheet();
    sheet.set_name(METADATA_SHEET_NAME)?;
    sheet.set_column_width(0, 28.0)?;
    sheet.set_column_width(1, 90.0)?;

    let header_fmt = Format::new()
        .set_bold()
        .set_font_color(Color::RGB(WHITE))
        .set_background_color(Color::RGB(BRAND_GREEN))
        .set_align(FormatAlign::Top)
        .set_text_wrap()
        .set_border_bottom(FormatBorder::Hair)
        .set_border_bottom_color(Color::RGB(BORDER_COLOR));
    let cell_fmt = &formats.row_odd;

    sheet.write_string_with_format(0, 0, "Field", &header_fmt)?;
    sheet.write_string_with_format(0, 1, "Nilai", &header_fmt)?;

    let meta = metadata_rows(header);
    for (idx, (field, value)) in meta.iter().enumerate() {
        let row = (idx + 1) as u32;
        sheet.write_string_with_format(row, 0, field, cell_fmt)?;
        sheet.write_string_with_format(row, 1, value, cell_fmt)?;
    }

    sheet.set_freeze_panes(1, 0)?;
    sheet.autofilter(0, 0, meta.len() as u32, 1)?;
    Ok(())
}

fn write_xlsx_standard(
    header: &ReportHeader,
    rows: Vec<Map<String, Value>>,
    output_path: &Path,
) -> Result<XlsxExportStats, DocError> {
    let mut workbook = Workbook::new();
    let props = DocProperties::new()
        .set_author("SIAB2 - MAN 1 Rokan Hulu")
        .set_title(&header.title)
        .set_subject(&header.subtitle);
    workbook.set_properties(&props);

    let formats = SheetFormats::new();
    let has_rows = !rows.is_empty();
    let columns = if has_rows {
        resolve_xlsx_columns(header, rows.first())
    } else {
        vec![ExportColumn {
            key: "message".to_owned(),
            label: "Pesan".to_owned(),
        }]
    };

    let worksheet = workbook.add_worksheet();
    configure_report_page_and_columns(worksheet, &columns)?;

    // Letterhead with multi-column merges matching ExcelJS (`B1:H1`, `B2:H2`, `B3:H3`, `A5:H5`, `A6:H6`).
    worksheet.merge_range(
        0,
        1,
        0,
        7,
        &header.institution.to_uppercase(),
        &formats.title_green,
    )?;
    worksheet.merge_range(1, 1, 1, 7, &header.application_name, &formats.app_name)?;
    worksheet.merge_range(2, 1, 2, 7, &header.address_line, &formats.address_muted)?;
    worksheet.set_row_height(3, 6.0)?;
    for col in 0..8u16 {
        worksheet.write_blank(3, col, &formats.gold_rule)?;
    }
    worksheet.merge_range(4, 0, 4, 7, &header.title, &formats.doc_title)?;
    let subtitle_line = format!("{} · {}", header.subtitle, header.metadata.range.label);
    worksheet.merge_range(5, 0, 5, 7, &subtitle_line, &formats.subtitle_muted)?;

    // Metadata block starting at row 8 (0-indexed row 7).
    let mut row_idx = 7u32;
    for (label, value) in metadata_rows(header) {
        worksheet.write_string_with_format(row_idx, 0, &label, &formats.meta_label)?;
        worksheet.write_string_with_format(row_idx, 1, &value, &formats.meta_value)?;
        row_idx += 1;
    }
    if let Some(warning) = header
        .metadata
        .warning
        .as_deref()
        .filter(|w| !w.is_empty())
    {
        let last_col = columns.len().max(2).saturating_sub(1) as u16;
        worksheet.merge_range(
            row_idx,
            0,
            row_idx,
            last_col,
            &format!("PERINGATAN: {warning}"),
            &formats.warning_banner,
        )?;
        row_idx += 1;
    }

    let start_row = (row_idx + 2).max(17);
    worksheet.set_freeze_panes(start_row + 1, 0)?;

    for (col_idx, col) in columns.iter().enumerate() {
        worksheet.write_string_with_format(
            start_row,
            col_idx as u16,
            &col.label,
            &formats.table_header,
        )?;
    }

    let mut emitted_rows = 0u32;
    if has_rows {
        for (idx, row_data) in rows.iter().enumerate() {
            let excel_row = start_row + 1 + idx as u32;
            let row_fmt = if idx % 2 == 0 {
                &formats.row_even
            } else {
                &formats.row_odd
            };
            for (col_idx, col) in columns.iter().enumerate() {
                write_xlsx_cell(
                    worksheet,
                    excel_row,
                    col_idx as u16,
                    row_data.get(&col.key),
                    row_fmt,
                )?;
            }
            emitted_rows += 1;
        }
    } else {
        worksheet.write_string_with_format(
            start_row + 1,
            0,
            EMPTY_REPORT_MESSAGE,
            &formats.row_even,
        )?;
        emitted_rows = 1;
    }

    let last_col = columns.len().saturating_sub(1) as u16;
    worksheet.autofilter(start_row, 0, start_row + emitted_rows, last_col)?;

    // Signature block with merges.
    let sig_row = start_row + emitted_rows + 3;
    let left_end = (columns.len() / 2).max(2).saturating_sub(1) as u16;
    let right_start = ((columns.len() / 2) + 1).max(3).saturating_sub(1) as u16;
    let right_end = columns.len().max(4).saturating_sub(1) as u16;
    worksheet.set_row_height(sig_row, 80.0)?;
    worksheet.merge_range(
        sig_row,
        0,
        sig_row,
        left_end,
        "Mengetahui,\nKepala Madrasah\n\n\n________________________",
        &formats.signature,
    )?;
    worksheet.merge_range(
        sig_row,
        right_start,
        sig_row,
        right_end,
        "Kepala Tata Usaha\n\n\n\n________________________",
        &formats.signature,
    )?;

    write_metadata_sheet(&mut workbook, header, &formats)?;
    workbook.save(output_path)?;

    Ok(XlsxExportStats {
        rows_written: rows.len(),
        mode_used: XlsxMode::Standard,
        sheets: vec![
            REPORT_SHEET_NAME.to_owned(),
            METADATA_SHEET_NAME.to_owned(),
        ],
    })
}

fn write_xlsx_constant_memory<I>(
    header: &ReportHeader,
    rows: I,
    output_path: &Path,
) -> Result<XlsxExportStats, DocError>
where
    I: IntoIterator<Item = Result<Map<String, Value>, DocError>>,
{
    let mut iter = rows.into_iter();
    let first_row = match iter.next() {
        Some(res) => Some(res?),
        None => None,
    };

    let has_rows = first_row.is_some();
    let columns = if has_rows {
        resolve_xlsx_columns(header, first_row.as_ref())
    } else {
        vec![ExportColumn {
            key: "message".to_owned(),
            label: "Pesan".to_owned(),
        }]
    };

    let mut workbook = Workbook::new();
    let props = DocProperties::new()
        .set_author("SIAB2 - MAN 1 Rokan Hulu")
        .set_title(&header.title)
        .set_subject(&header.subtitle);
    workbook.set_properties(&props);

    let formats = SheetFormats::new();

    {
        let worksheet = workbook.add_worksheet_with_constant_memory()?;
        configure_report_page_and_columns(worksheet, &columns)?;

        // Strictly top-to-bottom row emission with single-row horizontal merges
        // (supported in constant_memory mode without touching flushed rows).
        worksheet.merge_range(
            0,
            1,
            0,
            7,
            &header.institution.to_uppercase(),
            &formats.title_green,
        )?;
        worksheet.merge_range(1, 1, 1, 7, &header.application_name, &formats.app_name)?;
        worksheet.merge_range(2, 1, 2, 7, &header.address_line, &formats.address_muted)?;

        worksheet.set_row_height(3, 6.0)?;
        for col in 0..8u16 {
            worksheet.write_blank(3, col, &formats.gold_rule)?;
        }

        worksheet.merge_range(4, 0, 4, 7, &header.title, &formats.doc_title)?;
        let subtitle_line = format!("{} · {}", header.subtitle, header.metadata.range.label);
        worksheet.merge_range(5, 0, 5, 7, &subtitle_line, &formats.subtitle_muted)?;

        let mut row_idx = 7u32;
        for (label, value) in metadata_rows(header) {
            worksheet.write_string_with_format(row_idx, 0, &label, &formats.meta_label)?;
            worksheet.write_string_with_format(row_idx, 1, &value, &formats.meta_value)?;
            row_idx += 1;
        }
        if let Some(warning) = header
            .metadata
            .warning
            .as_deref()
            .filter(|w| !w.is_empty())
        {
            let last_col = columns.len().max(2).saturating_sub(1) as u16;
            worksheet.merge_range(
                row_idx,
                0,
                row_idx,
                last_col,
                &format!("PERINGATAN: {warning}"),
                &formats.warning_banner,
            )?;
            row_idx += 1;
        }

        let start_row = (row_idx + 2).max(17);
        worksheet.set_freeze_panes(start_row + 1, 0)?;

        for (col_idx, col) in columns.iter().enumerate() {
            worksheet.write_string_with_format(
                start_row,
                col_idx as u16,
                &col.label,
                &formats.table_header,
            )?;
        }

        let mut rows_written = 0usize;
        let mut emitted_rows = 0u32;

        if let Some(first) = first_row {
            let mut write_one = |idx: usize, row_data: &Map<String, Value>| -> Result<(), DocError> {
                let excel_row = start_row + 1 + idx as u32;
                let row_fmt = if idx % 2 == 0 {
                    &formats.row_even
                } else {
                    &formats.row_odd
                };
                for (col_idx, col) in columns.iter().enumerate() {
                    write_xlsx_cell(
                        worksheet,
                        excel_row,
                        col_idx as u16,
                        row_data.get(&col.key),
                        row_fmt,
                    )?;
                }
                Ok(())
            };

            write_one(0, &first)?;
            rows_written += 1;
            emitted_rows += 1;

            for row_res in iter {
                let row_data = row_res?;
                write_one(rows_written, &row_data)?;
                rows_written += 1;
                emitted_rows += 1;
            }
        } else {
            worksheet.write_string_with_format(
                start_row + 1,
                0,
                EMPTY_REPORT_MESSAGE,
                &formats.row_even,
            )?;
            emitted_rows = 1;
        }

        let last_col = columns.len().saturating_sub(1) as u16;
        worksheet.autofilter(start_row, 0, start_row + emitted_rows, last_col)?;

        // Top-to-bottom signature block with single-row horizontal merges.
        // Note: Omit `set_row_height` on the terminal row in `constant_memory` mode because
        // `rust_xlsxwriter 0.84` re-emits an empty duplicate `<row r="..."/>` tag when the final
        // flushed row also has an entry in `changed_rows`, which causes ExcelJS to read empty cells.
        let sig_row = start_row + emitted_rows + 3;
        let left_end = (columns.len() / 2).max(2).saturating_sub(1) as u16;
        let right_start = ((columns.len() / 2) + 1).max(3).saturating_sub(1) as u16;
        let right_end = columns.len().max(4).saturating_sub(1) as u16;
        worksheet.merge_range(
            sig_row,
            0,
            sig_row,
            left_end,
            "Mengetahui,\nKepala Madrasah\n\n\n________________________",
            &formats.signature,
        )?;
        worksheet.merge_range(
            sig_row,
            right_start,
            sig_row,
            right_end,
            "Kepala Tata Usaha\n\n\n\n________________________",
            &formats.signature,
        )?;

        write_metadata_sheet(&mut workbook, header, &formats)?;
        workbook.save(output_path)?;

        Ok(XlsxExportStats {
            rows_written,
            mode_used: XlsxMode::ConstantMemory,
            sheets: vec![
                REPORT_SHEET_NAME.to_owned(),
                METADATA_SHEET_NAME.to_owned(),
            ],
        })
    }
}

/// Stream SIAB2 XLSX directly to `output_path` using `Standard`, `ConstantMemory`, or `Auto` mode.
pub fn export_xlsx_stream<I>(
    header: &ReportHeader,
    rows: I,
    output_path: &Path,
    mode: XlsxMode,
) -> Result<XlsxExportStats, DocError>
where
    I: IntoIterator<Item = Result<Map<String, Value>, DocError>>,
{
    match mode {
        XlsxMode::ConstantMemory => write_xlsx_constant_memory(header, rows, output_path),
        XlsxMode::Standard => {
            let mut collected = Vec::new();
            for row_res in rows {
                collected.push(row_res?);
            }
            write_xlsx_standard(header, collected, output_path)
        }
        XlsxMode::Auto => {
            // Buffer at most MAX_PRINT_DOCUMENT_ROWS + 1 rows to stay bounded in RAM.
            let mut iter = rows.into_iter();
            let mut buffered = Vec::with_capacity(MAX_PRINT_DOCUMENT_ROWS + 1);
            for _ in 0..=MAX_PRINT_DOCUMENT_ROWS {
                match iter.next() {
                    Some(res) => buffered.push(res?),
                    None => break,
                }
            }
            if buffered.len() <= MAX_PRINT_DOCUMENT_ROWS {
                write_xlsx_standard(header, buffered, output_path)
            } else {
                let chained = buffered.into_iter().map(Ok).chain(iter);
                write_xlsx_constant_memory(header, chained, output_path)
            }
        }
    }
}

/// Convenience streaming XLSX export directly from a JSONL stream.
pub fn export_xlsx_from_jsonl<R: BufRead>(
    reader: R,
    output_path: &Path,
    mode: XlsxMode,
) -> Result<XlsxExportStats, DocError> {
    let (header, rows) = parse_jsonl_stream(reader)?;
    export_xlsx_stream(&header, rows, output_path, mode)
}
