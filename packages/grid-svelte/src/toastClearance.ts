/**
 * Keeps toasts off the bulk bar. `@banto/ui`'s ToastHost reads
 * `--banto-toast-avoid-bottom` (the two packages share only that variable): the
 * height from the viewport's bottom edge to the top of the highest bar in the
 * lower half of the screen, measured, so a wrapped or a denser bar needs no
 * number here. A bar scrolled out of view, or up where no toast is, counts for
 * nothing. The variable goes away with the last bar.
 */
const VARIABLE = '--banto-toast-avoid-bottom';
const bars = new Set<HTMLElement>();

function measure(doc: Document): void {
	const root = doc.documentElement;
	const height = root.clientHeight;
	let reserve = 0;
	for (const bar of bars) {
		const box = bar.getBoundingClientRect();
		if (box.height > 0 && box.top >= height / 2 && box.top < height) {
			reserve = Math.max(reserve, Math.ceil(height - box.top));
		}
	}
	if (reserve > 0) root.style.setProperty(VARIABLE, `${reserve}px`);
	else root.style.removeProperty(VARIABLE);
}

/** Svelte action for the bar. */
export function keepToastsClear(bar: HTMLElement): { destroy(): void } {
	const doc = bar.ownerDocument;
	const win = doc.defaultView!;
	let frame = 0;
	const schedule = () => {
		frame ||= win.requestAnimationFrame(() => {
			frame = 0;
			measure(doc);
		});
	};

	bars.add(bar);
	// Capture: the page may scroll in any container, and `scroll` does not bubble.
	win.addEventListener('scroll', schedule, { capture: true, passive: true });
	win.addEventListener('resize', schedule);
	// The bar wraps, the grid is resized, or the page around it changes height.
	const observer = win.ResizeObserver ? new win.ResizeObserver(schedule) : null;
	for (const element of [bar, bar.parentElement, doc.body]) {
		if (element) observer?.observe(element);
	}
	schedule();

	return {
		destroy() {
			bars.delete(bar);
			win.removeEventListener('scroll', schedule, { capture: true });
			win.removeEventListener('resize', schedule);
			observer?.disconnect();
			win.cancelAnimationFrame(frame);
			// The bar is still in the document here: it is out of the set.
			measure(doc);
		}
	};
}
