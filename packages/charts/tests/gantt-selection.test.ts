// @vitest-environment jsdom
import { cleanup, fireEvent, render } from '@testing-library/svelte';
import { afterAll, afterEach, beforeAll, expect, it, vi } from 'vitest';
import GanttChart from '../src/GanttChart.svelte';
import { installChartDom, type ChartDomHandle } from '../src/testing';

let dom: ChartDomHandle;
beforeAll(() => {
	dom = installChartDom();
});
afterAll(() => dom.restore());
afterEach(cleanup);

const props = {
	label: 'Schedule',
	tasks: [
		{ id: 'run', rowId: 'line', label: 'A', start: 1, end: 3, progress: 0.5 },
		{ id: 'stop', label: 'B', start: 3, end: 5 }
	],
	formatDate: String
};

it('keeps the default image and exposes no tab stops', async () => {
	const view = render(GanttChart, props);
	await vi.waitFor(() => expect(view.container.querySelector('svg')).toBeTruthy());
	expect(view.getByRole('img').getAttribute('aria-label')).toBe('Schedule');
	expect(view.queryByRole('button')).toBeNull();
});

it('activates row and bar separately and leaves pressed state to the parent', async () => {
	const onMarkActivate = vi.fn();
	const view = render(GanttChart, { ...props, onMarkActivate });
	const buttons = await view.findAllByRole('button');
	expect(buttons.map((b) => b.getAttribute('tabindex'))).toEqual(['0', '-1', '-1', '-1']);
	expect(buttons[1].getAttribute('aria-label')).toContain('50%');
	await fireEvent.click(buttons[0]);
	await fireEvent.click(buttons[1]);
	await fireEvent.keyDown(buttons[0], { key: 'ArrowRight' });
	expect(document.activeElement).toBe(buttons[1]);
	await fireEvent.keyDown(buttons[1], { key: 'Enter' });
	await fireEvent.keyDown(buttons[1], { key: ' ' });
	await fireEvent.keyDown(buttons[1], { key: 'End' });
	await fireEvent.keyDown(buttons[3], { key: 'Enter' });
	const selection = { rowId: 'line', barId: 'run' };
	expect(onMarkActivate.mock.calls).toEqual([
		[{ rowId: 'line', barId: null }],
		[selection],
		[selection],
		[selection],
		[{ rowId: 'stop', barId: 'stop' }]
	]);
	expect(view.queryByRole('button', { pressed: true })).toBeNull();
	await view.rerender({ selection });
	expect(view.getByRole('button', { pressed: true })).toBe(buttons[1]);
	await view.rerender({ selection: null, tasks: props.tasks.slice(0, 1) });
	expect(view.queryByRole('button', { pressed: true })).toBeNull();
	expect(buttons[0].getAttribute('tabindex')).toBe('0');
});
