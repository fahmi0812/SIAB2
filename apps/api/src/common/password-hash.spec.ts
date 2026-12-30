import bcryptjs from 'bcryptjs';
import { comparePassword, getActivePasswordHashEngine, hashPassword } from './password-hash';

// bcryptjs 2.x emitted $2a$ hashes; keep a fixture so native bcrypt still verifies stored credentials.
const LEGACY_BCRYPTJS_2A_HASH = '$2a$10$QFOa.qW0e912hQAf.tt8VezSr.YTj4sB93K1LbbJAQz0O9cGUAGrW';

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

  it('cross-verifies legacy $2a$ hashes and bcryptjs 3 $2b$ hashes with native bcrypt', async () => {
    const plain = 'CrossCompat#2026!';
    expect(LEGACY_BCRYPTJS_2A_HASH.startsWith('$2a$10$')).toBe(true);

    // Native bcrypt verifies legacy bcryptjs ($2a$) hashes seamlessly.
    await expect(comparePassword(plain, LEGACY_BCRYPTJS_2A_HASH)).resolves.toBe(true);
    await expect(comparePassword('Mismatch#2026!', LEGACY_BCRYPTJS_2A_HASH)).resolves.toBe(false);
    await expect(bcryptjs.compare(plain, LEGACY_BCRYPTJS_2A_HASH)).resolves.toBe(true);

    // bcryptjs 3 emits $2b$ hashes that native bcrypt still verifies.
    const bcryptjsHash = await bcryptjs.hash(plain, 10);
    expect(bcryptjsHash.startsWith('$2b$10$')).toBe(true);
    await expect(comparePassword(plain, bcryptjsHash)).resolves.toBe(true);
    await expect(comparePassword('Mismatch#2026!', bcryptjsHash)).resolves.toBe(false);

    // bcryptjs also verifies native bcrypt ($2b$) hashes seamlessly.
    const nativeHash = await hashPassword(plain, 10);
    expect(nativeHash.startsWith('$2b$10$')).toBe(true);
    await expect(bcryptjs.compare(plain, nativeHash)).resolves.toBe(true);
    await expect(bcryptjs.compare('Mismatch#2026!', nativeHash)).resolves.toBe(false);
  });
});
