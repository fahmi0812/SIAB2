import { ForbiddenException } from '@nestjs/common';
import { Role } from '@prisma/client';
import { AccessPolicyService } from './access-policy.service';

describe('AccessPolicyService report export policy', () => {
  const service = new AccessPolicyService({} as any);

  it.each(Object.values(Role))('allows %s to export only self attendance by default', (role) => {
    const actor = { sub: 'actor-1', role };
    expect(service.canExportReport(actor, 'my_attendance', {})).toBe(true);
    if (role !== Role.ADMIN_TU && role !== Role.DEVELOPER && role !== Role.GURU_MAPEL && role !== Role.KEPALA_SEKOLAH) {
      expect(service.canExportReport(actor, 'recap_classes', {})).toBe(false);
    }
  });

  it('keeps school reports limited to school-wide readers', () => {
    expect(service.canExportReport({ sub: 'admin', role: Role.ADMIN_TU }, 'recap_students', {})).toBe(true);
    expect(service.canExportReport({ sub: 'developer', role: Role.DEVELOPER }, 'recap_students', {})).toBe(true);
    expect(service.canExportReport({ sub: 'principal', role: Role.KEPALA_SEKOLAH }, 'recap_students', {})).toBe(true);
    for (const reportType of ['student_monthly_attendance', 'staff_monthly_attendance']) {
      expect(service.canExportReport({ sub: 'admin', role: Role.ADMIN_TU }, reportType, {})).toBe(true);
      expect(service.canExportReport({ sub: 'principal', role: Role.KEPALA_SEKOLAH }, reportType, {})).toBe(true);
      expect(service.canExportReport({ sub: 'developer', role: Role.DEVELOPER }, reportType, {})).toBe(true);
      expect(service.canExportReport({ sub: 'operator', role: Role.OPERATOR_IT }, reportType, {})).toBe(false);
      expect(service.canExportReport({ sub: 'employee', role: Role.PEGAWAI }, reportType, {})).toBe(false);
      expect(service.canExportReport({ sub: 'student', role: Role.SISWA }, reportType, {})).toBe(false);
    }
    expect(service.canExportReport({ sub: 'employee', role: Role.PEGAWAI }, 'recap_students', {})).toBe(false);
  });

  it('denies unknown report types and roles', () => {
    expect(service.canExportReport({ sub: 'admin', role: Role.ADMIN_TU }, 'future_report', {})).toBe(false);
    expect(service.canExportReport({ sub: 'unknown', role: 'UNKNOWN' }, 'my_attendance', {})).toBe(false);
    expect(() => service.assertCanExportReport({ sub: 'employee', role: Role.PEGAWAI }, 'recap_students', {})).toThrow(ForbiddenException);
  });
});
