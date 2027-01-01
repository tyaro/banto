<script lang="ts">
	/**
	 * Draws PDF bytes one page at a time on a canvas (pdf.js, ADR-0041).
	 *
	 * The component does not read the PDF itself: the caller reads the bytes (with
	 * its own authentication) and passes them as `data`. (The one request it makes
	 * of its own is for `workerSrc` after a failed open, see `workerProbe.ts`.) It owns the loading / error
	 * states (conventions §5) and the life of the pdf.js document:
	 *
	 * - New `data` (or `null`, or unmount) destroys the previous document.
	 * - A load or a render that was overtaken is dropped, never drawn: each run
	 *   of the two effects below has its own `stale` flag, set by the cleanup.
	 * - A page is rendered into a canvas of its own and copied to the visible one
	 *   only when it is still the current run, so the visible canvas never shows
	 *   a half-drawn or outdated page and pdf.js never has two renders on one canvas.
	 */
	import { untrack } from 'svelte';
	import { canGoNext, canGoPrevious, clampPage, nextPage, previousPage } from './core/pages';
	import {
		FIT_WIDTH_ZOOM,
		canZoomIn,
		canZoomOut,
		canvasSize,
		nearestZoomStep,
		zoomIn,
		zoomOut,
		zoomPercent
	} from './core/zoom';
	import { defaultPdfViewerMessages, type PdfViewerMessages } from './messages';
	import { documentParameters, loadPdfjs } from './pdfjs';
	import { isDocumentError, isWorkerMissing } from './workerProbe';

	interface Props {
		/**
		 * The PDF bytes, or `null` for nothing. The viewer copies them (pdf.js takes
		 * ownership of what it is given), so the caller's buffer stays usable. A new
		 * value closes the previous document; mutating the same buffer is not noticed.
		 */
		data: ArrayBuffer | Uint8Array | null | undefined;
		/** URL of `pdfjs-dist/build/pdf.worker.min.mjs` as the app serves it. One URL per app: pdf.js keeps it globally. */
		workerSrc: string;
		/** URL of the folder with pdf.js's `cmaps/` (CJK PDFs without embedded fonts). */
		cMapUrl?: string;
		/** URL of the folder with pdf.js's `standard_fonts/`. */
		standardFontDataUrl?: string;
		/** URL of the folder with pdf.js's `wasm/`. Without it WebAssembly stays off. */
		wasmUrl?: string;
		/** URL of the folder with pdf.js's `iccs/` (only with `wasmUrl`). */
		iccUrl?: string;
		/** Current page, 1-based (`bind:`). A new document starts at page 1; the first one starts at this page. */
		page?: number;
		/** Zoom as a factor on fit-to-width (`bind:`). Snapped to `zoomSteps`. Kept across documents. */
		zoom?: number;
		/** Zoom steps. Default 0.5 to 3; fit-to-width (1) is always included. */
		zoomSteps?: readonly number[];
		messages?: PdfViewerMessages;
		/** The document opened. */
		onload?: (detail: { pageCount: number }) => void;
		/**
		 * The bytes could not be opened, or a page could not be drawn. The viewer shows the
		 * notice itself; after a failed open it can follow a moment later (while the viewer
		 * asks whether `workerSrc` is still served).
		 */
		onerror?: (detail: { kind: 'open' | 'render'; error: unknown }) => void;
	}

	let {
		data,
		workerSrc,
		cMapUrl,
		standardFontDataUrl,
		wasmUrl,
		iccUrl,
		page = $bindable(1),
		zoom = $bindable(FIT_WIDTH_ZOOM),
		zoomSteps,
		messages,
		onload,
		onerror
	}: Props = $props();

	type PdfDocument = Awaited<
		ReturnType<Awaited<ReturnType<typeof loadPdfjs>>['getDocument']>['promise']
	>;

	const t = $derived({ ...defaultPdfViewerMessages, ...messages });

	let status = $state<'empty' | 'loading' | 'ready' | 'open-failed'>('empty');
	let renderFailed = $state(false);
	/** With `open-failed`: the server no longer has the worker, so the notice asks for a reload. */
	let workerMissing = $state(false);
	/** The open document. `$state.raw`: a pdf.js proxy object must not be deeply proxied. */
	let doc = $state.raw<PdfDocument | null>(null);
	let pageCount = $state(0);
	/** Whether a first document was already opened (later ones restart at page 1). */
	let openedOnce = false;

	let viewport = $state<HTMLDivElement | null>(null);
	let canvas = $state<HTMLCanvasElement | null>(null);
	let containerWidth = $state(0);
	let pixelRatio = $state(1);
	/**
	 * The page now on the visible canvas, with its size on screen. Set together
	 * with the drawing, so the label of the image always names what is drawn.
	 */
	let shown = $state<{ page: number; width: number; height: number } | null>(null);

	const current = $derived(clampPage(page, pageCount));
	// A different page is being drawn: the canvas still holds the old one, so hide it
	// (keeping its height) rather than show it under the new page number. A redraw of the
	// same page (zoom, width) cannot mix pages up, so it keeps the old picture to avoid flicker.
	const changingPage = $derived(shown !== null && shown.page !== current);
	/** A render run is in flight (set when it starts, cleared when it draws, fails or is skipped). */
	let drawing = $state(false);
	// Nothing for this page is on screen yet (first page, or again after a failure) or a
	// different page is being drawn: say "loading" until the drawing succeeds or fails.
	const waitingForPage = $derived(drawing && (shown === null || changingPage));
	const step = $derived(nearestZoomStep(zoom, zoomSteps));

	// --- load: one run per `data` (and per set of URLs) ------------------------
	$effect(() => {
		const source = data;
		const urls = { workerSrc, cMapUrl, standardFontDataUrl, wasmUrl, iccUrl };
		let stale = false;
		let task: { destroy(): Promise<void> } | null = null;
		const probe = new AbortController();

		untrack(() => {
			doc = null;
			pageCount = 0;
			shown = null;
			renderFailed = false;
			drawing = false;
			status = source ? 'loading' : 'empty';
		});
		if (!source) return;

		void (async () => {
			try {
				const pdfjs = await loadPdfjs();
				if (stale) return;
				pdfjs.GlobalWorkerOptions.workerSrc = urls.workerSrc;
				// A copy: pdf.js transfers the bytes to its worker and detaches the buffer.
				const bytes =
					source instanceof Uint8Array ? source.slice() : new Uint8Array(source.slice(0));
				const loading = pdfjs.getDocument(documentParameters(bytes, urls));
				task = loading;
				const opened = await loading.promise;
				// Overtaken while opening: the cleanup below already destroyed the task.
				if (stale) return;
				doc = opened;
				pageCount = opened.numPages;
				page = openedOnce ? 1 : clampPage(page, opened.numPages);
				openedOnce = true;
				status = 'ready';
				onload?.({ pageCount: opened.numPages });
			} catch (error) {
				if (stale) return;
				// One notice, decided before it is shown: "loading" stays until then.
				const fail = (missing: boolean) => {
					if (stale) return;
					workerMissing = missing;
					status = 'open-failed';
				};
				if (isDocumentError(error)) fail(false);
				else void isWorkerMissing(urls.workerSrc, probe.signal).then(fail);
				onerror?.({ kind: 'open', error });
			}
		})();

		return () => {
			stale = true;
			probe.abort();
			// Destroys the document, its pages and its worker; also aborts an open in flight.
			void task?.destroy().catch(() => {});
		};
	});

	// --- another page (or document) starts at its top-left ----------------------
	// The canvas is reused and only hidden while the next page is drawn, so the
	// viewport would keep the old scroll offset. A redraw of the same page (zoom,
	// width) does not run this, so it keeps the reader's place.
	$effect(() => {
		void current;
		void doc;
		untrack(() => {
			if (!viewport) return;
			viewport.scrollTop = 0;
			viewport.scrollLeft = 0;
		});
	});

	// --- render: one run per (document, page, zoom, width, pixel ratio) --------
	$effect(() => {
		const opened = doc;
		const target = canvas;
		const number = current;
		const width = containerWidth;
		const factor = step;
		const ratio = pixelRatio;
		if (!opened || !target || width <= 0) return;

		let stale = false;
		let task: { cancel(): void } | null = null;
		untrack(() => {
			drawing = true;
			// A new try: the notice of an earlier failure gives way to "loading".
			renderFailed = false;
		});

		void (async () => {
			// Rendered off screen, then copied: see the component comment.
			const buffer = document.createElement('canvas');
			try {
				const pdfPage = await opened.getPage(number);
				if (stale) return;
				const base = pdfPage.getViewport({ scale: 1 });
				const size = canvasSize({
					pageWidth: base.width,
					pageHeight: base.height,
					containerWidth: width,
					zoom: factor,
					devicePixelRatio: ratio
				});
				if (!size) {
					drawing = false;
					return;
				}
				buffer.width = size.pixelWidth;
				buffer.height = size.pixelHeight;
				const rendering = pdfPage.render({
					canvas: buffer,
					viewport: pdfPage.getViewport({ scale: size.renderScale })
				});
				task = rendering;
				await rendering.promise;
				if (stale) return;
				const context = target.getContext('2d');
				if (!context) throw new Error('2D canvas context is not available');
				target.width = size.pixelWidth;
				target.height = size.pixelHeight;
				context.drawImage(buffer, 0, 0);
				shown = { page: number, width: size.cssWidth, height: size.cssHeight };
				renderFailed = false;
				drawing = false;
			} catch (error) {
				// A cancelled render rejects too; that is this run being overtaken, not a failure.
				if (stale) return;
				// The old picture belongs to another page (or size): hide it, do not mislabel it.
				shown = null;
				renderFailed = true;
				drawing = false;
				onerror?.({ kind: 'render', error });
			} finally {
				// Give the backing store back now instead of waiting for GC.
				buffer.width = 0;
				buffer.height = 0;
			}
		})();

		return () => {
			stale = true;
			task?.cancel();
		};
	});

	// --- width of the place and pixel density ---------------------------------
	$effect(() => {
		const element = viewport;
		if (!element) return;
		const measure = () => {
			containerWidth = element.clientWidth;
			pixelRatio = window.devicePixelRatio || 1;
		};
		measure();
		// Browser zoom and moving to another display change the pixel ratio; both resize the window.
		window.addEventListener('resize', measure);
		const observer = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(measure);
		observer?.observe(element);
		return () => {
			window.removeEventListener('resize', measure);
			observer?.disconnect();
		};
	});

	const ready = $derived(status === 'ready');
</script>

<div class="viewer" role="group" aria-label={t.viewer()} data-status={status}>
	<!-- At an end, `aria-disabled` (a press does nothing), not `disabled`: it would drop the focus. -->
	<div class="toolbar" role="toolbar" aria-label={t.toolbar()}>
		<div class="cluster">
			<button
				type="button"
				class="button"
				aria-label={t.previousPage()}
				title={t.previousPage()}
				disabled={!ready}
				aria-disabled={!canGoPrevious(current, pageCount)}
				onclick={() => {
					if (canGoPrevious(current, pageCount)) page = previousPage(current, pageCount);
				}}
			>
				<span aria-hidden="true">‹</span>
			</button>
			<span class="readout" aria-live="polite" data-testid="page-of">
				{ready ? t.pageOf(current, pageCount) : ''}
			</span>
			<button
				type="button"
				class="button"
				aria-label={t.nextPage()}
				title={t.nextPage()}
				disabled={!ready}
				aria-disabled={!canGoNext(current, pageCount)}
				onclick={() => {
					if (canGoNext(current, pageCount)) page = nextPage(current, pageCount);
				}}
			>
				<span aria-hidden="true">›</span>
			</button>
		</div>
		<div class="cluster">
			<button
				type="button"
				class="button"
				aria-label={t.zoomOut()}
				title={t.zoomOut()}
				disabled={!ready}
				aria-disabled={!canZoomOut(step, zoomSteps)}
				onclick={() => {
					if (canZoomOut(step, zoomSteps)) zoom = zoomOut(step, zoomSteps);
				}}
			>
				<span aria-hidden="true">−</span>
			</button>
			<span class="readout" aria-live="polite" data-testid="zoom-level">
				{t.zoomLevel(zoomPercent(step))}
			</span>
			<button
				type="button"
				class="button"
				aria-label={t.zoomIn()}
				title={t.zoomIn()}
				disabled={!ready}
				aria-disabled={!canZoomIn(step, zoomSteps)}
				onclick={() => {
					if (canZoomIn(step, zoomSteps)) zoom = zoomIn(step, zoomSteps);
				}}
			>
				<span aria-hidden="true">+</span>
			</button>
			<button
				type="button"
				class="button text"
				aria-pressed={step === FIT_WIDTH_ZOOM}
				disabled={!ready}
				onclick={() => (zoom = FIT_WIDTH_ZOOM)}
			>
				{t.fitWidth()}
			</button>
		</div>
	</div>

	<div class="viewport" bind:this={viewport}>
		<!-- Always mounted so the render has a target; hidden until a page is on it. -->
		<div
			role="img"
			aria-label={ready && shown ? t.pageImage(shown.page, pageCount) : undefined}
			hidden={!ready || !shown}
			style:visibility={changingPage ? 'hidden' : undefined}
		>
			<canvas
				bind:this={canvas}
				class="page"
				data-testid="page-canvas"
				style:width={shown ? `${shown.width}px` : undefined}
				style:height={shown ? `${shown.height}px` : undefined}
			></canvas>
		</div>
		{#if status === 'loading' || (ready && waitingForPage)}
			<p class="message" role="status">{t.loading()}</p>
		{:else if status === 'open-failed'}
			<p class="message error" role="alert">
				{workerMissing ? t.workerMissing() : t.openFailed()}
			</p>
		{:else if ready && renderFailed}
			<p class="message error" role="alert">{t.renderFailed()}</p>
		{/if}
	</div>
</div>

<style>
	.viewer {
		/* Touch-sized controls; same default as the touch keys (--banto-touch-key-size). */
		--_size: var(--banto-pdf-viewer-button-size, 48px);
		display: flex;
		flex-direction: column;
		min-width: 0;
		min-height: 0;
		height: 100%;
		color: var(--banto-text);
		background: var(--banto-surface);
		border: var(--banto-border-width) solid var(--banto-border);
		border-radius: var(--banto-radius-md);
		overflow: hidden;
	}
	.toolbar {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: var(--banto-space-2);
		padding: var(--banto-space-2);
		background: var(--banto-surface-raised);
		border-bottom: var(--banto-border-width) solid var(--banto-border);
		touch-action: manipulation;
		user-select: none;
		-webkit-user-select: none;
	}
	.cluster {
		display: flex;
		align-items: center;
		gap: var(--banto-space-2);
	}
	.readout {
		min-width: 4em;
		text-align: center;
		font-size: var(--banto-font-size-md);
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	.button {
		min-width: var(--_size);
		min-height: var(--_size);
		padding: 0 var(--banto-space-2);
		font-size: var(--banto-font-size-xl);
		font-family: inherit;
		line-height: 1;
		color: var(--banto-text);
		background: var(--banto-surface);
		border: var(--banto-border-width) solid var(--banto-border-strong);
		border-radius: var(--banto-radius-sm);
		cursor: pointer;
		touch-action: manipulation;
	}
	.button.text {
		padding: 0 var(--banto-space-3);
		font-size: var(--banto-font-size-md);
	}
	.button:active:not(:disabled, [aria-disabled='true']) {
		background: var(--banto-surface-hover);
	}
	.button[aria-pressed='true'] {
		border-color: var(--banto-primary);
		color: var(--banto-primary);
	}
	.button:focus-visible {
		outline: none;
		box-shadow: var(--banto-focus-ring);
	}
	.button:disabled,
	.button[aria-disabled='true'] {
		opacity: 0.45;
		cursor: default;
	}
	.viewport {
		flex: 1;
		min-height: 0;
		overflow: auto;
		/* The scrollbar must not change the fitted width, or fit-to-width would redraw in a loop. */
		scrollbar-gutter: stable;
		/* Lets the page pan when zoomed in; pinch stays with the browser. */
		touch-action: pan-x pan-y;
		background: var(--banto-surface-muted);
	}
	.page {
		display: block;
		/* Centred while narrower than the viewport, start-aligned (scrollable) when wider. */
		margin-inline: auto;
		max-width: none;
	}
	.message {
		margin: 0;
		padding: var(--banto-space-4);
		text-align: center;
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-md);
	}
	.message.error {
		color: var(--banto-danger);
	}
</style>
