import { defineConfig } from 'vitest/config';
import { buildIdentityFrom } from './src/build-identity.ts';

// Vite executes its config in Node; only these explicit inputs enter the browser bundle.
declare const process: { readonly env: Readonly<Record<string, string | undefined>> };

export default defineConfig({
  base: './',
  define: {
    __ASTER_BUILD_IDENTITY__: JSON.stringify(buildIdentityFrom(
      process.env.ASTER_PACKAGE_SOURCE_REVISION,
      process.env.ASTER_PACKAGE_CLASSIFICATION,
    )),
  },
  server: { host: '127.0.0.1', port: 5173, strictPort: true },
  clearScreen: false,
  test: { environment: 'jsdom', include: ['src/**/*.test.ts', 'src/**/*.test.tsx'] },
});
