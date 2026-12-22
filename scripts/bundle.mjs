// Bundles an app with Metro and compiles it to Hermes bytecode.
//
//   node scripts/bundle.mjs <app folder>
//
// Writes dist/main.js and dist/main.hbc in the app folder.

import { execFileSync } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';

const app = path.resolve(process.argv[2] ?? '.');
const require = createRequire(path.join(app, 'package.json'));
const Metro = require('metro');

const out = path.join(app, 'dist');
mkdirSync(out, { recursive: true });
const script = path.join(out, 'main.js');

const config = await Metro.loadConfig({ config: path.join(app, 'metro.config.cjs') });
await Metro.runBuild(config, {
  entry: 'src/index.tsx',
  out: script,
  dev: false,
  minify: false,
  platform: 'android',
});

const compiler = path.dirname(require.resolve('hermes-compiler/package.json'));
const folder = { linux: 'linux64-bin', darwin: 'osx-bin', win32: 'win64-bin' }[process.platform];
const hermesc = path.join(compiler, 'hermesc', folder, 'hermesc');
// -w: hermesc would warn about every global that ferrous-native/setup defines.
execFileSync(
  hermesc,
  ['-O', '-w', '-emit-binary', '-out', path.join(out, 'main.hbc'), script],
  { stdio: 'inherit' },
);
