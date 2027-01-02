import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';
import { configDefaults } from 'vitest/config';

// Separate from vite.config.ts (used by `vite dev`/`build`) - deliberately
// minimal, mirroring the `packages/*` unit-test configs (spec §9: Vitest for
// logic-layer tests). Only `sveltekit()` is needed here: it provides the
// `$app/*` modules the `.svelte.ts` store modules under test import (`#lib/*`
// is plain package.json `imports` since SvelteKit 3, e.g.
// `systemInfoStore.svelte.ts` -> `#lib/banto/systemAdmin.js`),
// and (via its bundled vite-plugin-svelte) compiles `.svelte.ts` runes
// sources. The app config's `paraglideVitePlugin`/`tailwindcss` plugins are
// irrelevant to these node-environment logic tests and only add overhead.
//
// Two projects: `*.dom.test.ts` mounts a component, so it runs in jsdom with
// Svelte's `browser` build. Everything else stays in `node`, where a component
// is rendered with `svelte/server`.
const DOM_TESTS = 'src/**/*.dom.test.ts';

export default defineConfig({
	plugins: [sveltekit()],
	test: {
		// themeLab.test.ts reads banto.css and banto-control-room.css with ?raw; vitest empties CSS it does not process.
		css: { include: [/theme\/src\/css\/banto(-control-room)?\.css/] },
		projects: [
			{
				extends: true,
				test: {
					name: 'unit',
					environment: 'node',
					exclude: [...configDefaults.exclude, DOM_TESTS]
				}
			},
			{
				extends: true,
				resolve: { conditions: ['browser'] },
				test: { name: 'dom', environment: 'jsdom', include: [DOM_TESTS] }
			}
		]
	}
});
