/** #1352: which list column each CSV column fills, and what is remembered. */
import { describe, expect, it } from 'vitest';
import type { SessionScope } from '@banto/admin-core';
import type { FormSchema } from '@banto/forms';
import { resourceColumns } from './columns';
import {
	applyRemembered,
	assignTarget,
	autoMapping,
	handPickedIdIndexes,
	isSharedLabel,
	isTargetTaken,
	parseImportSource,
	unmatchedIndexes
} from './csvMapping';
import {
	CSV_MAPPING_KEY_PREFIX,
	CSV_MAPPING_LIMIT,
	forgetCsvMapping,
	isWorthRemembering,
	loadCsvMapping,
	saveCsvMapping
} from './csvMappingStore';
import { defineResource } from './types';

const schema: FormSchema = {
	fields: [
		{ name: 'name', label: '商品名', type: 'text', required: true },
		{ name: 'price', label: '価格', type: 'number', required: true },
		// A label that equals another field's internal name.
		{ name: 'memo', label: 'price', type: 'text' },
		{ name: 'updatedAt', label: '更新日', type: 'date', readonly: true }
	]
};

const columns = resourceColumns(
	defineResource({
		name: 'things',
		label: 'Thing',
		path: '/settings',
		schema,
		capabilities: { list: true, create: true, edit: true }
	})
);

describe('autoMapping', () => {
	it('内部名と項目名を前後の空白を除いて照合する', () => {
		expect(autoMapping([' name ', ' 価格', 'extra', ''], columns)).toEqual([
			'name',
			'price',
			null,
			null
		]);
	});

	it('内部名の一致を項目名の一致より優先し、同じ種類なら先の列', () => {
		expect(autoMapping(['商品名', 'name'], columns)).toEqual([null, 'name']);
		expect(autoMapping(['name', 'name'], columns)).toEqual(['name', null]);
		expect(autoMapping(['商品名', '商品名'], columns)).toEqual(['name', null]);
		expect(autoMapping(['price'], columns)).toEqual(['price']);
		// The second `price` is a duplicate id, not the field labelled "price".
		expect(autoMapping(['price', 'price'], columns)).toEqual(['price', null]);
	});

	it('表示名が同じ項目が複数あるときは、表示名では選ばない', () => {
		const twins = resourceColumns(
			defineResource({
				name: 'twins',
				label: 'Twin',
				path: '/settings',
				schema: {
					fields: [
						{ name: 'plannedQty', label: '数量', type: 'number' },
						{ name: 'actualQty', label: '数量', type: 'number' }
					]
				} satisfies FormSchema,
				capabilities: { list: true, create: true, edit: true }
			})
		);
		const source = parseImportSource('数量,数量\n1,2', twins)!;
		const assignment = autoMapping(source.header, twins);
		expect(assignment).toEqual([null, null]);
		expect(unmatchedIndexes(source, assignment)).toEqual([0, 1]);
		expect(autoMapping(['数量', 'actualQty'], twins)).toEqual([null, 'actualQty']);
		expect(isSharedLabel(twins, '数量')).toBe(true);
		expect(isSharedLabel(columns, '商品名')).toBe(false);
	});

	it('id は見出しがちょうど id のときだけ選ぶ', () => {
		expect(autoMapping(['id'], columns)).toEqual(['id']);
		expect(autoMapping(['ID'], columns)).toEqual([null]);
		expect(autoMapping(['Id'], columns)).toEqual([null]);
	});

	it('読み取り専用の列は内部名でも項目名でも知っている列で、選ばない', () => {
		const source = parseImportSource('updatedAt,更新日,extra\n,,', columns)!;
		expect(source.readonly).toEqual(['updatedAt', 'updatedAt', null]);
		const assignment = autoMapping(source.header, columns);
		expect(assignment).toEqual([null, null, null]);
		expect(unmatchedIndexes(source, assignment)).toEqual([2]);
	});

	it('見出しも全行の値も空の列は数えない', () => {
		const source = parseImportSource('name,,\nfoo,x,', columns)!;
		expect(source.blank).toEqual([false, false, true]);
		expect(unmatchedIndexes(source, autoMapping(source.header, columns))).toEqual([1]);
	});

	it('同じ項目は 2 列に割り当てられない', () => {
		const assignment = ['name', null];
		expect(isTargetTaken(assignment, 1, 'name')).toBe(true);
		expect(isTargetTaken(assignment, 0, 'name')).toBe(false);
		expect(assignTarget(assignment, 1, 'name')).toEqual(['name', null]);
		expect(assignTarget(assignment, 1, 'price')).toEqual(['name', 'price']);
	});

	it('id を手で選んだ列を返す', () => {
		expect(handPickedIdIndexes(['id', '番号'], ['id', null])).toEqual([]);
		expect(handPickedIdIndexes(['番号'], ['id'])).toEqual([0]);
	});
});

describe('applyRemembered', () => {
	it('覚えた対応を自動より優先し、今は無い項目や id の割り当ては無視する', () => {
		expect(applyRemembered(['name', 'x'], columns, [null, 'name'])).toEqual([null, 'name']);
		expect(applyRemembered(['name', 'x'], columns, ['gone', 'updatedAt'])).toEqual(['name', null]);
		expect(applyRemembered(['番号'], columns, ['id'])).toEqual([null]);
		expect(applyRemembered(['id'], columns, [null])).toEqual([null]);
	});
});

class FakeStorage implements Storage {
	private map = new Map<string, string>();
	get length(): number {
		return this.map.size;
	}
	clear(): void {
		this.map.clear();
	}
	getItem(key: string): string | null {
		return this.map.get(key) ?? null;
	}
	key(index: number): string | null {
		return [...this.map.keys()][index] ?? null;
	}
	removeItem(key: string): void {
		this.map.delete(key);
	}
	setItem(key: string, value: string): void {
		this.map.set(key, value);
	}
}

const KEY = `${CSV_MAPPING_KEY_PREFIX}things`;
const scopeOf = (owner: string | null): SessionScope => ({ generation: 1, owner });
const a = scopeOf('a');

function store() {
	const storage = new FakeStorage();
	const options = { storage, isCurrent: () => true };
	return {
		storage,
		save: (header: string[], assignment: (string | null)[], scope = a) =>
			saveCsvMapping(scope, 'things', header, assignment, columns, options),
		load: (header: string[], scope = a) => loadCsvMapping(scope, 'things', header, columns, options)
	};
}

describe('覚えた対応', () => {
	it('空白を除いた見出しの並びが同じときに使う', () => {
		const { save, load } = store();
		save(['品名', '値段'], ['name', 'price']);
		expect(load([' 品名 ', '値段'])).toEqual(['name', 'price']);
		expect(load(['値段', '品名'])).toBeNull();
		expect(load(['品名'])).toBeNull();
	});

	it('id の割り当ては覚えず、id の列を取り込まない選択は覚える', () => {
		const { save, load } = store();
		save(['番号', '品名'], ['id', 'name']);
		expect(load(['番号', '品名'])).toEqual([null, 'name']);
		save(['id', 'name'], [null, 'name']);
		expect(load(['id', 'name'])).toEqual([null, 'name']);
	});

	it('自動の対応と同じなら保存せず、前に覚えたものは消す', () => {
		const { storage, save, load } = store();
		save(['name'], ['name']);
		expect(storage.getItem(KEY)).toBeNull();
		save(['番号'], ['id']);
		expect(storage.getItem(KEY)).toBeNull();
		save(['name'], [null]);
		expect(load(['name'])).toEqual([null]);
		save(['name'], ['name']);
		expect(load(['name'])).toBeNull();
		expect(JSON.parse(storage.getItem(KEY)!).entries).toEqual([]);
	});

	it('データの値は保存せず、新しい 10 種類まで残す', () => {
		const { storage, save, load } = store();
		for (let i = 0; i <= CSV_MAPPING_LIMIT; i++) save([`列${i}`], ['name']);
		expect(load(['列0'])).toBeNull();
		expect(load(['列1'])).toEqual(['name']);
		const saved = JSON.parse(storage.getItem(KEY)!);
		expect(saved.entries).toHaveLength(CSV_MAPPING_LIMIT);
		expect(saved.entries[0]).toEqual({ owner: 'a', header: ['列10'], targets: ['name'] });
	});

	it('ほかのユーザー・持ち主の無いセッション・古いセッションには出さず書かせない', () => {
		const { storage, save, load } = store();
		save(['品名'], ['name']);
		expect(load(['品名'], scopeOf('b'))).toBeNull();
		expect(load(['品名'], scopeOf(null))).toBeNull();
		save(['値段'], ['price'], scopeOf(null));
		saveCsvMapping(a, 'things', ['値段'], ['price'], columns, {
			storage,
			isCurrent: () => false
		});
		expect(load(['値段'])).toBeNull();
		expect(load(['品名'])).toEqual(['name']);
	});

	it('同じ端末の別のユーザーが覚えても、前のユーザーの分は残る', () => {
		const { save, load } = store();
		const b = scopeOf('b');
		save(['品名'], ['name']);
		for (let i = 0; i <= CSV_MAPPING_LIMIT; i++) save([`列${i}`], ['name'], b);
		save(['品名'], ['price'], b);
		expect(load(['品名'])).toEqual(['name']);
		expect(load(['品名'], b)).toEqual(['price']);
	});

	it('覚えた対応を消すと、その見出しの分だけが消える', () => {
		const { storage, save, load } = store();
		save(['品名'], ['name']);
		save(['値段'], ['price']);
		forgetCsvMapping(a, 'things', ['品名'], columns, { storage, isCurrent: () => true });
		expect(load(['品名'])).toBeNull();
		expect(load(['値段'])).toEqual(['price']);
	});

	it('自動と違う対応だけを覚える対象にし、手で選んだ ID は数えない', () => {
		expect(isWorthRemembering(['name'], ['name'], columns)).toBe(false);
		expect(isWorthRemembering(['番号'], ['id'], columns)).toBe(false);
		expect(isWorthRemembering(['品名'], ['name'], columns)).toBe(true);
	});

	it('壊れた値や使えない保存領域でも失敗しない', () => {
		const { storage, save, load } = store();
		for (const broken of ['{', 'null', '[]', '{"entries":[{"owner":"a","header":1},null]}']) {
			storage.setItem(KEY, broken);
			expect(load(['品名'])).toBeNull();
		}
		storage.setItem = () => {
			throw new Error('quota');
		};
		storage.getItem = () => {
			throw new Error('denied');
		};
		expect(() => save(['品名'], ['name'])).not.toThrow();
		expect(load(['品名'])).toBeNull();
		expect(loadCsvMapping(a, 'things', ['品名'], columns, { storage: null })).toBeNull();
	});
});
