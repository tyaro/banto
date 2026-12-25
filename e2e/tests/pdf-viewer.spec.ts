/**
 * `@banto/pdf-viewer-svelte` on the /ui-demo PdfViewer card, **under the real
 * CSP** (#1189 PR2, ADR-0041). The `chromium` project runs against
 * `banto-serve`, the only server here that sends the policy
 * (`banto_server::security_headers`): `script-src 'self'`, no `worker-src`, no
 * `'wasm-unsafe-eval'`. The demo / visual servers are vite and send no CSP, so
 * this spec could not prove anything there.
 *
 * What it pins down:
 * - the worker, the CMaps and the standard fonts come from the app's own origin
 *   (`/pdfjs/<pdf.js version>/`, emitted by the `pdfjsAssets()` plugin), and the
 *   page logs no CSP violation while it draws;
 * - the files exist only under the version folder, and a page whose pdf.js is of
 *   a version the server no longer has asks for a reload (it never gets the
 *   worker of another version); broken bytes keep the ordinary load error;
 * - the first page is drawn, page turning and zoom work;
 * - broken bytes and a missing file each show their notice;
 * - a CJK PDF that embeds no font shows its text, and does not without the CMaps;
 * - an answer that arrives after the dialog was closed, or after another PDF is
 *   shown, is dropped by the page (the generation check of the card).
 *
 * Own context and its own login - independent of smoke.spec.ts's shared page.
 * `pnpm scaffold` removes this file together with the card (every preset but full).
 */
import { expect, test, type Locator, type Page, type Route } from '@playwright/test';
import { loginAsFirstAdmin } from '../first-admin';

test.describe.configure({ mode: 'serial' });

/** The notice when the server no longer has this page's worker (the app was updated). */
const RELOAD =
	'PDF を開けません。アプリが更新された可能性があります。入力中の内容を保存してから、画面を再読み込みしてください。';

let page: Page;
/** Console messages about the Content Security Policy, since the last reset. */
let cspMessages: string[] = [];
/** URLs the page (and its workers) asked for, since the last reset. */
let requested: string[] = [];

/** Path of a pdf.js file: `/pdfjs/<version>/<name>` (the version folder of the installed pdfjs-dist). */
const pdfjsPath = (name: string): RegExp =>
	new RegExp(`^/pdfjs/\\d+\\.\\d+\\.\\d+[^/]*/${name.replace(/[.]/g, '\\.')}$`);
const requestedPaths = (): string[] => requested.map((url) => new URL(url).pathname);

const dialog = (): Locator => page.getByRole('dialog', { name: 'PDF の見本' });
const canvas = (): Locator => dialog().getByTestId('page-canvas');
const pageOf = (): Locator => dialog().getByTestId('page-of');

/** Pixels of the drawn page that are not (nearly) white. */
const ink = (): Promise<number> =>
	canvas().evaluate((el) => {
		const target = el as HTMLCanvasElement;
		const context = target.getContext('2d');
		if (!context || target.width === 0 || target.height === 0) return 0;
		const { data } = context.getImageData(0, 0, target.width, target.height);
		let count = 0;
		for (let i = 0; i < data.length; i += 4) {
			if (data[i + 3] !== 0 && (data[i] < 200 || data[i + 1] < 200 || data[i + 2] < 200)) count++;
		}
		return count;
	});

async function open(testId: string): Promise<void> {
	await page.getByTestId(testId).click();
	await expect(dialog()).toBeVisible();
}

async function close(): Promise<void> {
	await page.keyboard.press('Escape');
	await expect(dialog()).toHaveCount(0);
}

test.beforeAll(async ({ browser }) => {
	const context = await browser.newContext({ reducedMotion: 'reduce' });
	page = await context.newPage();
	page.on('console', (message) => {
		if (/content security policy/i.test(message.text())) cspMessages.push(message.text());
	});
	page.on('request', (request) => requested.push(request.url()));
	await loginAsFirstAdmin(page);
	const response = await page.goto('/ui-demo');
	// The policy this spec is about: the server's strict default, unchanged.
	const csp = response?.headers()['content-security-policy'] ?? '';
	expect(csp).toContain("script-src 'self' 'unsafe-inline'");
	expect(csp).toContain("default-src 'self'");
	expect(csp).not.toContain('worker-src');
	expect(csp).not.toContain('wasm-unsafe-eval');
	expect(csp).not.toContain('font-src');
	await expect(page.getByTestId('ui-demo-pdf-viewer')).toBeVisible();
});

test.beforeEach(() => {
	cspMessages = [];
	requested = [];
});

test.afterEach(async () => {
	expect(cspMessages).toEqual([]);
	// Everything is read from the app's own origin (no CDN).
	const origin = new URL(page.url()).origin;
	expect(requested.filter((url) => /^https?:/.test(url) && new URL(url).origin !== origin)).toEqual(
		[]
	);
	await page.unrouteAll({ behavior: 'ignoreErrors' });
	if ((await dialog().count()) > 0) await close();
});

test.afterAll(async () => {
	await page?.context().close();
});

test('draws the first page with the worker and the standard fonts from the same origin', async () => {
	await open('ui-demo-pdf-open-sample');
	await expect(pageOf()).toHaveText('1 / 2 ページ');
	await expect(canvas()).toBeVisible();
	await expect.poll(ink).toBeGreaterThan(5_000);

	// A real worker (not pdf.js's main-thread fallback), from `/pdfjs/<version>/`.
	expect(page.workers().map((worker) => new URL(worker.url()).pathname)).toContainEqual(
		expect.stringMatching(pdfjsPath('pdf.worker.min.mjs'))
	);
	// No font is embedded in the sample. Helvetica is drawn with a font of the device
	// (pdf.js's default); the ZapfDingbats marks need the file from standard_fonts/, which
	// pdf.js turns into a font in the page (`FontFace` from bytes: no `font-src` needed).
	await expect
		.poll(requestedPaths)
		.toContainEqual(expect.stringMatching(pdfjsPath('standard_fonts/FoxitDingbats.pfb')));
});

// The files sit in a folder named after the pdf.js version, so that a page loaded before the
// app was updated (old pdf.js code in memory) cannot be handed the new worker under the same
// URL - pdf.js refuses a worker of another version. It asks for its own version instead.
test('a page with another pdf.js version is asked to reload, not given a mismatched worker', async () => {
	// The server has the worker under the version folder only.
	await open('ui-demo-pdf-open-sample');
	await expect.poll(ink).toBeGreaterThan(5_000);
	const workerUrl = page
		.workers()
		.map((worker) => worker.url())
		.find((url) => pdfjsPath('pdf.worker.min.mjs').test(new URL(url).pathname));
	expect(workerUrl).toBeDefined();
	await close();
	const isScript = async (url: string): Promise<boolean> => {
		const response = await page.request.get(url);
		return response.ok() && /javascript/.test(response.headers()['content-type'] ?? '');
	};
	expect(await isScript(workerUrl!)).toBe(true);
	const stale = workerUrl!.replace(/\/pdfjs\/[^/]+\//, '/pdfjs/0.0.1/');
	expect(await isScript(stale)).toBe(false);
	expect(await isScript(workerUrl!.replace(/\/pdfjs\/[^/]+\//, '/pdfjs/'))).toBe(false);

	// The old page: its pdf.js asks for the folder of its own version, which the updated server
	// no longer has. Every request of this page for the pdf.js files gets what the server
	// answers for that folder.
	await page.route('**/pdfjs/**', async (route) => {
		const url = route
			.request()
			.url()
			.replace(/\/pdfjs\/[^/]+\//, '/pdfjs/0.0.1/');
		const response = await route.fetch({ url });
		await route.fulfill({ response });
	});
	// Here that is the SPA fallback: 200 with `index.html`.
	await open('ui-demo-pdf-open-sample');
	await expect(dialog().getByRole('alert')).toHaveText(RELOAD);
	await expect(canvas()).toBeHidden();
	await close();

	// The way out is a reload: the page then runs the pdf.js of the server's version and asks
	// for that folder. (Without one it keeps failing: pdf.js remembers that its worker could
	// not be set up.)
	await page.unrouteAll({ behavior: 'ignoreErrors' });
	await page.reload();
	await open('ui-demo-pdf-open-sample');
	await expect(pageOf()).toHaveText('1 / 2 ページ');
	await expect.poll(ink).toBeGreaterThan(5_000);
});

test('a worker the server answers 404 for is reported with the request to reload', async () => {
	// A server without an SPA fallback for its files.
	await page.route('**/pdfjs/*/pdf.worker.min.mjs', (route) =>
		route.fulfill({ status: 404, contentType: 'text/plain', body: 'not found' })
	);
	await open('ui-demo-pdf-open-sample');
	await expect(dialog().getByRole('alert')).toHaveText(RELOAD);
	await expect(canvas()).toBeHidden();
	await close();

	// pdf.js does not try its worker again in this page: the next test needs a new one.
	await page.unrouteAll({ behavior: 'ignoreErrors' });
	await page.reload();
});

test('turns the page, zooms, and reopens after closing', async () => {
	await open('ui-demo-pdf-open-sample');
	await expect(pageOf()).toHaveText('1 / 2 ページ');
	await expect.poll(ink).toBeGreaterThan(5_000);
	const first = await ink();

	await dialog().getByRole('button', { name: '次のページ' }).click();
	await expect(pageOf()).toHaveText('2 / 2 ページ');
	await expect(dialog().getByRole('button', { name: '次のページ' })).toBeDisabled();
	// Page 2 has far less ink than page 1 (a frame and two lines, no filled panel).
	await expect.poll(ink).toBeGreaterThan(1_000);
	await expect.poll(ink).toBeLessThan(first);

	const zoomLevel = dialog().getByTestId('zoom-level');
	await expect(zoomLevel).toHaveText('100%');
	const fitted = (await canvas().boundingBox())!.width;
	await dialog().getByRole('button', { name: '拡大' }).click();
	await expect(zoomLevel).toHaveText('125%');
	await expect
		.poll(async () => (await canvas().boundingBox())!.width)
		.toBeGreaterThan(fitted * 1.2);
	await dialog().getByRole('button', { name: '縮小' }).click();
	await dialog().getByRole('button', { name: '縮小' }).click();
	await expect(zoomLevel).toHaveText('75%');
	await expect.poll(async () => (await canvas().boundingBox())!.width).toBeLessThan(fitted * 0.8);
	await dialog().getByRole('button', { name: '幅に合わせる' }).click();
	await expect(zoomLevel).toHaveText('100%');

	await dialog().getByRole('button', { name: '前のページ' }).click();
	await expect(pageOf()).toHaveText('1 / 2 ページ');

	await close();
	await open('ui-demo-pdf-open-sample');
	await expect(pageOf()).toHaveText('1 / 2 ページ');
	await expect.poll(ink).toBeGreaterThan(5_000);
});

test('broken bytes and a missing file each show their notice', async () => {
	await page.route('**/ui-demo/pdf/sample.pdf', (route) =>
		route.fulfill({
			status: 200,
			contentType: 'application/octet-stream',
			body: Buffer.from('this is not a PDF at all')
		})
	);
	await open('ui-demo-pdf-open-sample');
	await expect(dialog().getByRole('alert')).toHaveText(
		'PDF を開けません。ファイルが壊れているか、PDF ではありません。'
	);
	await expect(canvas()).toBeHidden();
	await close();

	await open('ui-demo-pdf-open-missing');
	await expect(dialog().getByRole('alert')).toHaveText('この PDF はありません。');
	await expect(dialog().getByTestId('page-canvas')).toHaveCount(0);
});

test('shows the text of a CJK PDF that embeds no font, and needs the CMaps for it', async () => {
	await open('ui-demo-pdf-open-cjk');
	await expect(pageOf()).toHaveText('1 / 1 ページ');
	// The page holds nothing but text, so any ink is glyphs.
	await expect.poll(ink).toBeGreaterThan(2_000);
	expect(requestedPaths()).toContainEqual(
		expect.stringMatching(pdfjsPath('cmaps/UniJIS-UTF16-H.bcmap'))
	);
	await close();

	// Without the CMaps the character codes cannot be read: no glyph is drawn.
	await page.route('**/pdfjs/*/cmaps/**', (route) => route.abort());
	await open('ui-demo-pdf-open-cjk');
	await expect(pageOf()).toHaveText('1 / 1 ページ');
	// The page is drawn (the canvas is shown only once a page is on it) - and blank.
	await expect(canvas()).toBeVisible();
	await expect(dialog().getByRole('status')).toHaveCount(0);
	expect(await ink()).toBe(0);
});

test('drops an answer that arrives after the dialog closed or another PDF is shown', async () => {
	let held: Route | undefined;
	await page.route('**/ui-demo/pdf/sample.pdf', (route) => {
		held = route;
	});

	// Closed while loading: the late answer must not reopen or fill the dialog.
	await open('ui-demo-pdf-open-sample');
	await expect(dialog().getByRole('status')).toHaveText('読み込み中…');
	await expect.poll(() => held !== undefined).toBe(true);
	await close();
	let answered = page.waitForEvent('requestfinished', (request) =>
		request.url().endsWith('/ui-demo/pdf/sample.pdf')
	);
	await held!.continue();
	await answered;
	await expect(dialog()).toHaveCount(0);

	// A (held) then B: B is shown, and A's answer does not replace it.
	held = undefined;
	await open('ui-demo-pdf-open-sample');
	await expect.poll(() => held !== undefined).toBe(true);
	await close();
	await open('ui-demo-pdf-open-cjk');
	await expect(pageOf()).toHaveText('1 / 1 ページ');
	answered = page.waitForEvent('requestfinished', (request) =>
		request.url().endsWith('/ui-demo/pdf/sample.pdf')
	);
	await held!.continue();
	await answered;
	// Give a wrongly accepted answer time to show: the sample has 2 pages.
	await page.waitForTimeout(500);
	await expect(pageOf()).toHaveText('1 / 1 ページ');
});
