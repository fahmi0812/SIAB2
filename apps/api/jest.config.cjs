module.exports = {
  testEnvironment: 'node',
  rootDir: '.',
  testMatch: ['<rootDir>/src/**/*.spec.ts'],
  moduleFileExtensions: ['ts', 'js', 'mjs', 'cjs', 'json'],
  transform: {
    '^.+\\.[cm]?[jt]sx?$': [
      '@swc/jest',
      {
        jsc: {
          parser: {
            syntax: 'typescript',
            decorators: true
          },
          transform: {
            legacyDecorator: true,
            decoratorMetadata: true
          },
          target: 'es2021'
        },
        module: {
          type: 'commonjs'
        }
      }
    ]
  },
  transformIgnorePatterns: ['/node_modules/(?!(@nestjs|uuid|pdfkit|fontkit|linebreak|png-js|unicode-properties|unicode-trie|brotli|dfa|restructure|fflate|@noble)/)'],
  moduleNameMapper: {
    '^@prisma/client$': '<rootDir>/node_modules/@prisma/client'
  },
  clearMocks: true
};
