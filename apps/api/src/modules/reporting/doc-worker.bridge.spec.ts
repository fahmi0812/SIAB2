import ExcelJS from 'exceljs';
import {
  renderCsvViaRust,
  renderXlsxViaRust,
  resolveDocWorkerBinary,
  shouldUseRustXlsx
} from './doc-worker.bridge';
import {
  EMPTY_REPORT_MESSAGE,
  MAX_PRINT_DOCUMENT_ROWS,
  renderReportDocument,
  type ReportDocumentModel
} from './report-document-exporter';

function buildSampleModel(rowCount = 5): ReportDocumentModel {
  const rows: Array<Record<string, unknown>> = [];
  for (let i = 0; i < rowCount; i += 1) {
    rows.push({
      student_id: `STD-${String(i + 1).padStart(4, '0')}`,
      full_name: i === 0 ? '=CMD() Kartika' : i === 1 ? 'Siti, "Aisyah" Rahma' : `Siswa Uji ${i + 1}`,
      hadir: i === 0 ? 80.0 : 14,
      note: i === 0 ? '+1+1' : i === 1 ? '-1-1' : i === 2 ? '@SUM(A1:A5)' : i === 3 ? '\t=HYPERLINK("http://evil.invalid")' : `Baris ${i + 1}`
    });
  }

  return {
    title: 'Rekap Kehadiran Lengkap Siswa',
    subtitle: 'Dokumen resmi rekapitulasi presensi SIAB2',
    institution: 'MAN 1 Rokan Hulu',
    applicationName: 'SIAB2 - Sistem Informasi Akademik Berkarakter',
    addressLine: 'Jl. Tuanku Tambusai, Pasir Pengaraian, Rokan Hulu, Riau',
    metadata: {
      generatedAt: '2026-10-15T07:30:00.000Z',
      generatedBy: 'ADMIN_TU',
      reportType: 'student_daily_complete_attendance',
      format: 'csv',
      filters: { school_class: 'ALL', status: 'ALL' },
      warning: 'Data pengujian bridge Rust',
      counts: { rows: rowCount, classes: 2 },
      range: {
        from: '2026-10-01T00:00:00.000Z',
        to: '2026-10-15T23:59:59.999Z',
        label: '2026-10-01 sampai 2026-10-15'
      }
    },
    columns: [
      { key: 'student_id', label: 'ID Siswa' },
      { key: 'full_name', label: 'Nama Lengkap' },
      { key: 'hadir', label: 'Hadir' },
      { key: 'note', label: 'Keterangan' }
    ],
    rows
  };
}

function findHeaderRow(worksheet: ExcelJS.Worksheet, expectedLabel: string): number {
  for (let rowNumber = 1; rowNumber <= worksheet.rowCount; rowNumber += 1) {
    const row = worksheet.getRow(rowNumber);
    let found = false;
    row.eachCell((cell) => {
      if (cell.value === expectedLabel) found = true;
    });
    if (found) return rowNumber;
  }
  throw new Error(`Expected header row containing ${expectedLabel}`);
}

describe('doc-worker Rust bridge', () => {
  const originalEnv = { ...process.env };

  afterEach(() => {
    process.env = { ...originalEnv };
  });

  it('resolves the local doc_worker executable binary', () => {
    delete process.env.SIAB2_DOC_WORKER_BIN;
    const binary = resolveDocWorkerBinary();
    expect(binary).toBeTruthy();
  });

  it('produces CSV via Rust that is byte-for-byte identical to the JS fallback', async () => {
    const model = buildSampleModel(12);
    const rustCsv = await renderCsvViaRust(model);
    expect(rustCsv).not.toBeNull();

    process.env.SIAB2_DOC_RUST_ENABLED = 'false';
    const fallback = await renderReportDocument(model, 'csv');

    expect(rustCsv!.equals(fallback.buffer)).toBe(true);
  });

  it('produces byte-identical CSV for empty reports as well', async () => {
    const model = buildSampleModel(0);
    const rustCsv = await renderCsvViaRust(model);
    expect(rustCsv).not.toBeNull();

    process.env.SIAB2_DOC_RUST_ENABLED = 'false';
    const fallback = await renderReportDocument(model, 'csv');

    expect(rustCsv!.equals(fallback.buffer)).toBe(true);
    expect(rustCsv!.toString('utf8')).toContain(EMPTY_REPORT_MESSAGE);
  });

  it('renders XLSX in constant-memory mode above 1000 rows with 2 official sheets and 0 cell diff', async () => {
    const totalRows = 1250;
    expect(totalRows).toBeGreaterThan(MAX_PRINT_DOCUMENT_ROWS);
    expect(shouldUseRustXlsx(totalRows)).toBe(true);
    expect(shouldUseRustXlsx(MAX_PRINT_DOCUMENT_ROWS)).toBe(false);

    const model = buildSampleModel(totalRows);
    model.metadata.format = 'xlsx';

    const rendered = await renderReportDocument(model, 'xlsx');
    expect(rendered.contentType).toBe('application/vnd.openxmlformats-officedocument.spreadsheetml.sheet');
    expect(rendered.extension).toBe('xlsx');

    const workbook = new ExcelJS.Workbook();
    await workbook.xlsx.load(rendered.buffer as unknown as Parameters<typeof workbook.xlsx.load>[0]);

    expect(workbook.worksheets.map((sheet) => sheet.name)).toEqual(['Laporan Resmi', 'Metadata']);

    const mainSheet = workbook.getWorksheet('Laporan Resmi')!;
    const metadataSheet = workbook.getWorksheet('Metadata')!;

    expect(String(mainSheet.getCell('B1').value)).toBe('MAN 1 ROKAN HULU');
    expect(String(mainSheet.getCell('A5').value)).toBe('Rekap Kehadiran Lengkap Siswa');

    const headerRow = findHeaderRow(mainSheet, 'ID Siswa');
    // Verify sanitized edge rows and terminal row 1250
    expect(mainSheet.getCell(`A${headerRow + 1}`).value).toBe('STD-0001');
    expect(mainSheet.getCell(`B${headerRow + 1}`).value).toBe("'=CMD() Kartika");
    expect(mainSheet.getCell(`C${headerRow + 1}`).value).toBe(80);
    expect(mainSheet.getCell(`D${headerRow + 1}`).value).toBe("'+1+1");

    expect(mainSheet.getCell(`A${headerRow + 2}`).value).toBe('STD-0002');
    expect(mainSheet.getCell(`B${headerRow + 2}`).value).toBe('Siti, "Aisyah" Rahma');
    expect(mainSheet.getCell(`D${headerRow + 2}`).value).toBe("'-1-1");

    expect(mainSheet.getCell(`D${headerRow + 3}`).value).toBe("'@SUM(A1:A5)");
    expect(mainSheet.getCell(`D${headerRow + 4}`).value).toBe('\'\t=HYPERLINK("http://evil.invalid")');

    const lastDataRow = headerRow + totalRows;
    expect(mainSheet.getCell(`A${lastDataRow}`).value).toBe('STD-1250');
    expect(mainSheet.getCell(`B${lastDataRow}`).value).toBe('Siswa Uji 1250');
    expect(mainSheet.getCell(`C${lastDataRow}`).value).toBe(14);
    expect(mainSheet.getCell(`D${lastDataRow}`).value).toBe('Baris 1250');

    expect(metadataSheet.getCell('A1').value).toBe('Field');
    expect(metadataSheet.getCell('B1').value).toBe('Nilai');
    expect(metadataSheet.getCell('A2').value).toBe('Nama dokumen');
    expect(metadataSheet.getCell('B2').value).toBe('Rekap Kehadiran Lengkap Siswa');
  });

  it('falls back cleanly to JS when SIAB2_DOC_RUST_ENABLED=false or binary is missing', async () => {
    const model = buildSampleModel(3);

    process.env.SIAB2_DOC_RUST_ENABLED = 'false';
    await expect(renderCsvViaRust(model)).resolves.toBeNull();
    await expect(renderXlsxViaRust(model, 'constant-memory')).resolves.toBeNull();
    expect(shouldUseRustXlsx(5000)).toBe(false);

    const disabledCsv = await renderReportDocument(model, 'csv');
    expect(disabledCsv.buffer.toString('utf8')).toContain('STD-0001');

    delete process.env.SIAB2_DOC_RUST_ENABLED;
    process.env.SIAB2_DOC_WORKER_BIN = '/nonexistent/path/to/doc_worker';
    expect(resolveDocWorkerBinary()).toBeNull();
    await expect(renderCsvViaRust(model)).resolves.toBeNull();
    await expect(renderXlsxViaRust(model, 'constant-memory')).resolves.toBeNull();

    // renderReportDocument still succeeds transparently via JS fallback
    process.env.SIAB2_DOC_RUST_FORCE_XLSX = 'true';
    const fallbackCsv = await renderReportDocument(model, 'csv');
    const fallbackXlsx = await renderReportDocument({ ...model, metadata: { ...model.metadata, format: 'xlsx' } }, 'xlsx');
    expect(fallbackCsv.buffer.toString('utf8')).toContain('STD-0001');
    expect(fallbackXlsx.buffer.subarray(0, 2).toString('utf8')).toBe('PK');
  });
});
