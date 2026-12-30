import { definePrismaConfig } from 'prisma/config';
import {
  defineConfig,
  prisma7Schema,
  postgres15,
  postgresDriver,
} from '@prisma/orm-postgres/config';

export default definePrismaConfig({
  orm: defineConfig({
    contract: prisma7Schema('prisma/schema.prisma', {
      requiredCapabilities: [...postgres15, ...postgresDriver],
    }),
    output: 'prisma/generated/contract',
  }),
});
