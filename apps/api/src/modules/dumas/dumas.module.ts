import { Module } from '@nestjs/common';
import { DumasController } from './dumas.controller';
import { DumasService } from './dumas.service';

@Module({
  controllers: [DumasController],
  providers: [DumasService]
})
export class DumasModule {}
