import { createHash } from 'node:crypto';
import { globSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';
import { svelterust } from 'svelterust/vite';

// The version is a hash of the sources, so that the same sources give the same files in `build`.
function sourceVersion(): string {
  const root = fileURLToPath(new URL('.', import.meta.url));
  const hash = createHash('sha256');
  const files = globSync(['src/**/*.{svelte,ts,css,html}', 'public/*', 'package-lock.json'], { cwd: root });
  for (const file of files.sort()) hash.update(file).update(readFileSync(root + file));
  return hash.digest('hex').slice(0, 16);
}

export default defineConfig({
  plugins: [svelterust({ static: 'public', version: { name: sourceVersion() } })],
  server: { host: '127.0.0.1' },
});
