/**
 * #1353: `ResourceDetail` and computed fields - what is sent and shown after a
 * save, and after a save another user's change refused. The rules themselves are
 * in `conflict.test.ts`; this checks that the screen applies them.
 *
 * No sample resource has a computed field, so the definition lives here. It
 * runs on the real form, the real conflict dialog and the InMemory provider.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import {
	createInMemoryDataProvider,
	initBanto,
	type CredentialRevision,
	type DataProvider
} from '@banto/admin-core';
import ResourceDetail from './ResourceDetail.svelte';
import type { FormSchema } from '@banto/forms';
import * as m from '#lib/paraglide/messages.js';
import type { AppResourceDefinition } from './types';

vi.mock('$app/navigation', () => ({ beforeNavigate: vi.fn(), goto: vi.fn() }));
vi.mock('$app/paths', () => ({ resolve: (path: string) => path }));
vi.mock('#lib/session.svelte.js', () => ({ sessionStore: { role: 'admin' } }));

const schema: FormSchema = {
	fields: [
		{ name: 'quantity', label: 'quantity', type: 'number' },
		{ name: 'price', label: 'price', type: 'number' },
		{
			name: 'amount',
			label: 'amount',
			type: 'number',
			readonly: true,
			dependsOn: ['quantity', 'price'],
			compute: (v) => Number(v.quantity) * Number(v.price)
		}
	]
};
const resource = {
	name: 'things',
	path: '/things',
	label: 'thing',
	capabilities: { list: true, create: true, edit: true, delete: true },
	schema
} as unknown as AppResourceDefinition;

type Row = Record<string, unknown>;
const record = { id: 1, quantity: 2, price: 100, amount: 200, version: 1 };

let provider: DataProvider;
/** What `update` was asked to save, in order. */
let sent: Row[];
let target: HTMLElement;
let mounted: ReturnType<typeof mount> | null = null;

beforeEach(() => {
	// jsdom has no modal dialogs.
	HTMLDialogElement.prototype.showModal = function () {
		this.open = true;
	};
	HTMLDialogElement.prototype.close = function () {
		this.open = false;
	};
	const store = createInMemoryDataProvider({ things: { rows: [{ ...record }] } }, { latencyMs: 0 });
	sent = [];
	provider = {
		...store,
		update: async <T>(name: string, id: unknown, values: Row) => {
			sent.push({ ...values });
			return store.update(name, id as number, values) as Promise<T>;
		}
	} as unknown as DataProvider;
	initBanto({
		dataProvider: provider,
		authProvider: {
			login: async () => ({ success: true }),
			logout: async () => {},
			resolve: async () => ({
				status: 'none',
				checked: '0.0' as CredentialRevision,
				current: '0.0' as CredentialRevision
			}),
			credentialRevision: () => '0.0' as CredentialRevision,
			onCredentialChanged: () => () => {}
		},
		resources: [resource]
	});
});

afterEach(() => {
	if (mounted) void unmount(mounted);
	mounted = null;
	document.body.innerHTML = '';
});

function input(name: string): HTMLInputElement {
	const label = [...target.querySelectorAll('label')].find((l) =>
		l.textContent?.trim().startsWith(name)
	);
	const found = label && (document.getElementById(label.htmlFor) as HTMLInputElement | null);
	if (!found) throw new Error(`no input "${name}"`);
	return found;
}

const shown = () => ({
	quantity: input('quantity').value,
	price: input('price').value,
	amount: input('amount').value
});

function type(name: string, value: string): void {
	const field = input(name);
	field.value = value;
	field.dispatchEvent(new Event('input', { bubbles: true }));
	flushSync();
}

function click(text: string): void {
	const button = [...document.querySelectorAll('button')].find(
		(b) => b.textContent?.trim() === text
	);
	if (!button) throw new Error(`no button "${text}"`);
	button.click();
	flushSync();
}

function save(): void {
	target.querySelector<HTMLButtonElement>('button[type="submit"]')!.click();
	flushSync();
}

/** The record's form, as the list's drawer opens it: it stays open after a save. */
async function open(onSaved: (row: Row) => void = () => {}, shownAs = resource): Promise<void> {
	if (mounted) void unmount(mounted);
	target = document.body.appendChild(document.createElement('div'));
	mounted = mount(ResourceDetail, {
		target,
		props: { resource: shownAs, id: 1, onSaved, onClose: () => {} }
	});
	await vi.waitFor(() => expect(input('quantity').value).not.toBe(''));
}

/** Someone else saves while this form is open. */
async function otherUserSaves(changes: Row): Promise<void> {
	const current = await provider.getOne<Row>('things', 1);
	await provider.update('things', 1, { ...current, ...changes });
	sent = [];
}

const stored = () => provider.getOne<Row>('things', 1);
const dialogShown = () => document.body.textContent!.includes(m['resource.conflictBody']());

// Typing while a save is on its way is not covered: the fields are disabled then.
describe('computed fields on the detail screen (#1353)', () => {
	it('saves the recomputed amount and shows it again, also when reopened', async () => {
		const onSaved = vi.fn();
		await open(onSaved);
		type('quantity', '3');
		expect(shown().amount).toBe('300');
		save();
		await vi.waitFor(() => expect(onSaved).toHaveBeenCalled());
		expect(sent).toEqual([{ id: 1, quantity: 3, price: 100, amount: 300, version: 1 }]);
		expect(shown()).toEqual({ quantity: '3', price: '100', amount: '300' });
		// The saved form goes on computing.
		type('quantity', '4');
		expect(shown().amount).toBe('400');
		await open();
		expect(shown()).toEqual({ quantity: '3', price: '100', amount: '300' });
	});

	it('re-sends without asking on a change to a field the form does not edit', async () => {
		// The price comes from elsewhere here: shown, not edited.
		const fixedPrice = {
			...resource,
			schema: {
				fields: schema.fields.map((f) => (f.name === 'price' ? { ...f, readonly: true } : f))
			}
		} as AppResourceDefinition;
		const onSaved = vi.fn();
		await open(onSaved, fixedPrice);
		await otherUserSaves({ price: 150, amount: 300 });
		type('quantity', '3');
		save();
		await vi.waitFor(() => expect(onSaved).toHaveBeenCalled());
		expect(dialogShown()).toBe(false);
		expect(sent.at(-1)).toEqual({ id: 1, quantity: 3, price: 150, amount: 450, version: 2 });
		expect(shown()).toEqual({ quantity: '3', price: '150', amount: '450' });
	});

	/** They raise the price, this form changes the quantity: the save asks. */
	async function conflictOnPrice(onSaved: (row: Row) => void = () => {}): Promise<void> {
		await open(onSaved);
		await otherUserSaves({ price: 150, amount: 300 });
		type('quantity', '3');
		save();
		await vi.waitFor(() => expect(dialogShown()).toBe(true));
		sent = [];
	}

	it('overwrites with my values, the amount computed from what is sent', async () => {
		const onSaved = vi.fn();
		await conflictOnPrice(onSaved);
		click(m['resource.conflictOverwrite']());
		await vi.waitFor(() => expect(onSaved).toHaveBeenCalled());
		expect(sent).toEqual([{ id: 1, quantity: 3, price: 100, amount: 300, version: 2 }]);
		expect(await stored()).toMatchObject({ quantity: 3, price: 100, amount: 300 });
		expect(shown()).toEqual({ quantity: '3', price: '100', amount: '300' });
	});

	it('saves the chosen values with an amount computed from them', async () => {
		const onSaved = vi.fn();
		await conflictOnPrice(onSaved);
		click(m['resource.conflictChoose']());
		// Per field it starts with their price and my quantity.
		click(m['resource.conflictSaveChoices']());
		await vi.waitFor(() => expect(onSaved).toHaveBeenCalled());
		expect(sent).toEqual([{ id: 1, quantity: 3, price: 150, amount: 450, version: 2 }]);
		expect(shown()).toEqual({ quantity: '3', price: '150', amount: '450' });
	});

	it('takes theirs and shows my quantity at their price', async () => {
		await conflictOnPrice();
		click(m['resource.conflictTakeTheirs']());
		expect(shown()).toEqual({ quantity: '3', price: '150', amount: '450' });
		expect(sent).toEqual([]);
	});
});
