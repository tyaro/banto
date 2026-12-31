/**
 * The demo build's `quotes` (#1360). The in-memory provider knows nothing of a
 * parent and its lines, so this puts the server's rules on top of one
 * (`core/src/quotes.rs`): new lines get an id, `total` is computed (a sent one
 * is ignored), a request without `lines` leaves them alone, `update` and
 * `delete` need `version`, and the list comes without the lines.
 */
import {
	createInMemoryDataProvider,
	ProviderError,
	type DataProvider,
	type InMemoryDataProviderOptions
} from '@banto/admin-core';
import * as m from '#lib/paraglide/messages.js';
import { rowsOf, totalOf, trimText, type LineValue } from './quoteLines';
import { sampleQuotes } from './sampleQuotes';

const RESOURCE = 'quotes';

type Row = Record<string, unknown>;

/** A plain copy: the caller's values may be `$state` proxies, and a returned row must not be the stored one. */
function copy<T>(value: T): T {
	return JSON.parse(JSON.stringify(value)) as T;
}

function invalid(field: string, message: string): ProviderError {
	return new ProviderError({ kind: 'validation', field_errors: [{ field, message }] });
}

function requireVersion(version: unknown): void {
	if (version === undefined || version === null) {
		throw invalid('version', m['quotes.versionRequired']());
	}
}

function header(row: Row): Row {
	const rest = { ...row };
	delete rest.lines;
	return rest;
}

/** Make `provider` answer for `quotes`; every other resource stays its own. */
export function addDemoQuotes(
	provider: DataProvider,
	options: InMemoryDataProviderOptions = {}
): void {
	const seed = sampleQuotes();
	const store = createInMemoryDataProvider(
		{
			[RESOURCE]: {
				rows: seed,
				searchFields: ['title', 'customer'],
				// #1357: folded like the server's columns.
				foldedFields: ['title', 'customer']
			}
		},
		options
	);
	let lastLineId = Math.max(0, ...seed.flatMap((row) => rowsOf(row.lines).map((l) => l.id ?? 0)));

	/** The lines to store: the sent ones, in order; a line without an id gets one. */
	function storedLines(sent: unknown, current: LineValue[]): LineValue[] {
		if (!Array.isArray(sent)) throw invalid('lines', m['quotes.linesNull']());
		const known = new Set(current.map((line) => line.id));
		const used = new Set<number>();
		return (sent as LineValue[]).map((line) => {
			if (line.id !== undefined && line.id !== null) {
				if (!known.has(line.id) || used.has(line.id)) {
					throw invalid('lines', m['quotes.lineIdInvalid']());
				}
				used.add(line.id);
			}
			return {
				id: line.id ?? ++lastLineId,
				description: trimText(line.description),
				quantity: line.quantity,
				unitPrice: line.unitPrice
			};
		});
	}

	/** The request as what is stored: without the keys the server does not take from it. */
	function stored(values: Row, current: LineValue[]): Row {
		const next = copy(values);
		delete next.id;
		delete next.total;
		delete next.updatedAt;
		if (next.issuedOn === '') next.issuedOn = null;
		for (const key of ['title', 'customer']) {
			if (typeof next[key] === 'string') next[key] = trimText(next[key] as string);
		}
		if (next.lines !== undefined) {
			next.lines = storedLines(next.lines, current);
			next.total = totalOf(next.lines);
		}
		return next;
	}

	const base: DataProvider = { ...provider };

	provider.getList = async <T>(...[resource, params]: Parameters<DataProvider['getList']>) => {
		if (resource !== RESOURCE) return base.getList<T>(resource, params);
		const list = await store.getList<Row>(resource, params);
		return { ...list, rows: list.rows.map((row) => copy(header(row)) as T) };
	};
	provider.getOne = async <T>(resource: string, id: string | number) => {
		if (resource !== RESOURCE) return base.getOne<T>(resource, id);
		return copy(await store.getOne<T>(resource, id));
	};
	provider.create = async <T>(resource: string, values: Row) => {
		if (resource !== RESOURCE) return base.create<T>(resource, values);
		const row = {
			customer: '',
			issuedOn: null,
			updatedAt: '',
			version: 1,
			...stored({ lines: [], ...values }, [])
		};
		return copy(await store.create<T>(resource, row));
	};
	provider.update = async <T>(resource: string, id: string | number, values: Row) => {
		if (resource !== RESOURCE) return base.update<T>(resource, id, values);
		requireVersion(values.version);
		const current = await store.getOne<Row>(resource, id);
		// The version first, as the server does under its lock: another person's
		// save is a conflict, not a complaint about the line ids it replaced.
		if (Number(values.version) !== current.version) {
			return store.update<T>(resource, id, { version: values.version });
		}
		return copy(await store.update<T>(resource, id, stored(values, rowsOf(current.lines))));
	};
	provider.deleteOne = async (resource, id, deleteOptions) => {
		if (resource !== RESOURCE) return base.deleteOne(resource, id, deleteOptions);
		requireVersion(deleteOptions?.version);
		return store.deleteOne(resource, id, deleteOptions);
	};
}
