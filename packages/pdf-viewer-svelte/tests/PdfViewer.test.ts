// @vitest-environment jsdom
import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import PdfViewer from '../src/PdfViewer.svelte';

/**
 * pdf.js is replaced: these tests are about what the component does with the
 * document's life (open / destroy / drop overtaken work), not about parsing.
 * Real PDFs under the real CSP are the browser e2e's job.
 */

interface Deferred<T> {
	promise: Promise<T>;
	resolve(value: T): void;
	reject(error: unknown): void;
}
function deferred<T>(): Deferred<T> {
	let resolve!: (value: T) => void;
	let reject!: (error: unknown) => void;
	const promise = new Promise<T>((res, rej) => {
		resolve = res;
		reject = rej;
	});
	return { promise, resolve, reject };
}

interface FakeRender {
	doc: string;
	page: number;
	scale: number;
	gate: Deferred<void>;
	cancel: ReturnType<typeof vi.fn>;
}

interface FakeTask {
	params: Record<string, unknown>;
	promise: Promise<unknown>;
	open(name: string, numPages: number): void;
	fail(error: unknown): void;
	destroy: ReturnType<typeof vi.fn>;
}

const pdfjs = vi.hoisted(() => ({
	tasks: [] as unknown[],
	renders: [] as unknown[],
	workerSrc: '',
	/** When true, renders wait for `gate.resolve()` instead of finishing at once. */
	holdRenders: false
}));
const tasks = pdfjs.tasks as FakeTask[];
const renders = pdfjs.renders as FakeRender[];

vi.mock('pdfjs-dist', () => ({
	GlobalWorkerOptions: {
		set workerSrc(value: string) {
			pdfjs.workerSrc = value;
		}
	},
	getDocument(params: Record<string, unknown>) {
		const opening = deferred<unknown>();
		const task: FakeTask = {
			params,
			promise: opening.promise,
			open(name, numPages) {
				opening.resolve({
					numPages,
					async getPage(page: number) {
						return {
							getViewport: ({ scale }: { scale: number }) => ({
								scale,
								width: 600 * scale,
								height: 800 * scale
							}),
							render({
								canvas,
								viewport
							}: {
								canvas: HTMLCanvasElement;
								viewport: { scale: number };
							}) {
								// Mark the buffer so the test can tell which document and page reached the screen.
								canvas.dataset.doc = name;
								canvas.dataset.page = String(page);
								const gate = deferred<void>();
								if (!pdfjs.holdRenders) gate.resolve();
								const entry: FakeRender = {
									doc: name,
									page,
									scale: viewport.scale,
									gate,
									cancel: vi.fn()
								};
								pdfjs.renders.push(entry);
								return { promise: gate.promise, cancel: entry.cancel };
							}
						};
					}
				});
			},
			fail: (error) => opening.reject(error),
			destroy: vi.fn(async () => {
				// Like pdf.js: destroying a task that is still opening rejects its promise.
				opening.reject(new Error('destroyed'));
			})
		};
		pdfjs.tasks.push(task);
		return task;
	}
}));

/** What the server answers for `workerSrc` after a failed open. */
let fetched = vi.fn<typeof fetch>();
function workerAnswers(status: number, type: string): void {
	fetched = vi.fn<typeof fetch>(
		async () => new Response('', { status, headers: { 'content-type': type } })
	);
}

/** What was copied onto the visible canvas, as "<doc>:<page>". */
let drawn: string[] = [];
let width = 600;
let resizeCallbacks: Array<() => void> = [];

beforeEach(() => {
	tasks.length = 0;
	renders.length = 0;
	pdfjs.workerSrc = '';
	pdfjs.holdRenders = false;
	drawn = [];
	// No test reaches the network: the worker is served unless a test says otherwise.
	workerAnswers(200, 'text/javascript');
	width = 600;
	resizeCallbacks = [];
	// jsdom has no layout and no canvas: give the viewport a width and the canvas a context.
	vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockImplementation(() => width);
	vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockImplementation((() => ({
		drawImage(source: HTMLCanvasElement) {
			drawn.push(`${source.dataset.doc}:${source.dataset.page}`);
		}
	})) as unknown as HTMLCanvasElement['getContext']);
	vi.stubGlobal('fetch', (...args: Parameters<typeof fetch>) => fetched(...args));
	vi.stubGlobal(
		'ResizeObserver',
		class {
			constructor(callback: () => void) {
				resizeCallbacks.push(callback);
			}
			observe() {}
			disconnect() {}
		}
	);
});

afterEach(() => {
	vi.restoreAllMocks();
	vi.unstubAllGlobals();
});

const bytes = (...values: number[]) => new Uint8Array(values).buffer;
const props = (data: ArrayBuffer | null, extra: Record<string, unknown> = {}) => ({
	data,
	workerSrc: '/pdfjs/pdf.worker.min.mjs',
	...extra
});
const button = (name: string) => screen.getByRole('button', { name }) as HTMLButtonElement;
/** A button at its end: it can be focused, a press does nothing. */
const atEnd = (name: string) => button(name).getAttribute('aria-disabled') === 'true';
const pageOf = () => screen.getByTestId('page-of').textContent?.trim();
const taskCount = (n: number) => vi.waitFor(() => expect(tasks).toHaveLength(n));

describe('PdfViewer', () => {
	it('opens the bytes and draws the first page', async () => {
		const data = bytes(1, 2, 3);
		const onload = vi.fn();
		render(
			PdfViewer,
			props(data, { cMapUrl: '/pdfjs/cmaps', standardFontDataUrl: '/pdfjs/fonts/', onload })
		);
		expect(screen.getByRole('status').textContent).toBe('読み込み中…');
		await taskCount(1);
		tasks[0].open('A', 3);

		await vi.waitFor(() => expect(drawn).toEqual(['A:1']));
		expect(pageOf()).toBe('1 / 3 ページ');
		expect(screen.queryByRole('status')).toBeNull();
		expect(onload).toHaveBeenCalledWith({ pageCount: 3 });
		expect(screen.getByRole('img').getAttribute('aria-label')).toBe(
			'PDF の 1 ページ目（全 3 ページ）'
		);

		// The URLs come from the caller; folders get their trailing slash; wasm stays off without a URL.
		expect(pdfjs.workerSrc).toBe('/pdfjs/pdf.worker.min.mjs');
		expect(tasks[0].params).toMatchObject({
			cMapUrl: '/pdfjs/cmaps/',
			cMapPacked: true,
			standardFontDataUrl: '/pdfjs/fonts/',
			useWasm: false
		});
		// pdf.js gets a copy, so the caller's buffer is not the one it takes ownership of.
		const given = tasks[0].params.data as Uint8Array;
		expect(Array.from(given)).toEqual([1, 2, 3]);
		expect(given.buffer).not.toBe(data);
	});

	it('turns pages and stops at both ends', async () => {
		render(PdfViewer, props(bytes(1)));
		await taskCount(1);
		tasks[0].open('A', 2);
		await vi.waitFor(() => expect(drawn).toEqual(['A:1']));
		expect(atEnd('前のページ')).toBe(true);
		expect(atEnd('次のページ')).toBe(false);

		button('次のページ').focus();
		await fireEvent.click(button('次のページ'));
		await vi.waitFor(() => expect(drawn).toEqual(['A:1', 'A:2']));
		expect(pageOf()).toBe('2 / 2 ページ');
		expect(atEnd('次のページ')).toBe(true);
		// The press that reached the last page keeps the focus (#1355), and another does nothing.
		expect(button('次のページ').disabled).toBe(false);
		expect(document.activeElement).toBe(button('次のページ'));
		await fireEvent.click(button('次のページ'));
		expect(pageOf()).toBe('2 / 2 ページ');

		await fireEvent.click(button('前のページ'));
		await vi.waitFor(() => expect(drawn).toEqual(['A:1', 'A:2', 'A:1']));
	});

	it('zooms in steps relative to the fitted width and returns to fit-to-width', async () => {
		render(PdfViewer, props(bytes(1)));
		await taskCount(1);
		tasks[0].open('A', 1);
		// Page 600pt wide in a 600px place: fit-to-width is scale 1.
		await vi.waitFor(() => expect(renders.map((r) => r.scale)).toEqual([1]));
		expect(screen.getByTestId('zoom-level').textContent?.trim()).toBe('100%');
		expect(button('幅に合わせる').getAttribute('aria-pressed')).toBe('true');

		await fireEvent.click(button('拡大'));
		await vi.waitFor(() => expect(renders.map((r) => r.scale)).toEqual([1, 1.25]));
		expect(screen.getByTestId('zoom-level').textContent?.trim()).toBe('125%');
		expect(button('幅に合わせる').getAttribute('aria-pressed')).toBe('false');
		expect((screen.getByTestId('page-canvas') as HTMLCanvasElement).style.width).toBe('750px');

		await fireEvent.click(button('幅に合わせる'));
		await vi.waitFor(() => expect(renders.map((r) => r.scale)).toEqual([1, 1.25, 1]));

		await fireEvent.click(button('縮小'));
		await fireEvent.click(button('縮小'));
		await vi.waitFor(() => expect(renders.at(-1)?.scale).toBe(0.5));
		expect(atEnd('縮小')).toBe(true);
	});

	it('writes nothing back to the caller when a button at its end is pressed', async () => {
		const written: unknown[] = [];
		render(PdfViewer, {
			...props(bytes(1)),
			// What `bind:page` / `bind:zoom` compile to. Both are beyond the end and shown clamped.
			get page() {
				return 999;
			},
			set page(value: number) {
				written.push(['page', value]);
			},
			get zoom() {
				return 3.2;
			},
			set zoom(value: number) {
				written.push(['zoom', value]);
			}
		});
		await taskCount(1);
		tasks[0].open('A', 2);
		await vi.waitFor(() => expect(drawn).not.toEqual([]));
		expect(atEnd('次のページ')).toBe(true);
		expect(atEnd('拡大')).toBe(true);
		written.length = 0;
		await fireEvent.click(button('次のページ'));
		await fireEvent.click(button('拡大'));
		expect(written).toEqual([]);
		await fireEvent.click(button('前のページ'));
		await fireEvent.click(button('縮小'));
		expect(written).toEqual([
			['page', 1],
			['zoom', expect.any(Number)]
		]);
	});

	it('draws at the device pixel ratio and redraws when its width changes', async () => {
		vi.stubGlobal('devicePixelRatio', 2);
		render(PdfViewer, props(bytes(1)));
		await taskCount(1);
		tasks[0].open('A', 1);
		await vi.waitFor(() => expect(renders.map((r) => r.scale)).toEqual([2]));
		const canvas = screen.getByTestId('page-canvas') as HTMLCanvasElement;
		expect(canvas.width).toBe(1200);
		expect(canvas.style.width).toBe('600px');

		width = 300;
		for (const notify of resizeCallbacks) notify();
		await vi.waitFor(() => expect(renders.map((r) => r.scale)).toEqual([2, 1]));
		expect(canvas.width).toBe(600);
		expect(canvas.style.width).toBe('300px');
	});

	it('closes the previous document when the data is replaced, cleared or unmounted', async () => {
		const view = render(PdfViewer, props(bytes(1)));
		await taskCount(1);
		tasks[0].open('A', 5);
		await vi.waitFor(() => expect(drawn).toEqual(['A:1']));
		await fireEvent.click(button('次のページ'));
		await vi.waitFor(() => expect(drawn).toEqual(['A:1', 'A:2']));
		expect(tasks[0].destroy).not.toHaveBeenCalled();

		await view.rerender(props(bytes(2)));
		expect(tasks[0].destroy).toHaveBeenCalledOnce();
		await taskCount(2);
		tasks[1].open('B', 4);
		// The new document starts at its first page.
		await vi.waitFor(() => expect(drawn).toEqual(['A:1', 'A:2', 'B:1']));
		expect(pageOf()).toBe('1 / 4 ページ');

		await view.rerender(props(null));
		expect(tasks[1].destroy).toHaveBeenCalledOnce();
		expect(screen.queryByRole('img')).toBeNull();
		expect(pageOf()).toBe('');
		expect(button('次のページ').disabled).toBe(true);

		await view.rerender(props(bytes(3)));
		await taskCount(3);
		tasks[2].open('C', 1);
		await vi.waitFor(() => expect(drawn.at(-1)).toBe('C:1'));
		view.unmount();
		expect(tasks[2].destroy).toHaveBeenCalledOnce();
	});

	it('does not draw a document whose load was overtaken', async () => {
		const onload = vi.fn();
		const onerror = vi.fn();
		const view = render(PdfViewer, props(bytes(1), { onload, onerror }));
		await taskCount(1);
		// A is still opening when B replaces it.
		await view.rerender(props(bytes(2), { onload, onerror }));
		await taskCount(2);
		expect(tasks[0].destroy).toHaveBeenCalledOnce();

		tasks[1].open('B', 2);
		await vi.waitFor(() => expect(drawn).toEqual(['B:1']));
		// A answers late (a real task would reject after destroy; resolving is the worse case).
		tasks[0].open('A', 9);
		await new Promise((resolve) => setTimeout(resolve, 20));

		expect(drawn).toEqual(['B:1']);
		expect(pageOf()).toBe('1 / 2 ページ');
		expect(onload).toHaveBeenCalledExactlyOnceWith({ pageCount: 2 });
		// The rejection from destroying A is not reported as a broken file.
		expect(onerror).not.toHaveBeenCalled();
		expect(screen.queryByRole('alert')).toBeNull();
	});

	it('does not draw a page whose render was overtaken', async () => {
		pdfjs.holdRenders = true;
		render(PdfViewer, props(bytes(1)));
		await taskCount(1);
		tasks[0].open('A', 3);
		await vi.waitFor(() => expect(renders).toHaveLength(1));

		// Page 1 is still rendering when the user moves on.
		await fireEvent.click(button('次のページ'));
		await vi.waitFor(() => expect(renders).toHaveLength(2));
		expect(renders[0].cancel).toHaveBeenCalledOnce();

		renders[1].gate.resolve();
		await vi.waitFor(() => expect(drawn).toEqual(['A:2']));
		// The slow page finishes after all: it must not replace page 2.
		renders[0].gate.resolve();
		await new Promise((resolve) => setTimeout(resolve, 20));
		expect(drawn).toEqual(['A:2']);
		expect(screen.queryByRole('alert')).toBeNull();
	});

	it('says so when the data cannot be opened', async () => {
		const onerror = vi.fn();
		const view = render(PdfViewer, props(bytes(0, 0), { onerror }));
		await taskCount(1);
		const error = new Error('Invalid PDF structure.');
		tasks[0].fail(error);

		const alert = await screen.findByRole('alert');
		expect(alert.textContent).toBe(
			'PDF を開けません。ファイルが壊れているか、PDF ではありません。'
		);
		expect(onerror).toHaveBeenCalledExactlyOnceWith({ kind: 'open', error });
		expect(drawn).toEqual([]);
		expect(screen.queryByRole('img')).toBeNull();
		for (const name of ['前のページ', '次のページ', '拡大', '縮小', '幅に合わせる'])
			expect(button(name).disabled).toBe(true);

		// A good file afterwards clears the notice.
		await view.rerender(props(bytes(1), { onerror }));
		await taskCount(2);
		tasks[1].open('B', 1);
		await vi.waitFor(() => expect(drawn).toEqual(['B:1']));
		expect(screen.queryByRole('alert')).toBeNull();
	});

	it('says so when a page cannot be drawn, and recovers on another page', async () => {
		pdfjs.holdRenders = true;
		const onerror = vi.fn();
		render(PdfViewer, props(bytes(1), { onerror }));
		await taskCount(1);
		tasks[0].open('A', 2);
		await vi.waitFor(() => expect(renders).toHaveLength(1));
		const error = new Error('bad page');
		renders[0].gate.reject(error);

		const alert = await screen.findByRole('alert');
		expect(alert.textContent).toBe('このページを表示できません。');
		expect(onerror).toHaveBeenCalledExactlyOnceWith({ kind: 'render', error });

		await fireEvent.click(button('次のページ'));
		await vi.waitFor(() => expect(renders).toHaveLength(2));
		renders[1].gate.resolve();
		await vi.waitFor(() => expect(drawn).toEqual(['A:2']));
		expect(screen.queryByRole('alert')).toBeNull();
	});

	it('says loading until the first page is drawn', async () => {
		pdfjs.holdRenders = true;
		render(PdfViewer, props(bytes(1)));
		await taskCount(1);
		tasks[0].open('A', 2);
		await vi.waitFor(() => expect(renders).toHaveLength(1));
		// The document is open but nothing is drawn yet: still "loading", not a blank viewer.
		expect(screen.getByRole('status').textContent).toContain('読み込み中');

		renders[0].gate.resolve();
		await vi.waitFor(() => expect(drawn).toEqual(['A:1']));
		await vi.waitFor(() => expect(screen.queryByRole('status')).toBeNull());
	});

	it('says loading instead of the old failure while drawing again after an error', async () => {
		pdfjs.holdRenders = true;
		render(PdfViewer, props(bytes(1)));
		await taskCount(1);
		tasks[0].open('A', 2);
		await vi.waitFor(() => expect(renders).toHaveLength(1));
		renders[0].gate.reject(new Error('bad page'));
		await screen.findByRole('alert');

		await fireEvent.click(button('次のページ'));
		await vi.waitFor(() => expect(renders).toHaveLength(2));
		expect(screen.queryByRole('alert')).toBeNull();
		expect(screen.getByRole('status').textContent).toContain('読み込み中');

		renders[1].gate.resolve();
		await vi.waitFor(() => expect(drawn).toEqual(['A:2']));
		await vi.waitFor(() => expect(screen.queryByRole('status')).toBeNull());
	});

	it('does not label the old page with the new number while the new page is drawn', async () => {
		render(PdfViewer, props(bytes(1)));
		await taskCount(1);
		tasks[0].open('A', 2);
		await vi.waitFor(() => expect(drawn).toEqual(['A:1']));
		pdfjs.holdRenders = true;

		await fireEvent.click(button('次のページ'));
		await vi.waitFor(() => expect(renders).toHaveLength(2));
		// Page 1 is still on the canvas, so the image still says page 1.
		expect(drawn).toEqual(['A:1']);
		const image = screen.getByRole('img', { hidden: true });
		expect(image.getAttribute('aria-label')).toBe('PDF の 1 ページ目（全 2 ページ）');
		// The old picture is not shown under the new number, and the wait is announced.
		expect(image.style.visibility).toBe('hidden');
		expect(screen.getByRole('status').textContent).toContain('読み込み中');

		renders[1].gate.resolve();
		await vi.waitFor(() => expect(drawn).toEqual(['A:1', 'A:2']));
		await vi.waitFor(() =>
			expect(screen.getByRole('img').getAttribute('aria-label')).toBe(
				'PDF の 2 ページ目（全 2 ページ）'
			)
		);
		expect(screen.getByRole('img').style.visibility).toBe('');
		expect(screen.queryByRole('status')).toBeNull();
	});

	it('keeps the picture while the same page is redrawn at another zoom', async () => {
		render(PdfViewer, props(bytes(1)));
		await taskCount(1);
		tasks[0].open('A', 2);
		await vi.waitFor(() => expect(drawn).toEqual(['A:1']));
		pdfjs.holdRenders = true;

		await fireEvent.click(button('拡大'));
		await vi.waitFor(() => expect(renders).toHaveLength(2));
		expect(screen.getByRole('img').style.visibility).toBe('');
		expect(screen.queryByRole('status')).toBeNull();
	});

	it('starts another page at the top but keeps the place on a zoom of the same page', async () => {
		const { container } = render(PdfViewer, props(bytes(1)));
		await taskCount(1);
		tasks[0].open('A', 3);
		await vi.waitFor(() => expect(drawn).toEqual(['A:1']));
		const viewport = container.querySelector('.viewport') as HTMLDivElement;

		viewport.scrollTop = 500;
		viewport.scrollLeft = 40;
		await fireEvent.click(button('拡大'));
		await vi.waitFor(() => expect(renders).toHaveLength(2));
		expect([viewport.scrollTop, viewport.scrollLeft]).toEqual([500, 40]);

		await fireEvent.click(button('次のページ'));
		await vi.waitFor(() => expect([viewport.scrollTop, viewport.scrollLeft]).toEqual([0, 0]));
	});

	it('hides the old picture when the next page fails to draw', async () => {
		render(PdfViewer, props(bytes(1)));
		await taskCount(1);
		tasks[0].open('A', 2);
		await vi.waitFor(() => expect(drawn).toEqual(['A:1']));
		expect(screen.getByRole('img').getAttribute('aria-label')).toContain('1 ページ目');
		pdfjs.holdRenders = true;

		await fireEvent.click(button('次のページ'));
		await vi.waitFor(() => expect(renders).toHaveLength(2));
		renders[1].gate.reject(new Error('bad page'));

		await screen.findByRole('alert');
		// No picture is left to be read as page 2 (or as an unlabeled page 1).
		expect(screen.getByTestId('page-canvas').parentElement?.hidden).toBe(true);
		expect(screen.getByTestId('page-canvas').parentElement?.hasAttribute('aria-label')).toBe(false);
		expect(pageOf()).toBe('2 / 2 ページ');
	});

	it('reports an error when there is no 2D context to draw with', async () => {
		vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockImplementation(() => null);
		const onerror = vi.fn();
		render(PdfViewer, props(bytes(1), { onerror }));
		await taskCount(1);
		tasks[0].open('A', 1);

		const alert = await screen.findByRole('alert');
		expect(alert.textContent).toBe('このページを表示できません。');
		expect(onerror).toHaveBeenCalledOnce();
		expect(onerror.mock.calls[0][0]).toMatchObject({ kind: 'render' });
		expect(screen.getByTestId('page-canvas').parentElement?.hidden).toBe(true);
	});

	it('takes its wording from the messages prop', async () => {
		render(
			PdfViewer,
			props(bytes(1), {
				messages: {
					nextPage: () => 'Next page',
					pageOf: (page: number, count: number) => `Page ${page} of ${count}`,
					loading: () => 'Loading'
				}
			})
		);
		expect(screen.getByRole('status').textContent).toBe('Loading');
		await taskCount(1);
		tasks[0].open('A', 2);
		await vi.waitFor(() => expect(pageOf()).toBe('Page 1 of 2'));
		expect(button('Next page')).toBeTruthy();
		// Keys that were not passed keep the Japanese default.
		expect(button('前のページ')).toBeTruthy();
	});

	const GENERAL = 'PDF を開けません。ファイルが壊れているか、PDF ではありません。';
	const RELOAD =
		'PDF を開けません。アプリが更新された可能性があります。入力中の内容を保存してから、画面を再読み込みしてください。';
	const workerFailure = () => new Error('Setting up fake worker failed: "x".');
	const alertText = async () => (await screen.findByRole('alert')).textContent?.trim();

	it.each([
		['a 404', 404, 'text/plain'],
		['the SPA page instead', 200, 'text/html; charset=utf-8']
	])('asks for a reload when the worker is gone (%s)', async (_name, status, type) => {
		workerAnswers(status, type);
		const onerror = vi.fn();
		render(PdfViewer, props(bytes(1), { onerror }));
		await taskCount(1);
		const error = workerFailure();
		tasks[0].fail(error);

		expect(await alertText()).toBe(RELOAD);
		expect(screen.getAllByRole('alert')).toHaveLength(1);
		expect(fetched.mock.calls[0][0]).toBe('/pdfjs/pdf.worker.min.mjs');
		expect(onerror).toHaveBeenCalledExactlyOnceWith({ kind: 'open', error });
	});

	it('keeps the ordinary notice when the server cannot be reached', async () => {
		fetched = vi.fn<typeof fetch>(async () => {
			throw new TypeError('Failed to fetch');
		});
		render(PdfViewer, props(bytes(1)));
		await taskCount(1);
		tasks[0].fail(workerFailure());
		expect(await alertText()).toBe(GENERAL);
	});

	it.each(['InvalidPDFException', 'PasswordException'])(
		'does not ask for a reload for %s, and asks the server nothing',
		async (name) => {
			// Even if the worker is gone meanwhile (this one ran from the cache).
			workerAnswers(404, 'text/plain');
			render(PdfViewer, props(bytes(1)));
			await taskCount(1);
			tasks[0].fail(Object.assign(new Error('x'), { name }));
			expect(await alertText()).toBe(GENERAL);
			expect(fetched).not.toHaveBeenCalled();
		}
	);

	it('asks the server nothing when the document opens', async () => {
		render(PdfViewer, props(bytes(1)));
		await taskCount(1);
		tasks[0].open('A', 1);
		await vi.waitFor(() => expect(drawn).toEqual(['A:1']));
		expect(fetched).not.toHaveBeenCalled();
	});

	it.each([
		['another document', () => bytes(2)],
		['no document', () => null]
	])('drops the answer about the worker after a switch to %s', async (_name, next) => {
		const answer = deferred<Response>();
		fetched = vi.fn<typeof fetch>(() => answer.promise);
		const view = render(PdfViewer, props(bytes(1)));
		await taskCount(1);
		tasks[0].fail(workerFailure());
		await vi.waitFor(() => expect(fetched).toHaveBeenCalled());
		// Still loading while the answer is awaited; no notice yet.
		expect(screen.getByRole('status')).toBeTruthy();
		expect(screen.queryByRole('alert')).toBeNull();

		const data = next();
		await view.rerender(props(data));
		expect(fetched.mock.calls[0][1]?.signal?.aborted).toBe(true);
		if (data) {
			await taskCount(2);
			tasks[1].open('B', 1);
			await vi.waitFor(() => expect(drawn).toEqual(['B:1']));
		}
		answer.resolve(new Response('', { status: 404 }));
		await new Promise((resolve) => setTimeout(resolve, 0));
		expect(screen.queryByRole('alert')).toBeNull();
	});

	it('takes the reload notice from the messages prop', async () => {
		workerAnswers(404, 'text/plain');
		render(PdfViewer, props(bytes(1), { messages: { workerMissing: () => 'Reload the page.' } }));
		await taskCount(1);
		tasks[0].fail(workerFailure());
		expect(await alertText()).toBe('Reload the page.');
	});
});
