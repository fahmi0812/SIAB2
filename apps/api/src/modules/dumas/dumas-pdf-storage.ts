import { BadRequestException, NotFoundException } from '@nestjs/common';
import { randomBytes } from 'node:crypto';
import { constants } from 'node:fs';
import { mkdir, open, rename, unlink, writeFile } from 'node:fs/promises';
import path from 'node:path';

export interface DumasUploadFile {
  buffer: Buffer;
  originalname?: string;
  mimetype?: string;
  size?: number;
}

const DEFAULT_MAX_BYTES = 8 * 1024 * 1024;
const STORAGE_KEY_RE = /^dumas_[0-9a-f]{32}\.pdf$/;
const PDF_MAGIC = Buffer.from('%PDF');

export function dumasPdfStorageDir() {
  return process.env.DUMAS_PDF_DIR || path.resolve(process.cwd(), 'uploads/dumas');
}

export function dumasPdfMaxBytes() {
  return Number(process.env.DUMAS_PDF_MAX_BYTES || DEFAULT_MAX_BYTES);
}

function assertPdf(buffer: Buffer) {
  if (buffer.length < 8 || !buffer.subarray(0, 4).equals(PDF_MAGIC)) {
    throw new BadRequestException('Berkas harus PDF yang valid.');
  }
}

function storageKey() {
  return `dumas_${randomBytes(16).toString('hex')}.pdf`;
}

export function sanitizeDumasOriginalName(originalname?: string) {
  const base = path.basename(String(originalname || 'pengaduan.pdf')).replace(/[\u0000-\u001f\u007f]/g, '').trim();
  const cleaned = base.replace(/[^\w.\- ()[\]]+/g, '_').slice(0, 180);
  if (!cleaned || cleaned === '.' || cleaned === '..') return 'pengaduan.pdf';
  return cleaned.toLowerCase().endsWith('.pdf') ? cleaned : `${cleaned}.pdf`;
}

export function resolveDumasPdfPath(storageKeyValue: string) {
  if (!STORAGE_KEY_RE.test(storageKeyValue)) {
    throw new NotFoundException('Path berkas DUMAS tidak valid.');
  }
  const root = path.resolve(dumasPdfStorageDir());
  const filePath = path.resolve(root, storageKeyValue);
  if (path.dirname(filePath) !== root) throw new NotFoundException('Path berkas DUMAS tidak valid.');
  return filePath;
}

export async function saveDumasPdf(file: DumasUploadFile | undefined) {
  if (!file?.buffer?.length) throw new BadRequestException('Berkas PDF wajib diunggah.');
  const max = dumasPdfMaxBytes();
  if (file.buffer.length > max) {
    throw new BadRequestException(`Berkas PDF maksimal ${Math.floor(max / (1024 * 1024))} MB.`);
  }
  assertPdf(file.buffer);
  const key = storageKey();
  const root = dumasPdfStorageDir();
  await mkdir(root, { recursive: true, mode: 0o700 });
  const finalPath = resolveDumasPdfPath(key);
  const tempPath = `${finalPath}.part`;
  try {
    await writeFile(tempPath, file.buffer, { flag: 'wx', mode: 0o600 });
    await rename(tempPath, finalPath);
  } catch (error) {
    await unlink(tempPath).catch(() => undefined);
    throw error;
  }
  return {
    storageKey: key,
    mime: 'application/pdf' as const,
    size: file.buffer.length,
    originalName: sanitizeDumasOriginalName(file.originalname)
  };
}

export async function openDumasPdfStream(storageKeyValue: string) {
  const filePath = resolveDumasPdfPath(storageKeyValue);
  const handle = await open(filePath, constants.O_RDONLY | constants.O_NOFOLLOW).catch(() => {
    throw new NotFoundException('Berkas PDF tidak ditemukan.');
  });
  try {
    const stat = await handle.stat();
    if (!stat.isFile() || stat.size < 1) throw new NotFoundException('Berkas PDF tidak ditemukan.');
    const stream = handle.createReadStream({ autoClose: true });
    return { stream, size: stat.size };
  } catch (error) {
    await handle.close().catch(() => undefined);
    throw error;
  }
}

export async function deleteDumasPdf(storageKeyValue: string | null | undefined) {
  if (!storageKeyValue) return;
  try {
    const filePath = resolveDumasPdfPath(storageKeyValue);
    await unlink(filePath);
  } catch {
    // best-effort cleanup
  }
}
