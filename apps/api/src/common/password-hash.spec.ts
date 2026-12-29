import bcryptjs from 'bcryptjs';
import { comparePassword, getActivePasswordHashEngine, hashPassword } from './password-hash';

describe('password-hash (native bcrypt with bcryptjs cross-compatibility)', () => {
  it('uses the native C++ bcrypt engine by default', () => {
    expect(getActivePasswordHashEngine()).toBe('native-bcrypt');
  });

  it('hashes and verifies passwords roundtrip with native bcrypt ($2b$)', async () => {
    const plain = 'Siab2#StrongPass2026!';
    const hash = await hashPassword(plain, 10);

    expect(hash.startsWith('$2b$10$')).toBe(true);
    await expect(comparePassword(plain, hash)).resolves.toBe(true);
    await expect(comparePassword('WrongPassword!', hash)).resolves.toBe(false);
  });

  it('cross-verifies $2a$ hashes from bcryptjs and $2b$ hashes from native bcrypt', async () => {
    const plain = 'CrossCompat#2026!';
    const legacyHash = await bcryptjs.hash(plain, 10);
    expect(legacyHash.startsWith('$2a$10$')).toBe(true);

    // Native bcrypt verifies legacy bcryptjs ($2a$) hashes seamlessly.
    await expect(comparePassword(plain, legacyHash)).resolves.toBe(true);
    await expect(comparePassword('Mismatch#2026!', legacyHash)).resolves.toBe(false);

    // Legacy bcryptjs also verifies native bcrypt ($2b$) hashes seamlessly.
    const nativeHash = await hashPassword(plain, 10);
    expect(nativeHash.startsWith('$2b$10$')).toBe(true);
    await expect(bcryptjs.compare(plain, nativeHash)).resolves.toBe(true);
    await expect(bcryptjs.compare('Mismatch#2026!', nativeHash)).resolves.toBe(false);
  });
});
