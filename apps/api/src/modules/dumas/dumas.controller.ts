import {
  Body,
  Controller,
  Delete,
  Get,
  Header,
  Param,
  Patch,
  Post,
  Query,
  Res,
  UploadedFile,
  UseGuards,
  UseInterceptors
} from '@nestjs/common';
import { FileInterceptor } from '@nestjs/platform-express';
import { Role } from '@prisma/client';
import type { Response } from 'express';
import { CurrentUser } from '../../common/current-user.decorator';
import { parsePagination } from '../../common/pagination';
import { Roles } from '../../common/roles.decorator';
import { RolesGuard } from '../../common/roles.guard';
import { Capabilities } from '../../common/capabilities.decorator';
import { CapabilitiesGuard } from '../../common/capabilities.guard';
import { JwtAuthGuard } from '../auth/jwt-auth.guard';
import { CreateDumasComplaintDto, UpdateDumasComplaintDto } from './dumas.dto';
import { DumasService } from './dumas.service';
import { dumasPdfMaxBytes, type DumasUploadFile } from './dumas-pdf-storage';

const DUMAS_UPLOAD_OPTIONS = {
  limits: {
    fileSize: dumasPdfMaxBytes(),
    files: 1
  }
};

@Controller('dumas-complaints')
@UseGuards(JwtAuthGuard, RolesGuard, CapabilitiesGuard)
@Roles(Role.ADMIN_TU, Role.GURU_PIKET, Role.DEVELOPER)
export class DumasController {
  constructor(private readonly service: DumasService) {}

  @Get()
  @Capabilities('reconciliation.read')
  list(
    @Query('page') page?: string,
    @Query('limit') limit?: string,
    @Query('date') date?: string,
    @Query('category') category?: string,
    @Query('status') status?: string,
    @Query('active') active?: string
  ) {
    const pagination = parsePagination({ page, limit, defaultLimit: 50, maxLimit: 200 });
    return this.service.list(pagination, { date, category, status, active });
  }

  @Post()
  @Capabilities('reconciliation.escalate')
  create(@Body() body: CreateDumasComplaintDto, @CurrentUser() user: { sub: string; role: string }) {
    return this.service.create(body, user);
  }

  @Get(':id/pdf')
  @Capabilities('reconciliation.read')
  @Header('Content-Type', 'application/pdf')
  @Header('X-Content-Type-Options', 'nosniff')
  async pdf(
    @Param('id') id: string,
    @Res({ passthrough: true }) response: Response
  ) {
    const opened = await this.service.getPdf(id);
    response.setHeader('Content-Disposition', `inline; filename="${opened.filename.replace(/"/g, '')}"`);
    response.setHeader('Content-Length', String(opened.size));
    return opened.file;
  }

  @Post(':id/pdf')
  @Capabilities('reconciliation.escalate')
  @UseInterceptors(FileInterceptor('file', DUMAS_UPLOAD_OPTIONS))
  uploadPdf(
    @Param('id') id: string,
    @UploadedFile() file: DumasUploadFile | undefined,
    @CurrentUser() user: { sub: string; role: string }
  ) {
    return this.service.uploadPdf(id, file, user);
  }

  @Patch(':id')
  @Capabilities('reconciliation.escalate')
  update(@Param('id') id: string, @Body() body: UpdateDumasComplaintDto, @CurrentUser() user: { sub: string; role: string }) {
    return this.service.update(id, body, user);
  }

  @Delete(':id')
  @Capabilities('reconciliation.escalate')
  deactivate(@Param('id') id: string, @Body() body: { reason?: string }, @CurrentUser() user: { sub: string; role: string }) {
    return this.service.deactivate(id, user, body?.reason);
  }
}
