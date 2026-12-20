import { BadRequestException, NotFoundException } from '@nestjs/common';
import { Role } from '@prisma/client';
import { Readable } from 'node:stream';
import { DumasService } from './dumas.service';
import { deleteDumasPdf, openDumasPdfStream, saveDumasPdf } from './dumas-pdf-storage';

jest.mock('./dumas-pdf-storage', () => ({
  saveDumasPdf: jest.fn(),
  openDumasPdfStream: jest.fn(),
  deleteDumasPdf: jest.fn(),
  dumasPdfMaxBytes: jest.fn(() => 8 * 1024 * 1024)
}));

function makePrisma() {
  const prisma = {
    dumasComplaint: {
      count: jest.fn(),
      findMany: jest.fn(),
      create: jest.fn(),
      findUnique: jest.fn(),
      update: jest.fn()
    },
    user: {
      findUnique: jest.fn()
    },
    auditEntry: {
      create: jest.fn()
    }
  } as any;
  prisma.$transaction = jest.fn(async (callback: any) => callback(prisma));
  return prisma;
}

describe('DumasService', () => {
  const actor = { sub: 'piket-1', role: 'GURU_PIKET' };

  beforeEach(() => {
    jest.clearAllMocks();
  });

  it('lists complaints with date/status/category/active filters and hides storage keys', async () => {
    const prisma = makePrisma();
    prisma.dumasComplaint.count.mockResolvedValue(1);
    prisma.dumasComplaint.findMany.mockResolvedValue([{
      id: 'dumas-1',
      title: 'Lampu rusak',
      pdfStorageKey: 'dumas_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.pdf',
      pdfOriginalName: 'bukti.pdf',
      pdfSize: 1200
    }]);
    const service = new DumasService(prisma);

    const result = await service.list({ page: 1, limit: 10, skip: 0 }, { date: '2026-10-29', status: 'BARU', category: 'FASILITAS', active: 'true' });

    expect(result.items).toEqual([expect.objectContaining({
      id: 'dumas-1',
      hasPdf: true,
      pdfOriginalName: 'bukti.pdf'
    })]);
    expect(result.items[0]).not.toHaveProperty('pdfStorageKey');
    expect(prisma.dumasComplaint.count).toHaveBeenCalledWith({
      where: expect.objectContaining({ status: 'BARU', category: 'FASILITAS', active: true, date: expect.any(Object) })
    });
  });

  it('creates a complaint without PDF and writes audit', async () => {
    const prisma = makePrisma();
    prisma.dumasComplaint.create.mockResolvedValue({
      id: 'dumas-1',
      title: 'Antrian gerbang',
      body: 'Wali murid mengadu antrian panjang',
      reporterName: 'Bapak Andi',
      pdfStorageKey: null
    });
    const service = new DumasService(prisma);

    const result = await service.create({
      date: '2026-10-29T00:00:00.000Z',
      title: 'Antrian gerbang',
      body: 'Wali murid mengadu antrian panjang',
      reporterName: 'Bapak Andi'
    }, actor);

    expect(result.id).toBe('dumas-1');
    expect(result.hasPdf).toBe(false);
    expect(prisma.dumasComplaint.create).toHaveBeenCalledWith(expect.objectContaining({
      data: expect.objectContaining({
        title: 'Antrian gerbang',
        reporterName: 'Bapak Andi',
        category: 'LAINNYA',
        status: 'BARU',
        studentId: null
      })
    }));
    expect(prisma.auditEntry.create).toHaveBeenCalledWith({
      data: expect.objectContaining({ module: 'dumas', action: 'dumas.complaint.created', resourceId: 'dumas-1' })
    });
  });

  it('rejects closing without a follow-up note', async () => {
    const prisma = makePrisma();
    prisma.dumasComplaint.findUnique.mockResolvedValue({ id: 'dumas-1', status: 'BARU', followUpNote: null });
    const service = new DumasService(prisma);

    await expect(service.update('dumas-1', { status: 'SELESAI' }, actor)).rejects.toBeInstanceOf(BadRequestException);
    expect(prisma.dumasComplaint.update).not.toHaveBeenCalled();
  });

  it('closes a complaint when follow-up note is present', async () => {
    const prisma = makePrisma();
    prisma.dumasComplaint.findUnique.mockResolvedValue({ id: 'dumas-1', status: 'BARU', followUpNote: null });
    prisma.dumasComplaint.update.mockResolvedValue({
      id: 'dumas-1',
      status: 'SELESAI',
      followUpNote: 'Sudah diteruskan ke TU.',
      pdfStorageKey: null
    });
    const service = new DumasService(prisma);

    const result = await service.update('dumas-1', { status: 'SELESAI', followUpNote: 'Sudah diteruskan ke TU.' }, actor);

    expect(result.status).toBe('SELESAI');
    expect(prisma.auditEntry.create).toHaveBeenCalledWith({
      data: expect.objectContaining({ action: 'dumas.complaint.updated' })
    });
  });

  it('rejects non-SISWA studentId', async () => {
    const prisma = makePrisma();
    prisma.user.findUnique.mockResolvedValue({
      id: 'guru-1',
      role: Role.GURU_MAPEL,
      active: true,
      archivedAt: null,
      fullName: 'Guru',
      nkd: null,
      nis: null,
      username: 'guru'
    });
    const service = new DumasService(prisma);

    await expect(service.create({
      date: '2026-10-29T00:00:00.000Z',
      title: 'Salah target',
      body: 'Bukan siswa',
      reporterName: 'Wali',
      studentId: 'guru-1'
    }, actor)).rejects.toBeInstanceOf(BadRequestException);
  });

  it('uploads a PDF, replaces the previous file, and hides the storage key', async () => {
    const prisma = makePrisma();
    prisma.dumasComplaint.findUnique.mockResolvedValue({
      id: 'dumas-1',
      pdfStorageKey: 'dumas_bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb.pdf',
      pdfOriginalName: 'lama.pdf'
    });
    prisma.dumasComplaint.update.mockResolvedValue({
      id: 'dumas-1',
      pdfStorageKey: 'dumas_cccccccccccccccccccccccccccccccc.pdf',
      pdfOriginalName: 'baru.pdf',
      pdfSize: 80
    });
    (saveDumasPdf as jest.Mock).mockResolvedValue({
      storageKey: 'dumas_cccccccccccccccccccccccccccccccc.pdf',
      mime: 'application/pdf',
      size: 80,
      originalName: 'baru.pdf'
    });
    const service = new DumasService(prisma);

    const result = await service.uploadPdf('dumas-1', { buffer: Buffer.from('%PDF-1.4') }, actor);

    expect(result.hasPdf).toBe(true);
    expect(result).not.toHaveProperty('pdfStorageKey');
    expect(deleteDumasPdf).toHaveBeenCalledWith('dumas_bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb.pdf');
    expect(prisma.auditEntry.create).toHaveBeenCalledWith({
      data: expect.objectContaining({ action: 'dumas.complaint.pdf.replaced' })
    });
  });

  it('opens a stored PDF stream for viewing', async () => {
    const prisma = makePrisma();
    prisma.dumasComplaint.findUnique.mockResolvedValue({
      id: 'dumas-1',
      pdfStorageKey: 'dumas_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.pdf',
      pdfOriginalName: 'bukti.pdf',
      active: true
    });
    (openDumasPdfStream as jest.Mock).mockResolvedValue({ stream: Readable.from([Buffer.from('%PDF')]), size: 4 });
    const service = new DumasService(prisma);

    const opened = await service.getPdf('dumas-1');

    expect(opened.filename).toBe('bukti.pdf');
    expect(opened.size).toBe(4);
  });

  it('throws not found when PDF is missing', async () => {
    const prisma = makePrisma();
    prisma.dumasComplaint.findUnique.mockResolvedValue({ id: 'dumas-1', pdfStorageKey: null, active: true });
    const service = new DumasService(prisma);

    await expect(service.getPdf('dumas-1')).rejects.toBeInstanceOf(NotFoundException);
  });

  it('deactivates a complaint without deleting the PDF', async () => {
    const prisma = makePrisma();
    prisma.dumasComplaint.findUnique.mockResolvedValue({
      id: 'dumas-1',
      active: true,
      pdfStorageKey: 'dumas_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.pdf'
    });
    prisma.dumasComplaint.update.mockResolvedValue({
      id: 'dumas-1',
      active: false,
      pdfStorageKey: 'dumas_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.pdf'
    });
    const service = new DumasService(prisma);

    const result = await service.deactivate('dumas-1', actor, 'Duplikat laporan');

    expect(result.active).toBe(false);
    expect(deleteDumasPdf).not.toHaveBeenCalled();
    expect(prisma.auditEntry.create).toHaveBeenCalledWith({
      data: expect.objectContaining({ action: 'dumas.complaint.deactivated' })
    });
  });
});
