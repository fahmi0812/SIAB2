import { BadRequestException, Injectable, NotFoundException, StreamableFile } from '@nestjs/common';
import { Role, type Prisma } from '@prisma/client';
import { writeAudit } from '../../common/audit-log';
import { businessDayBounds } from '../../common/business-time';
import { buildPaginationMeta, type PaginationQuery } from '../../common/pagination';
import { PrismaService } from '../../prisma/prisma.service';
import { CreateDumasComplaintDto, UpdateDumasComplaintDto } from './dumas.dto';
import { deleteDumasPdf, openDumasPdfStream, saveDumasPdf, type DumasUploadFile } from './dumas-pdf-storage';

const STUDENT_SELECT = {
  id: true,
  fullName: true,
  nkd: true,
  nis: true,
  username: true
} as const;

const COMPLAINT_INCLUDE = {
  createdBy: { select: { id: true, username: true, fullName: true, role: true } },
  updatedBy: { select: { id: true, username: true, fullName: true, role: true } },
  student: { select: STUDENT_SELECT }
} as const;

type ComplaintRecord = {
  pdfStorageKey?: string | null;
  pdfOriginalName?: string | null;
  [key: string]: unknown;
};

@Injectable()
export class DumasService {
  constructor(private readonly prisma: PrismaService) {}

  private toPublic<T extends ComplaintRecord>(row: T) {
    const { pdfStorageKey, ...rest } = row;
    return {
      ...rest,
      hasPdf: Boolean(pdfStorageKey)
    };
  }

  private async assertStudentTarget(
    db: Prisma.TransactionClient | PrismaService,
    studentId: string
  ) {
    const student = await db.user.findUnique({
      where: { id: studentId },
      select: { id: true, role: true, active: true, archivedAt: true, fullName: true, nkd: true, nis: true, username: true }
    });
    if (!student) throw new BadRequestException('Siswa tidak ditemukan.');
    if (student.role !== Role.SISWA) throw new BadRequestException('Pengaduan hanya boleh dikaitkan ke akun SISWA.');
    if (!student.active || student.archivedAt) throw new BadRequestException('Siswa tidak aktif.');
    return student;
  }

  async list(pagination: PaginationQuery, filters: { date?: string; category?: string; status?: string; active?: string }) {
    const where: Prisma.DumasComplaintWhereInput = {};
    if (filters.date) {
      const { start, end } = businessDayBounds(filters.date);
      where.date = { gte: start, lte: end };
    }
    if (filters.category) where.category = filters.category;
    if (filters.status) where.status = filters.status;
    if (filters.active !== undefined && filters.active !== '') where.active = filters.active !== 'false';

    const [total, items] = await Promise.all([
      this.prisma.dumasComplaint.count({ where }),
      this.prisma.dumasComplaint.findMany({
        where,
        include: COMPLAINT_INCLUDE,
        orderBy: [{ date: 'desc' }, { createdAt: 'desc' }],
        skip: pagination.skip,
        take: pagination.limit
      })
    ]);

    return { items: items.map((item) => this.toPublic(item)), meta: buildPaginationMeta(total, pagination) };
  }

  async create(payload: CreateDumasComplaintDto, actor: { sub: string; role: string }) {
    return this.prisma.$transaction(async (tx) => {
      let studentId: string | undefined;
      if (payload.studentId) {
        await this.assertStudentTarget(tx, payload.studentId);
        studentId = payload.studentId;
      }

      const created = await tx.dumasComplaint.create({
        data: {
          date: businessDayBounds(payload.date).date,
          title: payload.title,
          body: payload.body,
          reporterName: payload.reporterName,
          reporterPhone: payload.reporterPhone ?? null,
          category: payload.category ?? 'LAINNYA',
          status: 'BARU',
          studentId: studentId ?? null,
          createdById: actor.sub
        },
        include: COMPLAINT_INCLUDE
      });

      await writeAudit(tx, {
        actorId: actor.sub,
        actorRole: actor.role as Role,
        module: 'dumas',
        action: 'dumas.complaint.created',
        resource: 'dumasComplaint',
        resourceId: created.id,
        after: this.toPublic(created)
      });

      return this.toPublic(created);
    });
  }

  async update(id: string, payload: UpdateDumasComplaintDto, actor: { sub: string; role: string }) {
    return this.prisma.$transaction(async (tx) => {
      const before = await tx.dumasComplaint.findUnique({ where: { id } });
      if (!before) throw new NotFoundException('Pengaduan tidak ditemukan.');

      const nextStatus = payload.status ?? before.status;
      const nextFollowUp = payload.followUpNote !== undefined ? payload.followUpNote : before.followUpNote;
      if (nextStatus === 'SELESAI' && (!nextFollowUp || nextFollowUp.trim().length < 4)) {
        throw new BadRequestException('Catatan tindak lanjut wajib diisi minimal 4 karakter saat pengaduan diselesaikan.');
      }

      const data: Prisma.DumasComplaintUpdateInput = {
        ...(payload.date ? { date: businessDayBounds(payload.date).date } : {}),
        ...(payload.title !== undefined ? { title: payload.title } : {}),
        ...(payload.body !== undefined ? { body: payload.body } : {}),
        ...(payload.reporterName !== undefined ? { reporterName: payload.reporterName } : {}),
        ...(payload.reporterPhone !== undefined ? { reporterPhone: payload.reporterPhone } : {}),
        ...(payload.category !== undefined ? { category: payload.category } : {}),
        ...(payload.status !== undefined ? { status: payload.status } : {}),
        ...(payload.followUpNote !== undefined ? { followUpNote: payload.followUpNote } : {}),
        ...(payload.active !== undefined ? { active: payload.active } : {}),
        updatedBy: { connect: { id: actor.sub } }
      };

      if (payload.studentId === null) {
        data.student = { disconnect: true };
      } else if (typeof payload.studentId === 'string' && payload.studentId.length > 0) {
        await this.assertStudentTarget(tx, payload.studentId);
        data.student = { connect: { id: payload.studentId } };
      }

      const updated = await tx.dumasComplaint.update({
        where: { id },
        data,
        include: COMPLAINT_INCLUDE
      });

      await writeAudit(tx, {
        actorId: actor.sub,
        actorRole: actor.role as Role,
        module: 'dumas',
        action: payload.active === false ? 'dumas.complaint.deactivated' : 'dumas.complaint.updated',
        resource: 'dumasComplaint',
        resourceId: id,
        reason: payload.reason,
        before: this.toPublic(before),
        after: this.toPublic(updated)
      });

      return this.toPublic(updated);
    });
  }

  async deactivate(id: string, actor: { sub: string; role: string }, reason?: string) {
    return this.update(id, { active: false, reason: reason ?? 'Pengaduan dinonaktifkan dari DUMAS.' }, actor);
  }

  async uploadPdf(id: string, file: DumasUploadFile | undefined, actor: { sub: string; role: string }) {
    const before = await this.prisma.dumasComplaint.findUnique({ where: { id } });
    if (!before) throw new NotFoundException('Pengaduan tidak ditemukan.');

    const saved = await saveDumasPdf(file);
    try {
      const updated = await this.prisma.$transaction(async (tx) => {
        const current = await tx.dumasComplaint.findUnique({ where: { id } });
        if (!current) throw new NotFoundException('Pengaduan tidak ditemukan.');
        const next = await tx.dumasComplaint.update({
          where: { id },
          data: {
            pdfStorageKey: saved.storageKey,
            pdfOriginalName: saved.originalName,
            pdfSize: saved.size,
            updatedBy: { connect: { id: actor.sub } }
          },
          include: COMPLAINT_INCLUDE
        });
        await writeAudit(tx, {
          actorId: actor.sub,
          actorRole: actor.role as Role,
          module: 'dumas',
          action: current.pdfStorageKey ? 'dumas.complaint.pdf.replaced' : 'dumas.complaint.pdf.uploaded',
          resource: 'dumasComplaint',
          resourceId: id,
          before: this.toPublic(current),
          after: this.toPublic(next)
        });
        return { next, previousKey: current.pdfStorageKey };
      });
      await deleteDumasPdf(updated.previousKey);
      return this.toPublic(updated.next);
    } catch (error) {
      await deleteDumasPdf(saved.storageKey);
      throw error;
    }
  }

  async getPdf(id: string) {
    const complaint = await this.prisma.dumasComplaint.findUnique({
      where: { id },
      select: { id: true, pdfStorageKey: true, pdfOriginalName: true, active: true }
    });
    if (!complaint) throw new NotFoundException('Pengaduan tidak ditemukan.');
    if (!complaint.pdfStorageKey) throw new NotFoundException('Berkas PDF belum diunggah.');
    const opened = await openDumasPdfStream(complaint.pdfStorageKey);
    return {
      file: new StreamableFile(opened.stream, {
        type: 'application/pdf',
        disposition: `inline; filename="${complaint.pdfOriginalName || `dumas-${complaint.id}.pdf`}"`,
        length: opened.size
      }),
      filename: complaint.pdfOriginalName || `dumas-${complaint.id}.pdf`,
      size: opened.size
    };
  }
}
