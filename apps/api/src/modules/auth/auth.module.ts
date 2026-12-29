import { Module } from '@nestjs/common';
import { JwtModule, type JwtSignOptions } from '@nestjs/jwt';
import { AuthService } from './auth.service';
import { AccessController } from './access.controller';
import { AuthController } from './auth.controller';
import { JwtStrategy } from './jwt.strategy';

function jwtSecret() {
  const value = process.env.JWT_SECRET;
  if (process.env.NODE_ENV === 'production' && (!value || value === 'dev-only-secret')) {
    throw new Error('JWT_SECRET wajib diatur dan tidak boleh memakai default di production.');
  }
  return value ?? 'dev-only-secret';
}

function jwtIssuer() {
  return process.env.JWT_ISSUER || 'schoolhub-ehadir-dev';
}

function jwtAudience() {
  return process.env.JWT_AUDIENCE || 'schoolhub-ehadir-web';
}

@Module({
  imports: [
    JwtModule.register({
      global: true,
      secret: jwtSecret(),
      signOptions: { expiresIn: (process.env.JWT_EXPIRES_IN ?? '8h') as NonNullable<JwtSignOptions['expiresIn']>, issuer: jwtIssuer(), audience: jwtAudience(), algorithm: 'HS256' }
    })
  ],
  providers: [AuthService, JwtStrategy],
  controllers: [AuthController, AccessController],
  exports: [AuthService]
})
export class AuthModule {}
