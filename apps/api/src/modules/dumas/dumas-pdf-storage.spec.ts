import { BadRequestException, NotFoundException } from '@nestjs/common';
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {
  deleteDumasPdf,
  openDumasPdfStream,
  resolveDumasPdfPath,
  saveDumasPdf
} from './dumas-pdf-storage';

function pdfBuffer(extra = '1 0 obj\n<<>>\nendobj\n') {
  return Buffer.from(`%PDF-1.4\n${extra}`);
}

describe('dumas-pdf-storage', () => {
  let root: string;
  const previousDir = process.env.DUMAS_PDF_DIR;
  const previousMax = process.env.DUMAS_PDF_MAX_BYTES;

  beforeEach(async () => {
    root = await mkdtemp(path.join(os.tmpdir(), 'siab2-dumas-'));
    process.env.DUMAS_PDF_DIR = root;
    delete process.env.DUMAS_PDF_MAX_BYTES;
  });

  afterEach(async () => {
    if (previousDir === undefined) delete process.env.DUMAS_PDF_DIR;
    else process.env.DUMAS_PDF_DIR = previousDir;
    if (previousMax === undefined) delete process.env.DUMAS_PDF_MAX_BYTES;
    else process.env.DUMAS_PDF_MAX_BYTES = previousMax;
    await rm(root, { recursive: true, force: true });
  });

  it('saves a real PDF with an opaque storage key', async () => {
    const saved = await saveDumasPdf({
      buffer: pdfBuffer(),
      originalname: 'bukti pengaduan.pdf',
      mimetype: 'application/pdf'
    });

    expect(saved.storageKey).toMatch(/^dumas_[0-9a-f]{32}\.pdf$/);
    expect(saved.mime).toBe('application/pdf');
    expect(saved.size).toBeGreaterThan(7);
    expect(saved.originalName).toBe('bukti pengaduan.pdf');
    await expect(readFile(path.join(root, saved.storageKey))).resolves.toEqual(pdfBuffer());
  });

  it('rejects a non-PDF even when the filename ends with .pdf', async () => {
    await expect(saveDumasPdf({
      buffer: Buffer.from('\x89PNG\r\n\x1a\nnot-a-pdf'),
      originalname: 'foto.pdf',
      mimetype: 'application/pdf'
    })).rejects.toBeInstanceOf(BadRequestException);
  });

  it('rejects oversized files', async () => {
    process.env.DUMAS_PDF_MAX_BYTES = '16';
    await expect(saveDumasPdf({ buffer: pdfBuffer('0123456789abcdef') })).rejects.toBeInstanceOf(BadRequestException);
  });

  it('rejects path traversal in storage keys', () => {
    expect(() => resolveDumasPdfPath('../secret.pdf')).toThrow(NotFoundException);
    expect(() => resolveDumasPdfPath('dumas_nothex.pdf')).toThrow(NotFoundException);
  });

  it('opens a stored PDF stream', async () => {
    const saved = await saveDumasPdf({ buffer: pdfBuffer() });
    const opened = await openDumasPdfStream(saved.storageKey);
    const chunks: Buffer[] = [];
    await new Promise<void>((resolve, reject) => {
      opened.stream.on('data', (chunk) => chunks.push(Buffer.from(chunk)));
      opened.stream.on('end', resolve);
      opened.stream.on('error', reject);
    });
    expect(Buffer.concat(chunks).subarray(0, 4).toString('ascii')).toBe('%PDF');
    expect(opened.size).toBe(saved.size);
  });

  it('closes file descriptors cleanly across repeated sequential reads without EBADF', async () => {
    const expected = pdfBuffer('repeated-read-check\n');
    const saved = await saveDumasPdf({ buffer: expected });

    for (let attempt = 0; attempt < 5; attempt += 1) {
      const opened = await openDumasPdfStream(saved.storageKey);
      const chunks: Buffer[] = [];
      let closed = false;

      await new Promise<void>((resolve, reject) => {
        opened.stream.on('data', (chunk) => chunks.push(Buffer.from(chunk)));
        opened.stream.on('error', reject);
        opened.stream.on('close', () => {
          closed = true;
          resolve();
        });
      });

      expect(closed).toBe(true);
      expect(Buffer.concat(chunks)).toEqual(expected);
      expect(opened.size).toBe(saved.size);
    }
  });

  it('deletes a stored PDF without throwing when missing', async () => {
    const saved = await saveDumasPdf({ buffer: pdfBuffer() });
    await deleteDumasPdf(saved.storageKey);
    await deleteDumasPdf(saved.storageKey);
    await expect(openDumasPdfStream(saved.storageKey)).rejects.toBeInstanceOf(NotFoundException);
  });

  it('does not follow a replaced file outside the storage root', async () => {
    const saved = await saveDumasPdf({ buffer: pdfBuffer() });
    const outside = path.join(os.tmpdir(), `siab2-dumas-outside-${Date.now()}.pdf`);
    await writeFile(outside, pdfBuffer('outside'));
    await rm(path.join(root, saved.storageKey));
    await expect(openDumasPdfStream(saved.storageKey)).rejects.toBeInstanceOf(NotFoundException);
    await rm(outside, { force: true });
  });
});
