// Generates src/lib/api/schema.d.ts (types) from ../openapi.json. Run: `npm run gen:api`.
// `--check` writes nothing and exits 1 if the committed file is stale.
// Output must be byte-identical on every run: `just lint` fails if the committed file is stale.
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import openapiTS, { astToString } from 'openapi-typescript';
import { format, resolveConfig } from 'prettier';

const spec = new URL('../../openapi.json', import.meta.url);
const out = new URL('../src/lib/api/schema.d.ts', import.meta.url);

const header = `// GENERATED from openapi.json by \`npm run gen:api\` (\`just openapi\`). DO NOT EDIT BY HAND.\n\n`;
const ast = await openapiTS(JSON.parse(readFileSync(spec, 'utf8')));
const options = { ...(await resolveConfig(out.pathname)), filepath: out.pathname };
const generated = await format(header + astToString(ast), options);

if (process.argv.includes('--check')) {
	const current = existsSync(out) ? readFileSync(out, 'utf8') : '';
	if (current !== generated) {
		console.error('web/src/lib/api/schema.d.ts is out of date: run `just openapi`');
		process.exit(1);
	}
} else {
	writeFileSync(out, generated);
}
