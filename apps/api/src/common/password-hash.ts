import bcryptjs from 'bcryptjs';

export type PasswordHashEngine = 'native-bcrypt' | 'bcryptjs';

interface PasswordHasherModule {
  hash(data: string, saltOrRounds: number): Promise<string>;
  compare(data: string, encrypted: string): Promise<boolean>;
}

function loadPasswordHashEngine(): { engine: PasswordHashEngine; impl: PasswordHasherModule } {
  try {
    const nativeBcrypt = require('bcrypt') as Partial<PasswordHasherModule>;
    if (typeof nativeBcrypt?.hash === 'function' && typeof nativeBcrypt?.compare === 'function') {
      return {
        engine: 'native-bcrypt',
        impl: {
          hash: (plain: string, rounds: number) => nativeBcrypt.hash!(plain, rounds),
          compare: (plain: string, hash: string) => nativeBcrypt.compare!(plain, hash)
        }
      };
    }
  } catch {
    return { engine: 'bcryptjs', impl: bcryptjs };
  }
  return { engine: 'bcryptjs', impl: bcryptjs };
}

const activeEngine = loadPasswordHashEngine();

export function getActivePasswordHashEngine(): PasswordHashEngine {
  return activeEngine.engine;
}

export function hashPassword(plain: string, rounds = 10): Promise<string> {
  return activeEngine.impl.hash(plain, rounds);
}

export function comparePassword(plain: string, hash: string): Promise<boolean> {
  return activeEngine.impl.compare(plain, hash);
}
