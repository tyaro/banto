/**
 * Client hooks. SvelteKit evaluates this module before it starts the router - before it reads the
 * URL and before it loads any layout or page. It has no hooks; it fixes what runs first.
 *
 * `setup.ts` has to be the first app module that runs, for two reasons:
 * - it imports `messageOverridesLoader.ts`, which takes `?banto-messages=` out of the URL. Once the
 *   router has read the URL it writes that URL back, parameter included.
 * - it sits on an import cycle (`setup` -> `resources/index` -> `resources/<name>` ->
 *   `<name>Admin` -> `setup`). Entered from a page instead, `resources/index.ts` reads a resource
 *   that does not exist yet ("Cannot access 'itemsResource' before initialization").
 *
 * The root layout imports `setup.ts` too, but that is not enough: since SvelteKit 3.5.3 the client
 * no longer waits for the root layout, so a page's modules can run first (PR #1306).
 */
import '#lib/banto/setup.js';
