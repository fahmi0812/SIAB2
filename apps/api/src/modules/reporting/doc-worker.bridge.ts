import { spawn } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { accessSync, constants as fsConstants } from 'node:fs';
import { readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import type { Writable } from 'node:stream';
import type { ExportColumn, ReportDocumentModel } from './report-document-exporter';

export type DocWorkerXlsxMode = 'constant-memory' | 'standard' | 'auto';

const DEFAULT_XLSX_THRESHOLD = 1000;
const DEFAULT_WORKER_TIMEOUT_MS = 60_000;
const STDIN_FLUSH_CHUNK_BYTES = 64 * 1024;

function isExecutableFile(candidate: string): boolean {
  try {
    accessSync(candidate, fsConstants.X_OK);
    return true;
  } catch {
    return false;
  }
}

function isFalsyEnv(value: string | undefined): boolean {
  if (!value) return false;
  const normalized = value.trim().toLowerCase();
  return normalized === 'false' || normalized === '0' || normalized === 'no' || normalized === 'off';
}

function isTruthyEnv(value: string | undefined): boolean {
  if (!value) return false;
  const normalized = value.trim().toLowerCase();
  return normalized === 'true' || normalized === '1' || normalized === 'yes' || normalized === 'on';
}

export function isDocRustEnabled(): boolean {
  return !isFalsyEnv(process.env.SIAB2_DOC_RUST_ENABLED);
}

export function getRustXlsxThreshold(): number {
  const raw = process.env.SIAB2_DOC_RUST_XLSX_THRESHOLD?.trim();
  if (!raw) return DEFAULT_XLSX_THRESHOLD;
  const parsed = Number.parseInt(raw, 10);
  return Number.isFinite(parsed) && parsed >= 0 ? parsed : DEFAULT_XLSX_THRESHOLD;
}

export function shouldUseRustXlsx(rowCount: number): boolean {
  if (!isDocRustEnabled()) return false;
  if (isTruthyEnv(process.env.SIAB2_DOC_RUST_FORCE_XLSX)) return true;
  return rowCount > getRustXlsxThreshold();
}

export function resolveDocWorkerBinary(): string | null {
  const envBin = process.env.SIAB2_DOC_WORKER_BIN?.trim();
  if (envBin) {
    return isExecutableFile(envBin) ? envBin : null;
  }

  const candidates = [
    '/usr/local/bin/doc_worker',
    resolve(__dirname, '../../../bin/doc_worker'),
    resolve(__dirname, '../../../../../rust/siab2-doc-rs/target/release/doc_worker')
  ];

  for (const candidate of candidates) {
    if (isExecutableFile(candidate)) {
      return candidate;
    }
  }
  return null;
}

function getWorkerTimeoutMs(): number {
  const raw = process.env.SIAB2_DOC_WORKER_TIMEOUT_MS?.trim();
  if (!raw) return DEFAULT_WORKER_TIMEOUT_MS;
  const parsed = Number.parseInt(raw, 10);
  return Number.isFinite(parsed) && parsed > 0 ? parsed : DEFAULT_WORKER_TIMEOUT_MS;
}

function resolveCsvColumns(model: ReportDocumentModel): ExportColumn[] {
  if (model.rows.length === 0) return [];
  const keys = Array.from(new Set(model.rows.flatMap((row) => Object.keys(row))));
  return keys.map((key) => ({ key, label: key }));
}

function buildHeaderLine(model: ReportDocumentModel, columns: ExportColumn[]): string {
  return JSON.stringify({
    type: 'header',
    title: model.title,
    subtitle: model.subtitle,
    institution: model.institution,
    applicationName: model.applicationName,
    addressLine: model.addressLine,
    metadata: {
      generatedAt: model.metadata.generatedAt,
      generatedBy: model.metadata.generatedBy,
      reportType: model.metadata.reportType,
      format: model.metadata.format,
      filters: model.metadata.filters ?? {},
      warning: model.metadata.warning ?? null,
      counts: model.metadata.counts ?? {},
      range: model.metadata.range
    },
    columns
  });
}

async function writeChunk(stream: Writable, chunk: string): Promise<boolean> {
  if (stream.destroyed || stream.writableEnded) return false;
  if (stream.write(chunk)) return true;
  return new Promise<boolean>((resolveWrite) => {
    const onDrain = () => {
      cleanup();
      resolveWrite(true);
    };
    const onStop = () => {
      cleanup();
      resolveWrite(false);
    };
    const cleanup = () => {
      stream.off('drain', onDrain);
      stream.off('error', onStop);
      stream.off('close', onStop);
    };
    stream.once('drain', onDrain);
    stream.once('error', onStop);
    stream.once('close', onStop);
  });
}

async function streamModelAsJsonl(
  stdin: Writable,
  model: ReportDocumentModel,
  columns: ExportColumn[]
): Promise<void> {
  let buffer = `${buildHeaderLine(model, columns)}\n`;

  for (const row of model.rows) {
    buffer += `${JSON.stringify({ type: 'row', data: row })}\n`;
    if (buffer.length >= STDIN_FLUSH_CHUNK_BYTES) {
      const ok = await writeChunk(stdin, buffer);
      buffer = '';
      if (!ok) return;
    }
  }

  if (buffer.length > 0) {
    const ok = await writeChunk(stdin, buffer);
    if (!ok) return;
  }

  if (!stdin.destroyed && !stdin.writableEnded) {
    stdin.end();
  }
}

export async function renderCsvViaRust(model: ReportDocumentModel): Promise<Buffer | null> {
  if (!isDocRustEnabled()) return null;
  const binary = resolveDocWorkerBinary();
  if (!binary) return null;

  const columns = resolveCsvColumns(model);
  const timeoutMs = getWorkerTimeoutMs();

  return new Promise<Buffer | null>((resolveResult) => {
    let settled = false;
    const finish = (value: Buffer | null) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      resolveResult(value);
    };

    const child = spawn(binary, ['export-csv', '--input', '-', '--output', '-'], {
      stdio: ['pipe', 'pipe', 'pipe']
    });

    const stdoutChunks: Buffer[] = [];
    const timer = setTimeout(() => {
      child.kill('SIGKILL');
      finish(null);
    }, timeoutMs);
    timer.unref();

    child.stdout.on('data', (chunk: Buffer) => {
      stdoutChunks.push(chunk);
    });
    child.stderr.resume();
    child.stdin.on('error', () => {
      // Child exited early or closed stdin; handled by child close/error listeners.
    });

    child.on('error', () => finish(null));
    child.on('close', (code) => {
      if (code === 0 && stdoutChunks.length > 0) {
        finish(Buffer.concat(stdoutChunks));
      } else {
        finish(null);
      }
    });

    void streamModelAsJsonl(child.stdin, model, columns).catch(() => {
      child.kill('SIGKILL');
      finish(null);
    });
  });
}

export async function renderXlsxViaRust(
  model: ReportDocumentModel,
  mode: DocWorkerXlsxMode = 'constant-memory'
): Promise<Buffer | null> {
  if (!isDocRustEnabled()) return null;
  const binary = resolveDocWorkerBinary();
  if (!binary) return null;

  const tmpPath = join(tmpdir(), `siab2-doc-${process.pid}-${randomUUID()}.xlsx`);
  const columns = model.rows.length > 0 ? model.columns : [];
  const timeoutMs = getWorkerTimeoutMs();

  try {
    const succeeded = await new Promise<boolean>((resolveExit) => {
      let settled = false;
      const finish = (ok: boolean) => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        resolveExit(ok);
      };

      const child = spawn(binary, ['export-xlsx', '--input', '-', '--output', tmpPath, '--mode', mode], {
        stdio: ['pipe', 'pipe', 'pipe']
      });

      const timer = setTimeout(() => {
        child.kill('SIGKILL');
        finish(false);
      }, timeoutMs);
      timer.unref();

      child.stdout.resume();
      child.stderr.resume();
      child.stdin.on('error', () => {
        // Child exited early or closed stdin; handled by child close/error listeners.
      });

      child.on('error', () => finish(false));
      child.on('close', (code) => finish(code === 0));

      void streamModelAsJsonl(child.stdin, model, columns).catch(() => {
        child.kill('SIGKILL');
        finish(false);
      });
    });

    if (!succeeded) return null;
    const buffer = await readFile(tmpPath);
    return buffer.length > 0 ? buffer : null;
  } catch {
    return null;
  } finally {
    await rm(tmpPath, { force: true }).catch(() => undefined);
  }
}
