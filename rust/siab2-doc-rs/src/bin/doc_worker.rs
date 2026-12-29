#![forbid(unsafe_code)]
//! CLI and persistent NDJSON stdio worker for `siab2-doc-rs`.

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use serde::{Deserialize, Serialize};
use siab2_doc_rs::exporter::XlsxMode;
use siab2_doc_rs::telemetry::{ProcMemSnapshot, read_self_mem};
use siab2_doc_rs::{DocError, DocumentPipeline};
use std::env;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Cursor, Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

#[derive(Debug, Serialize)]
struct WorkerResponse {
    ok: bool,
    command: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    rows: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    valid_rows: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    invalid_rows: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bytes_written: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mode: Option<XlsxMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sheets: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sheet_count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    delimiter: Option<char>,
    loops: usize,
    elapsed_ms: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    mem: Option<ProcMemSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct StdioRequest {
    #[serde(alias = "cmd", alias = "command")]
    op: String,
    input: Option<String>,
    output: Option<String>,
    mode: Option<String>,
    #[serde(default)]
    measure_mem: bool,
    #[serde(default = "default_loops")]
    loops: usize,
}

fn default_loops() -> usize {
    1
}

fn parse_flag_value(args: &[String], idx: &mut usize, flag: &str) -> Result<String, DocError> {
    *idx += 1;
    args.get(*idx)
        .cloned()
        .ok_or_else(|| DocError::InvalidArgument(format!("missing value for {flag}")))
}

fn maybe_mem(enabled: bool, label: &str) -> Option<ProcMemSnapshot> {
    if enabled {
        read_self_mem(label).ok()
    } else {
        None
    }
}

fn run_export_csv(
    input: &str,
    output: &str,
    measure_mem: bool,
    loops: usize,
) -> Result<(WorkerResponse, bool), DocError> {
    let loops = loops.max(1);
    let t0 = Instant::now();
    let mut last_rows = 0usize;
    let mut last_bytes = 0u64;
    let output_is_stdout = output == "-";

    if input == "-" && loops > 1 {
        let mut stdin_buf = Vec::new();
        io::stdin().read_to_end(&mut stdin_buf)?;
        for _ in 0..loops {
            let reader = Cursor::new(stdin_buf.as_slice());
            let stats = if output_is_stdout {
                let stdout = io::stdout();
                DocumentPipeline::export_csv_jsonl(reader, stdout.lock())?
            } else {
                let file = File::create(output)?;
                DocumentPipeline::export_csv_jsonl(reader, file)?
            };
            last_rows = stats.rows_written;
            last_bytes = stats.bytes_written;
        }
    } else {
        for _ in 0..loops {
            let stats = if input == "-" {
                let stdin = io::stdin();
                let reader = BufReader::with_capacity(64 * 1024, stdin.lock());
                if output_is_stdout {
                    let stdout = io::stdout();
                    DocumentPipeline::export_csv_jsonl(reader, stdout.lock())?
                } else {
                    let file = File::create(output)?;
                    DocumentPipeline::export_csv_jsonl(reader, file)?
                }
            } else {
                let reader = BufReader::with_capacity(64 * 1024, File::open(input)?);
                if output_is_stdout {
                    let stdout = io::stdout();
                    DocumentPipeline::export_csv_jsonl(reader, stdout.lock())?
                } else {
                    let file = File::create(output)?;
                    DocumentPipeline::export_csv_jsonl(reader, file)?
                }
            };
            last_rows = stats.rows_written;
            last_bytes = stats.bytes_written;
        }
    }

    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let resp = WorkerResponse {
        ok: true,
        command: "export-csv".to_owned(),
        rows: Some(last_rows),
        valid_rows: None,
        invalid_rows: None,
        bytes_written: Some(last_bytes),
        mode: None,
        sheets: None,
        sheet_count: None,
        delimiter: None,
        loops,
        elapsed_ms: (elapsed_ms * 1000.0).round() / 1000.0,
        mem: maybe_mem(measure_mem, "export-csv"),
        error: None,
    };
    Ok((resp, output_is_stdout))
}

fn run_export_xlsx(
    input: &str,
    output: &str,
    mode: XlsxMode,
    measure_mem: bool,
    loops: usize,
) -> Result<WorkerResponse, DocError> {
    let loops = loops.max(1);
    let out_path = Path::new(output);
    let t0 = Instant::now();
    let mut last_rows = 0usize;
    let mut last_mode = mode;
    let mut last_sheets = Vec::new();

    if input == "-" && loops > 1 {
        let mut stdin_buf = Vec::new();
        io::stdin().read_to_end(&mut stdin_buf)?;
        for _ in 0..loops {
            let reader = Cursor::new(stdin_buf.as_slice());
            let stats = DocumentPipeline::export_xlsx_jsonl(reader, out_path, mode)?;
            last_rows = stats.rows_written;
            last_mode = stats.mode_used;
            last_sheets = stats.sheets;
        }
    } else {
        for _ in 0..loops {
            let stats = if input == "-" {
                let stdin = io::stdin();
                let reader = BufReader::with_capacity(64 * 1024, stdin.lock());
                DocumentPipeline::export_xlsx_jsonl(reader, out_path, mode)?
            } else {
                let reader = BufReader::with_capacity(64 * 1024, File::open(input)?);
                DocumentPipeline::export_xlsx_jsonl(reader, out_path, mode)?
            };
            last_rows = stats.rows_written;
            last_mode = stats.mode_used;
            last_sheets = stats.sheets;
        }
    }

    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let bytes_written = std::fs::metadata(out_path).ok().map(|m| m.len());
    Ok(WorkerResponse {
        ok: true,
        command: "export-xlsx".to_owned(),
        rows: Some(last_rows),
        valid_rows: None,
        invalid_rows: None,
        bytes_written,
        mode: Some(last_mode),
        sheets: Some(last_sheets),
        sheet_count: Some(2),
        delimiter: None,
        loops,
        elapsed_ms: (elapsed_ms * 1000.0).round() / 1000.0,
        mem: maybe_mem(measure_mem, "export-xlsx"),
        error: None,
    })
}

fn run_import_csv(
    input: &str,
    measure_mem: bool,
    loops: usize,
) -> Result<WorkerResponse, DocError> {
    let loops = loops.max(1);
    let t0 = Instant::now();
    let mut last_summary = None;

    if input == "-" && loops > 1 {
        let mut stdin_buf = Vec::new();
        io::stdin().read_to_end(&mut stdin_buf)?;
        for _ in 0..loops {
            let reader = Cursor::new(stdin_buf.as_slice());
            last_summary = Some(DocumentPipeline::import_csv(reader)?);
        }
    } else {
        for _ in 0..loops {
            let summary = if input == "-" {
                let stdin = io::stdin();
                let reader = BufReader::with_capacity(64 * 1024, stdin.lock());
                DocumentPipeline::import_csv(reader)?
            } else {
                let reader = BufReader::with_capacity(64 * 1024, File::open(input)?);
                DocumentPipeline::import_csv(reader)?
            };
            last_summary = Some(summary);
        }
    }

    let summary = last_summary.expect("loops >= 1");
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    Ok(WorkerResponse {
        ok: true,
        command: "import-csv".to_owned(),
        rows: Some(summary.total_rows),
        valid_rows: Some(summary.valid_rows),
        invalid_rows: Some(summary.invalid_rows),
        bytes_written: None,
        mode: None,
        sheets: None,
        sheet_count: Some(summary.sheet_count),
        delimiter: summary.delimiter,
        loops,
        elapsed_ms: (elapsed_ms * 1000.0).round() / 1000.0,
        mem: maybe_mem(measure_mem, "import-csv"),
        error: None,
    })
}

fn run_import_xlsx(
    input: &str,
    measure_mem: bool,
    loops: usize,
) -> Result<WorkerResponse, DocError> {
    let loops = loops.max(1);
    let path = Path::new(input);
    let t0 = Instant::now();
    let mut last_summary = None;
    for _ in 0..loops {
        last_summary = Some(DocumentPipeline::import_xlsx(path)?);
    }
    let summary = last_summary.expect("loops >= 1");
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    Ok(WorkerResponse {
        ok: true,
        command: "import-xlsx".to_owned(),
        rows: Some(summary.total_rows),
        valid_rows: Some(summary.valid_rows),
        invalid_rows: Some(summary.invalid_rows),
        bytes_written: None,
        mode: None,
        sheets: None,
        sheet_count: Some(summary.sheet_count),
        delimiter: None,
        loops,
        elapsed_ms: (elapsed_ms * 1000.0).round() / 1000.0,
        mem: maybe_mem(measure_mem, "import-xlsx"),
        error: None,
    })
}

fn run_serve_stdio() -> Result<(), DocError> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let mut line = String::new();
    let mut reader = BufReader::new(stdin.lock());

    loop {
        line.clear();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let resp = match serde_json::from_str::<StdioRequest>(trimmed) {
            Ok(req) => match req.op.as_str() {
                "ping" => WorkerResponse {
                    ok: true,
                    command: "ping".to_owned(),
                    rows: None,
                    valid_rows: None,
                    invalid_rows: None,
                    bytes_written: None,
                    mode: None,
                    sheets: None,
                    sheet_count: None,
                    delimiter: None,
                    loops: 1,
                    elapsed_ms: 0.0,
                    mem: maybe_mem(req.measure_mem, "ping"),
                    error: None,
                },
                "shutdown" | "exit" | "quit" => {
                    let bye = WorkerResponse {
                        ok: true,
                        command: "shutdown".to_owned(),
                        rows: None,
                        valid_rows: None,
                        invalid_rows: None,
                        bytes_written: None,
                        mode: None,
                        sheets: None,
                        sheet_count: None,
                        delimiter: None,
                        loops: 1,
                        elapsed_ms: 0.0,
                        mem: maybe_mem(req.measure_mem, "shutdown"),
                        error: None,
                    };
                    serde_json::to_writer(&mut out, &bye)?;
                    out.write_all(b"\n")?;
                    out.flush()?;
                    break;
                }
                "export-csv" => {
                    let res = (|| -> Result<WorkerResponse, DocError> {
                        let input = req.input.as_deref().ok_or_else(|| {
                            DocError::InvalidArgument("missing 'input' field".to_owned())
                        })?;
                        let output = req.output.as_deref().ok_or_else(|| {
                            DocError::InvalidArgument("missing 'output' field".to_owned())
                        })?;
                        if input == "-" || output == "-" {
                            return Err(DocError::InvalidArgument(
                                "serve-stdio requires file paths for input/output".to_owned(),
                            ));
                        }
                        let (r, _) = run_export_csv(input, output, req.measure_mem, req.loops)?;
                        Ok(r)
                    })();
                    match res {
                        Ok(r) => r,
                        Err(err) => error_response("export-csv", err),
                    }
                }
                "export-xlsx" => {
                    let res = (|| -> Result<WorkerResponse, DocError> {
                        let input = req.input.as_deref().ok_or_else(|| {
                            DocError::InvalidArgument("missing 'input' field".to_owned())
                        })?;
                        let output = req.output.as_deref().ok_or_else(|| {
                            DocError::InvalidArgument("missing 'output' field".to_owned())
                        })?;
                        if input == "-" || output == "-" {
                            return Err(DocError::InvalidArgument(
                                "serve-stdio requires file paths for input/output".to_owned(),
                            ));
                        }
                        let mode = match req.mode.as_deref() {
                            Some(raw) => XlsxMode::parse(raw)?,
                            None => XlsxMode::Auto,
                        };
                        run_export_xlsx(input, output, mode, req.measure_mem, req.loops)
                    })();
                    match res {
                        Ok(r) => r,
                        Err(err) => error_response("export-xlsx", err),
                    }
                }
                "import-csv" => {
                    let res = (|| -> Result<WorkerResponse, DocError> {
                        let input = req.input.as_deref().ok_or_else(|| {
                            DocError::InvalidArgument("missing 'input' field".to_owned())
                        })?;
                        if input == "-" {
                            return Err(DocError::InvalidArgument(
                                "serve-stdio requires a file path for input".to_owned(),
                            ));
                        }
                        run_import_csv(input, req.measure_mem, req.loops)
                    })();
                    match res {
                        Ok(r) => r,
                        Err(err) => error_response("import-csv", err),
                    }
                }
                "import-xlsx" => {
                    let res = (|| -> Result<WorkerResponse, DocError> {
                        let input = req.input.as_deref().ok_or_else(|| {
                            DocError::InvalidArgument("missing 'input' field".to_owned())
                        })?;
                        run_import_xlsx(input, req.measure_mem, req.loops)
                    })();
                    match res {
                        Ok(r) => r,
                        Err(err) => error_response("import-xlsx", err),
                    }
                }
                other => error_response(
                    other,
                    DocError::InvalidArgument(format!("unknown serve-stdio op '{other}'")),
                ),
            },
            Err(err) => error_response("parse", DocError::Json(err)),
        };

        serde_json::to_writer(&mut out, &resp)?;
        out.write_all(b"\n")?;
        out.flush()?;
    }

    Ok(())
}

fn error_response(cmd: &str, err: DocError) -> WorkerResponse {
    WorkerResponse {
        ok: false,
        command: cmd.to_owned(),
        rows: None,
        valid_rows: None,
        invalid_rows: None,
        bytes_written: None,
        mode: None,
        sheets: None,
        sheet_count: None,
        delimiter: None,
        loops: 0,
        elapsed_ms: 0.0,
        mem: None,
        error: Some(err.to_string()),
    }
}

fn run_cli() -> Result<(), DocError> {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        return Err(DocError::InvalidArgument(
            "usage: doc_worker <export-csv|export-xlsx|import-csv|import-xlsx|serve-stdio> [flags]"
                .to_owned(),
        ));
    };

    if cmd == "serve-stdio" {
        return run_serve_stdio();
    }

    let mut input: Option<String> = None;
    let mut output: Option<String> = None;
    let mut mode = XlsxMode::Auto;
    let mut measure_mem = false;
    let mut loops = 1usize;

    let mut idx = 1usize;
    while idx < args.len() {
        match args[idx].as_str() {
            "--input" | "-i" => input = Some(parse_flag_value(&args, &mut idx, "--input")?),
            "--output" | "-o" => output = Some(parse_flag_value(&args, &mut idx, "--output")?),
            "--mode" => {
                let raw = parse_flag_value(&args, &mut idx, "--mode")?;
                mode = XlsxMode::parse(&raw)?;
            }
            "--measure-mem" => measure_mem = true,
            "--loop" | "--loops" => {
                let raw = parse_flag_value(&args, &mut idx, "--loop")?;
                loops = raw.parse::<usize>().map_err(|_| {
                    DocError::InvalidArgument(format!("invalid --loop integer '{raw}'"))
                })?;
            }
            other => {
                return Err(DocError::InvalidArgument(format!(
                    "unrecognized argument '{other}'"
                )));
            }
        }
        idx += 1;
    }

    match cmd {
        "export-csv" => {
            let input = input.ok_or_else(|| {
                DocError::InvalidArgument("export-csv requires --input <jsonl|->".to_owned())
            })?;
            let output = output.ok_or_else(|| {
                DocError::InvalidArgument("export-csv requires --output <csv|->".to_owned())
            })?;
            let (resp, wrote_to_stdout) = run_export_csv(&input, &output, measure_mem, loops)?;
            let json = serde_json::to_string(&resp)?;
            if wrote_to_stdout {
                eprintln!("{json}");
            } else {
                println!("{json}");
            }
        }
        "export-xlsx" => {
            let input = input.ok_or_else(|| {
                DocError::InvalidArgument("export-xlsx requires --input <jsonl|->".to_owned())
            })?;
            let output = output.ok_or_else(|| {
                DocError::InvalidArgument("export-xlsx requires --output <xlsx>".to_owned())
            })?;
            let resp = run_export_xlsx(&input, &output, mode, measure_mem, loops)?;
            println!("{}", serde_json::to_string(&resp)?);
        }
        "import-csv" => {
            let input = input.ok_or_else(|| {
                DocError::InvalidArgument("import-csv requires --input <csv|->".to_owned())
            })?;
            let resp = run_import_csv(&input, measure_mem, loops)?;
            println!("{}", serde_json::to_string(&resp)?);
        }
        "import-xlsx" => {
            let input = input.ok_or_else(|| {
                DocError::InvalidArgument("import-xlsx requires --input <xlsx>".to_owned())
            })?;
            let resp = run_import_xlsx(&input, measure_mem, loops)?;
            println!("{}", serde_json::to_string(&resp)?);
        }
        other => {
            return Err(DocError::InvalidArgument(format!(
                "unknown subcommand '{other}'"
            )));
        }
    }

    Ok(())
}

fn main() -> ExitCode {
    match run_cli() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}
