#![forbid(unsafe_code)]
//! Streaming CSV/XLSX document pipeline for SIAB2 (`DocumentPipeline` Wave 1 Deep Module).

pub mod exporter;
pub mod importer;
pub mod sanitize;
pub mod telemetry;

use exporter::{CsvExportStats, XlsxExportStats, XlsxMode};
use importer::{ImportSummary, csv_record_is_valid};
use std::io::{BufRead, Write};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DocError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("CSV parse error: {0}")]
    Csv(#[from] csv::Error),
    #[error("XLSX write error: {0}")]
    XlsxWrite(#[from] rust_xlsxwriter::XlsxError),
    #[error("XLSX read error: {0}")]
    XlsxRead(#[from] calamine::Error),
    #[error("invalid format: {0}")]
    InvalidFormat(String),
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
}

/// Primary Wave 1 deep-module facade uniting streaming CSV/XLSX export and import.
#[derive(Debug, Default, Clone, Copy)]
pub struct DocumentPipeline;

impl DocumentPipeline {
    pub fn export_csv_jsonl<R: BufRead, W: Write>(
        reader: R,
        writer: W,
    ) -> Result<CsvExportStats, DocError> {
        exporter::export_csv_from_jsonl(reader, writer)
    }

    pub fn export_xlsx_jsonl<R: BufRead>(
        reader: R,
        output_path: &Path,
        mode: XlsxMode,
    ) -> Result<XlsxExportStats, DocError> {
        exporter::export_xlsx_from_jsonl(reader, output_path, mode)
    }

    pub fn import_csv<R: BufRead>(reader: R) -> Result<ImportSummary, DocError> {
        importer::import_csv_streaming(reader, csv_record_is_valid)
    }

    pub fn import_xlsx(path: &Path) -> Result<ImportSummary, DocError> {
        importer::import_xlsx_streaming(path, |_sheet, _headers, _values| true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exporter::{
        DateRange, EMPTY_REPORT_MESSAGE, ExportColumn, METADATA_SHEET_NAME, OrderedEntries,
        REPORT_SHEET_NAME, ReportDocumentMetadata, ReportHeader, XlsxMode, export_csv_stream,
        export_xlsx_stream,
    };
    use crate::importer::{import_csv_collect, import_xlsx_collect};
    use calamine::{Reader, open_workbook_auto};
    use serde_json::{Map, Value, json};
    use std::fs::File;
    use std::io::{BufReader, Cursor};
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn sample_header() -> ReportHeader {
        ReportHeader {
            title: "Rekap Kehadiran Lengkap Siswa".to_owned(),
            subtitle: "Laporan Resmi Presensi Digital".to_owned(),
            institution: "MAN 1 Rokan Hulu".to_owned(),
            application_name: "SIAB2 - Sistem Informasi Akademik & Presensi".to_owned(),
            address_line: "Jl. Tuanku Tambusai, Pasir Pengaraian, Rokan Hulu, Riau".to_owned(),
            metadata: ReportDocumentMetadata {
                generated_at: "2026-10-15T07:30:00.000Z".to_owned(),
                generated_by: "admin.kurikulum@man1rohul.sch.id".to_owned(),
                report_type: "student_daily_complete_attendance".to_owned(),
                format: "xlsx".to_owned(),
                filters: OrderedEntries(vec![
                    ("school_class".to_owned(), json!("ALL")),
                    ("status".to_owned(), json!("ALL")),
                ]),
                warning: Some("Data percobaan audit".to_owned()),
                counts: OrderedEntries(vec![
                    ("rows".to_owned(), json!(3)),
                    ("classes".to_owned(), json!(2)),
                ]),
                range: DateRange {
                    from: "2026-10-01".to_owned(),
                    to: "2026-10-15".to_owned(),
                    label: "01 Okt 2026 - 15 Okt 2026".to_owned(),
                },
            },
            columns: vec![
                ExportColumn {
                    key: "student_id".to_owned(),
                    label: "ID Siswa".to_owned(),
                },
                ExportColumn {
                    key: "full_name".to_owned(),
                    label: "Nama Lengkap".to_owned(),
                },
                ExportColumn {
                    key: "hadir".to_owned(),
                    label: "Hadir".to_owned(),
                },
                ExportColumn {
                    key: "note".to_owned(),
                    label: "Keterangan".to_owned(),
                },
            ],
        }
    }

    fn sample_rows() -> Vec<Map<String, Value>> {
        vec![
            serde_json::from_value(json!({
                "student_id": "STD-001",
                "full_name": "=CMD() Kartika",
                "hadir": 13,
                "note": "+1+1"
            }))
            .unwrap(),
            serde_json::from_value(json!({
                "student_id": "STD-002",
                "full_name": "Siti, \"Aisyah\" Rahma",
                "hadir": 14,
                "note": "-1-1"
            }))
            .unwrap(),
            serde_json::from_value(json!({
                "student_id": "STD-003",
                "full_name": "\t=HYPERLINK(\"http://evil.invalid\")",
                "hadir": 15,
                "note": "@SUM(A1:A5)"
            }))
            .unwrap(),
        ]
    }

    fn temp_xlsx_path(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "siab2_doc_rs_{tag}_{}_{nanos}.xlsx",
            std::process::id()
        ))
    }

    #[test]
    fn csv_export_has_bom_sep_metadata_crlf_and_formula_sanitization() {
        let header = sample_header();
        let rows = sample_rows();
        let mut buf = Vec::new();
        let stats = export_csv_stream(&header, rows.into_iter().map(Ok), &mut buf).unwrap();

        assert_eq!(stats.rows_written, 3);
        assert_eq!(stats.bytes_written as usize, buf.len());
        assert!(buf.starts_with(&[0xEF, 0xBB, 0xBF]), "missing UTF-8 BOM");

        let text = std::str::from_utf8(&buf[3..]).unwrap();
        assert!(text.starts_with("sep=,\r\n# Metadata Laporan Resmi SIAB2,\r\n"));
        assert!(text.contains("# Filter - Kelas,ALL\r\n"));
        assert!(text.contains("\r\nevidence_label,student_id,full_name,hadir,note\r\n"));
        assert!(text.contains("normal,STD-001,'=CMD() Kartika,13,'+1+1\r\n"));
        assert!(text.contains("normal,STD-002,\"Siti, \"\"Aisyah\"\" Rahma\",14,'-1-1\r\n"));
        assert!(
            text.contains("normal,STD-003,\"'\t=HYPERLINK(\"\"http://evil.invalid\"\")\",15,'@SUM(A1:A5)\r\n")
        );
    }

    #[test]
    fn csv_export_empty_rows_emits_empty_report_message() {
        let header = sample_header();
        let mut buf = Vec::new();
        let stats = export_csv_stream(&header, std::iter::empty(), &mut buf).unwrap();
        assert_eq!(stats.rows_written, 0);
        let text = std::str::from_utf8(&buf[3..]).unwrap();
        assert!(text.contains("evidence_label,message\r\n"));
        assert!(text.contains(&format!("normal,{EMPTY_REPORT_MESSAGE}\r\n")));
    }

    #[test]
    fn csv_import_handles_bom_sep_comma_and_semicolon_roundtrip() {
        let comma_csv = "\u{FEFF}sep=,\r\nusername,fullName,note\r\nedge_cmd,=CMD(),\"Siti, \"\"Aisyah\"\"\"\r\n";
        let (summary, rows) = import_csv_collect(Cursor::new(comma_csv.as_bytes())).unwrap();
        assert_eq!(summary.delimiter, Some(','));
        assert_eq!(summary.total_rows, 1);
        assert_eq!(summary.valid_rows, 1);
        assert_eq!(summary.invalid_rows, 0);
        assert_eq!(rows[0]["username"], "edge_cmd");
        assert_eq!(rows[0]["fullName"], "=CMD()");
        assert_eq!(rows[0]["note"], "Siti, \"Aisyah\"");

        let semi_csv = "\u{FEFF}sep=;\r\nusername;fullName;kelas\r\nsiswa1;Budi;X-A\r\nsiswa2;Ani;X-B\r\n";
        let (semi_summary, semi_rows) =
            import_csv_collect(Cursor::new(semi_csv.as_bytes())).unwrap();
        assert_eq!(semi_summary.delimiter, Some(';'));
        assert_eq!(semi_summary.valid_rows, 2);
        assert_eq!(semi_rows[1]["kelas"], "X-B");
    }

    #[test]
    fn xlsx_standard_and_constant_memory_roundtrip_via_calamine() {
        let header = sample_header();

        for (mode, tag) in [
            (XlsxMode::Standard, "standard"),
            (XlsxMode::ConstantMemory, "constmem"),
        ] {
            let path = temp_xlsx_path(tag);
            let stats =
                export_xlsx_stream(&header, sample_rows().into_iter().map(Ok), &path, mode).unwrap();
            assert_eq!(stats.rows_written, 3);
            assert_eq!(stats.mode_used, mode);
            assert_eq!(
                stats.sheets,
                vec![
                    REPORT_SHEET_NAME.to_owned(),
                    METADATA_SHEET_NAME.to_owned()
                ]
            );

            // Verify raw sheets and sanitized cell values via calamine
            let mut wb = open_workbook_auto(&path).unwrap();
            assert_eq!(wb.sheet_names(), &[REPORT_SHEET_NAME, METADATA_SHEET_NAME]);

            let report_range = wb.worksheet_range(REPORT_SHEET_NAME).unwrap();
            let mut found_sanitized_cmd = false;
            let mut found_sanitized_at = false;
            for row in report_range.rows() {
                for cell in row {
                    let s = cell.to_string();
                    if s == "'=CMD() Kartika" {
                        found_sanitized_cmd = true;
                    }
                    if s == "'@SUM(A1:A5)" {
                        found_sanitized_at = true;
                    }
                }
            }
            assert!(found_sanitized_cmd, "missing sanitized =CMD() in {tag}");
            assert!(found_sanitized_at, "missing sanitized @SUM in {tag}");

            let meta_range = wb.worksheet_range(METADATA_SHEET_NAME).unwrap();
            assert_eq!(meta_range.get_value((0, 0)).unwrap().to_string(), "Field");
            assert_eq!(meta_range.get_value((0, 1)).unwrap().to_string(), "Nilai");
            assert_eq!(
                meta_range.get_value((1, 0)).unwrap().to_string(),
                "Nama dokumen"
            );

            // Verify import_xlsx_collect reads __sheetName and metadata rows cleanly
            let (imp_summary, imp_rows) = import_xlsx_collect(&path).unwrap();
            assert_eq!(imp_summary.sheet_count, 2);
            assert!(!imp_rows.is_empty());
            assert!(
                imp_rows
                    .iter()
                    .any(|r| r.get("__sheetName").map(String::as_str) == Some(METADATA_SHEET_NAME))
            );

            let _ = std::fs::remove_file(&path);
        }
    }

    #[test]
    fn fixture_500_jsonl_exports_to_csv_and_xlsx_auto() {
        let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/siab2/report_rows_500.jsonl");
        if !fixture_path.exists() {
            return;
        }

        // CSV streaming export
        let reader = BufReader::new(File::open(&fixture_path).unwrap());
        let mut csv_out = Vec::new();
        let csv_stats = DocumentPipeline::export_csv_jsonl(reader, &mut csv_out).unwrap();
        assert_eq!(csv_stats.rows_written, 500);
        let csv_str = std::str::from_utf8(&csv_out[3..]).unwrap();
        assert!(csv_str.contains("'=CMD() Kartika"));
        assert!(csv_str.contains("evidence_label,student_id,username,full_name"));

        // XLSX Auto mode (500 <= 1000 => Standard)
        let xlsx_path = temp_xlsx_path("fixture500");
        let reader = BufReader::new(File::open(&fixture_path).unwrap());
        let xlsx_stats =
            DocumentPipeline::export_xlsx_jsonl(reader, &xlsx_path, XlsxMode::Auto).unwrap();
        assert_eq!(xlsx_stats.rows_written, 500);
        assert_eq!(xlsx_stats.mode_used, XlsxMode::Standard);
        let _ = std::fs::remove_file(&xlsx_path);
    }

    #[test]
    fn xlsx_auto_switches_to_constant_memory_above_1000_rows() {
        let header = sample_header();
        let total = 1005usize;
        let rows_iter = (0..total).map(|idx| {
            let row: Map<String, Value> = serde_json::from_value(json!({
                "student_id": format!("STD-{idx:05}"),
                "full_name": if idx == 0 { "=CMD() First" } else { "Siswa Normal" },
                "hadir": 14,
                "note": format!("Row {idx}")
            }))
            .unwrap();
            Ok(row)
        });

        let path = temp_xlsx_path("auto1005");
        let stats = export_xlsx_stream(&header, rows_iter, &path, XlsxMode::Auto).unwrap();
        assert_eq!(stats.rows_written, total);
        assert_eq!(stats.mode_used, XlsxMode::ConstantMemory);

        let mut wb = open_workbook_auto(&path).unwrap();
        assert_eq!(wb.sheet_names(), &[REPORT_SHEET_NAME, METADATA_SHEET_NAME]);
        let range = wb.worksheet_range(REPORT_SHEET_NAME).unwrap();
        let has_first = range
            .rows()
            .any(|r| r.iter().any(|c| *c == "'=CMD() First"));
        let has_last = range
            .rows()
            .any(|r| r.iter().any(|c| *c == "Row 1004"));
        assert!(has_first, "missing sanitized first row in constant_memory");
        assert!(has_last, "missing last row 1004 in constant_memory");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn csv_matches_golden_500_byte_for_byte_and_formats_integral_floats_like_js() {
        // Integral floats (80.0, 100.0) must serialize without trailing ".0", and "\r=2+2"
        // must be prefixed with "'" without extra CSV quotes (matching SIAB2 escapeCsvValue).
        let header = sample_header();
        let row: Map<String, Value> = serde_json::from_value(json!({
            "student_id": "STD-006",
            "full_name": "Budi Santoso 6",
            "hadir": 80.0,
            "note": "\r=2+2"
        }))
        .unwrap();
        let mut buf = Vec::new();
        export_csv_stream(&header, [Ok(row)], &mut buf).unwrap();
        let text = std::str::from_utf8(&buf[3..]).unwrap();
        assert!(
            text.contains("normal,STD-006,Budi Santoso 6,80,'\r=2+2\r\n"),
            "unexpected CSV row: {text}"
        );

        let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/siab2/report_rows_500.jsonl");
        let golden_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../results/golden_siab2_500.csv");
        if fixture_path.exists() && golden_path.exists() {
            let reader = BufReader::new(File::open(&fixture_path).unwrap());
            let mut rust_csv = Vec::new();
            DocumentPipeline::export_csv_jsonl(reader, &mut rust_csv).unwrap();
            let golden_csv = std::fs::read(&golden_path).unwrap();
            assert_eq!(
                rust_csv, golden_csv,
                "Rust CSV 500 output must be 100% byte-identical to golden_siab2_500.csv"
            );
        }
    }

    #[test]
    fn import_csv_50k_fixture_matches_node_edge_cases_and_row_count() {
        let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/siab2/import_users_50k.csv");
        if !fixture_path.exists() {
            return;
        }
        let reader = BufReader::new(File::open(&fixture_path).unwrap());
        let (summary, rows) = import_csv_collect(reader).unwrap();
        assert_eq!(summary.delimiter, Some(','));
        assert_eq!(summary.total_rows, 50_000);
        assert_eq!(summary.valid_rows, 50_000);
        assert_eq!(summary.invalid_rows, 0);
        assert_eq!(
            summary.headers,
            vec![
                "username", "fullName", "role", "nis", "nisn", "nkd", "kelas", "jabatan", "email",
                "phone"
            ]
        );
        assert_eq!(rows[0]["username"], "edge_cmd");
        assert_eq!(rows[0]["fullName"], "=CMD()");
        assert_eq!(rows[1]["username"], "edge_plus");
        assert_eq!(rows[1]["fullName"], "+1+1");
        assert_eq!(rows[2]["username"], "edge_minus");
        assert_eq!(rows[2]["fullName"], "-1-1");
        assert_eq!(rows[3]["username"], "edge_at");
        assert_eq!(rows[3]["fullName"], "@SUM(A1:A10)");
        assert_eq!(rows[4]["username"], "edge_tab");
        assert_eq!(rows[4]["fullName"], "=HYPERLINK(\"http://evil.invalid\")");
        assert_eq!(rows[5]["username"], "edge_space_eq");
        assert_eq!(rows[5]["fullName"], "=1+2");
        assert_eq!(rows[6]["username"], "edge_quotes");
        assert_eq!(rows[6]["fullName"], "Siti, \"Aisyah\" Rahma");
        assert_eq!(rows[7]["username"], "edge_utf8");
        assert_eq!(rows[7]["fullName"], "Siswa Ándini Putri");
    }
}
