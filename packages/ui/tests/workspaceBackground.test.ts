// @vitest-environment jsdom
/**
 * WorkspaceBackground (Issue #1000 "ワークスペースの背景レイヤー"): decoration only (hidden from
 * assistive technology, inert), no image by default, the image shown only once it has loaded, and
 * a failed load leaving just the theme-coloured layer.
 */
import { cleanup, fireEvent, render } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { clampWorkspaceDim, DEFAULT_WORKSPACE_DIM, WorkspaceBackground } from '../src/index';

afterEach(cleanup);

const layer = (container: HTMLElement): HTMLElement =>
	container.querySelector<HTMLElement>('.banto-workspace-bg')!;

describe('clampWorkspaceDim', () => {
	it('keeps 0-1, clamps the rest, and falls back to the default', () => {
		expect(clampWorkspaceDim(0)).toBe(0);
		expect(clampWorkspaceDim(0.3)).toBe(0.3);
		expect(clampWorkspaceDim(1)).toBe(1);
		expect(clampWorkspaceDim(-2)).toBe(0);
		expect(clampWorkspaceDim(7)).toBe(1);
		expect(clampWorkspaceDim(Number.NaN)).toBe(DEFAULT_WORKSPACE_DIM);
		expect(clampWorkspaceDim('0.2')).toBe(DEFAULT_WORKSPACE_DIM);
	});
});

describe('WorkspaceBackground', () => {
	it('is decoration: aria-hidden, inert, nothing focusable', () => {
		const { container } = render(WorkspaceBackground, { src: '/bg.svg' });
		const el = layer(container);
		expect(el.getAttribute('aria-hidden')).toBe('true');
		expect(el.hasAttribute('inert')).toBe(true);
		expect(el.querySelector('a, button, input, [tabindex]')).toBeNull();
		expect(el.querySelector('img')!.getAttribute('alt')).toBe('');
	});

	it('draws no image by default', () => {
		const { container } = render(WorkspaceBackground);
		expect(layer(container).dataset.state).toBe('none');
		expect(container.querySelector('img')).toBeNull();
	});

	it('treats an empty src as no image', () => {
		const { container } = render(WorkspaceBackground, { src: '' });
		expect(layer(container).dataset.state).toBe('none');
		expect(container.querySelector('img')).toBeNull();
	});

	it('shows the image only once it has loaded, at 1 - dim', async () => {
		const { container } = render(WorkspaceBackground, { src: '/bg.svg', dim: 0.25 });
		const img = container.querySelector('img')!;
		expect(layer(container).dataset.state).toBe('loading');
		expect(img.classList.contains('loaded')).toBe(false);

		await fireEvent.load(img);
		expect(layer(container).dataset.state).toBe('loaded');
		expect(img.classList.contains('loaded')).toBe(true);
		expect(img.style.getPropertyValue('--banto-workspace-bg-opacity')).toBe('0.75');
	});

	it('clamps dim', () => {
		const { container } = render(WorkspaceBackground, { src: '/bg.svg', dim: 4 });
		expect(
			container.querySelector('img')!.style.getPropertyValue('--banto-workspace-bg-opacity')
		).toBe('0');
	});

	it('drops the image when it fails to load, and reports it once', async () => {
		const onerror = vi.fn();
		const { container } = render(WorkspaceBackground, { src: '/missing.png', onerror });
		await fireEvent.error(container.querySelector('img')!);
		expect(layer(container).dataset.state).toBe('error');
		expect(container.querySelector('img')).toBeNull();
		expect(onerror).toHaveBeenCalledExactlyOnceWith('/missing.png');
	});

	it('tries again when src changes after a failure', async () => {
		const { container, rerender } = render(WorkspaceBackground, { src: '/missing.png' });
		await fireEvent.error(container.querySelector('img')!);
		expect(container.querySelector('img')).toBeNull();

		await rerender({ src: '/other.svg' });
		const img = container.querySelector('img')!;
		expect(img.getAttribute('src')).toBe('/other.svg');
		expect(layer(container).dataset.state).toBe('loading');
		await fireEvent.load(img);
		expect(layer(container).dataset.state).toBe('loaded');
	});

	it('retries the same URL after failure, none, then the same URL', async () => {
		const onerror = vi.fn();
		const { container, rerender } = render(WorkspaceBackground, { src: '/a.png', onerror });
		await fireEvent.error(container.querySelector('img')!);
		expect(layer(container).dataset.state).toBe('error');

		await rerender({ src: null, onerror });
		await rerender({ src: '/a.png', onerror });
		const img = container.querySelector('img')!;
		expect(img).not.toBeNull();
		expect(layer(container).dataset.state).toBe('loading');
		await fireEvent.load(img);
		expect(layer(container).dataset.state).toBe('loaded');
	});

	it('is not loaded before the new load after success, none, then the same URL', async () => {
		const { container, rerender } = render(WorkspaceBackground, { src: '/a.svg' });
		await fireEvent.load(container.querySelector('img')!);
		expect(layer(container).dataset.state).toBe('loaded');

		await rerender({ src: null });
		await rerender({ src: '/a.svg' });
		const img = container.querySelector('img')!;
		expect(layer(container).dataset.state).toBe('loading');
		expect(img.classList.contains('loaded')).toBe(false);
		await fireEvent.load(img);
		expect(layer(container).dataset.state).toBe('loaded');
	});

	it('goes back to no image when src is cleared', async () => {
		const { container, rerender } = render(WorkspaceBackground, { src: '/bg.svg' });
		await fireEvent.load(container.querySelector('img')!);
		await rerender({ src: null });
		expect(layer(container).dataset.state).toBe('none');
		expect(container.querySelector('img')).toBeNull();
	});

	it('uses object-fit contain when asked', () => {
		const { container } = render(WorkspaceBackground, { src: '/bg.svg', fit: 'contain' });
		expect(container.querySelector('img')!.classList.contains('contain')).toBe(true);
	});
});
