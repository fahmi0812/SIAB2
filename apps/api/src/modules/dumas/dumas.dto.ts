import { Transform } from 'class-transformer';
import { IsBoolean, IsDateString, IsIn, IsOptional, IsString, Matches, MaxLength, MinLength, ValidateIf } from 'class-validator';

function emptyToUndefined({ value }: { value: unknown }) {
  if (value === '' || value === undefined || value === null) return undefined;
  return value;
}

export const DUMAS_CATEGORIES = ['PELAYANAN', 'FASILITAS', 'DISIPLIN', 'KEAMANAN', 'LAINNYA'] as const;
export const DUMAS_STATUSES = ['BARU', 'DIPROSES', 'SELESAI'] as const;

export class CreateDumasComplaintDto {
  @IsDateString()
  date!: string;

  @IsString()
  @MinLength(3)
  @MaxLength(160)
  title!: string;

  @IsString()
  @MinLength(5)
  @MaxLength(4000)
  body!: string;

  @IsString()
  @MinLength(3)
  @MaxLength(120)
  reporterName!: string;

  @IsOptional()
  @Transform(emptyToUndefined)
  @IsString()
  @MaxLength(24)
  @Matches(/^[0-9+\-\s()]{8,24}$/)
  reporterPhone?: string;

  @IsOptional()
  @IsIn([...DUMAS_CATEGORIES])
  category?: (typeof DUMAS_CATEGORIES)[number];

  @IsOptional()
  @Transform(emptyToUndefined)
  @IsString()
  studentId?: string;
}

export class UpdateDumasComplaintDto {
  @IsOptional()
  @IsDateString()
  date?: string;

  @IsOptional()
  @IsString()
  @MinLength(3)
  @MaxLength(160)
  title?: string;

  @IsOptional()
  @IsString()
  @MinLength(5)
  @MaxLength(4000)
  body?: string;

  @IsOptional()
  @IsString()
  @MinLength(3)
  @MaxLength(120)
  reporterName?: string;

  @IsOptional()
  @Transform(emptyToUndefined)
  @IsString()
  @MaxLength(24)
  @Matches(/^[0-9+\-\s()]{8,24}$/)
  reporterPhone?: string;

  @IsOptional()
  @IsIn([...DUMAS_CATEGORIES])
  category?: (typeof DUMAS_CATEGORIES)[number];

  @IsOptional()
  @IsIn([...DUMAS_STATUSES])
  status?: (typeof DUMAS_STATUSES)[number];

  @IsOptional()
  @Transform(emptyToUndefined)
  @IsString()
  @MinLength(4)
  @MaxLength(2000)
  followUpNote?: string;

  @IsOptional()
  @IsBoolean()
  active?: boolean;

  @IsOptional()
  @IsString()
  @MinLength(10)
  reason?: string;

  @IsOptional()
  @ValidateIf((_, value) => value !== null)
  @IsString()
  studentId?: string | null;
}
