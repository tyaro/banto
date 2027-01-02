/**
 * CSV import of a resource list (spec M15, ADR-0030 stage 5). Issue #218: the
 * preview renders only the first N rows, tells create from update, and the
 * request is built from the same validated rows as the preview.
 */
import { describe, expect, it } from 'vitest';
import type { FormSchema } from '@banto/forms';
import * as m from '#lib/paraglide/messages.js';
import { resourceColumns } from './columns';
import {
	IMPORT_PREVIEW_ROW_LIMIT,
	buildImportPreview,
	canRunImport,
	csvColumnName,
	importRowKind,
	importStatusVariant,
	numericFields,
	parseIdCell,
	previewImportFields,
	previewRows,
	requiredImportFields,
	toImportPayload,
	withImportResult,
	type ImportRowPreview
} from './csvImport';
import { assignTarget, autoMapping, parseImportSource } from './csvMapping';
import { defineResource } from './types';

const schema: FormSchema = {
	fields: [
		{ name: 'name', label: 'Name', type: 'text', required: true },
		{ name: 'price', label: 'Price', type: 'number', required: true, min: 0 },
		{ name: 'note', label: 'Note', type: 'text' },
		{ name: 'updatedAt', label: 'Updated', type: 'date', readonly: true, required: true }
	]
};

const resource = defineResource({
	name: 'things',
	label: 'Thing',
	path: '/settings',
	schema,
	capabilities: { list: true, create: true, edit: true }
});

const columns = () => resourceColumns(resource);

function makeRows(count: number): ImportRowPreview[] {
	return Array.from({ length: count }, (_, i) => ({
		csvLine: i + 2,
		// 偶数番目は id あり（更新）、奇数番目は id なし（新規）
		id: i % 2 === 0 ? 100 + i : undefined,
		values: { name: `商品${i}`, price: 10 * i },
		errors: []
	}));
}

/** Parse and map as the page does when a file is selected. */
function previewOf(text: string, options: Parameters<typeof buildImportPreview>[1] = {}) {
	const source = parseImportSource(text, columns());
	if (!source) return null;
	const assignment = autoMapping(source.header, columns());
	return buildImportPreview(resource, options, columns(), source, assignment, 'a.csv');
}

describe('requiredImportFields / previewImportFields', () => {
	it('既定はスキーマの required で readonly でない欄', () => {
		expect(requiredImportFields(resource, {})).toEqual(['name', 'price']);
		expect(previewImportFields(resource, {})).toEqual(['name', 'price']);
	});

	it('定義で指定できる', () => {
		expect(requiredImportFields(resource, { required: ['name'] })).toEqual(['name']);
		expect(previewImportFields(resource, { required: ['name'] })).toEqual(['name']);
		expect(previewImportFields(resource, { preview: ['note', 'price'] })).toEqual([
			'note',
			'price'
		]);
	});

	it('number の欄は右寄せの対象', () => {
		expect([...numericFields(resource)]).toEqual(['price']);
	});
});

describe('parseIdCell', () => {
	it('空欄は新規、整数は更新、それ以外はエラー', () => {
		expect(parseIdCell('  ')).toEqual({});
		expect(parseIdCell(' 7 ')).toEqual({ id: 7 });
		expect(parseIdCell('1.5').error).toBeTruthy();
		expect(parseIdCell('abc').error).toBeTruthy();
	});

	it("idType 'string' は空欄以外をそのまま id にする", () => {
		expect(parseIdCell(' A-01 ', 'string')).toEqual({ id: 'A-01' });
		expect(parseIdCell('', 'string')).toEqual({});
	});
});

describe('buildImportPreview', () => {
	it('空のファイルは null', () => {
		expect(previewOf('')).toBeNull();
	});

	it('必須の列が欠けたら行を作らない', () => {
		const preview = previewOf('name\nfoo')!;
		expect(preview.missingRequired).toEqual(['price']);
		expect(preview.rows).toEqual([]);
		expect(canRunImport(preview)).toBe(false);
		expect(importStatusVariant(preview)).toBe('danger');
	});

	it('id は手で読み、読み取り専用の列は書かず、知らない列は無視として出す', () => {
		const text = 'id,name,price,updatedAt,extra\n,foo,10,2026-01-01,x\n3,bar,20,,y';
		const preview = previewOf(text)!;
		expect(preview.ignoredHeaders).toEqual(['extra']);
		expect(preview.writtenFields).toEqual(['name', 'price']);
		expect(preview.rows.map((row) => [row.csvLine, row.id, row.values])).toEqual([
			[2, undefined, { name: 'foo', price: 10 }],
			[3, 3, { name: 'bar', price: 20 }]
		]);
		expect(canRunImport(preview)).toBe(true);
		expect(importStatusVariant(preview)).toBe('success');
	});

	it('変換できない値と整数でない id は行のエラー', () => {
		const text = 'id,name,price\nx,foo,abc';
		const preview = previewOf(text)!;
		const columnIds = preview.rows[0].errors.map((e) => e.columnId).sort();
		expect(columnIds).toEqual(['id', 'price']);
		expect(canRunImport(preview)).toBe(false);
		expect(importStatusVariant(preview)).toBe('warning');
	});

	it("idType 'string' の id はそのまま送る", () => {
		const text = 'id,name,price\nA-01,foo,1';
		const preview = previewOf(text, { idType: 'string' })!;
		expect(toImportPayload(preview.rows)).toEqual([{ id: 'A-01', name: 'foo', price: 1 }]);
	});
});

describe('対応を変えたプレビュー', () => {
	it('同じ解析結果から作り直し、件数・行の誤り・送る行が変わる', () => {
		const source = parseImportSource('品名,値段,番号\nfoo,abc,7', columns())!;
		const build = (assignment: (string | null)[]) =>
			buildImportPreview(resource, {}, columns(), source, assignment, 'a.csv');
		let assignment = autoMapping(source.header, columns());
		const first = build(assignment);
		expect(first.missingRequired).toEqual(['name', 'price']);
		expect(first.ignoredHeaders).toEqual(['品名', '値段', '番号']);
		expect(canRunImport(first)).toBe(false);

		assignment = assignTarget(assignment, 0, 'name');
		assignment = assignTarget(assignment, 1, 'price');
		const second = build(assignment);
		expect(second.missingRequired).toEqual([]);
		expect(second.rows[0].errors.map((e) => e.columnId)).toEqual(['price']);

		assignment = assignTarget(assignment, 1, null);
		assignment = assignTarget(assignment, 2, 'price');
		assignment = assignTarget(assignment, 1, 'id');
		const third = build(assignment);
		expect(third.rows[0].errors.map((e) => e.columnId)).toEqual(['id']);

		assignment = assignTarget(assignment, 1, null);
		const fourth = build(assignment);
		expect(toImportPayload(fourth.rows)).toEqual([{ id: undefined, name: 'foo', price: 7 }]);
		expect(fourth.ignoredHeaders).toEqual(['値段']);
		expect(canRunImport(fourth)).toBe(true);
	});

	it('見出しが空の列は列番号で示し、値も空なら数えない', () => {
		const preview = previewOf('name,price,,\nfoo,1,x,')!;
		expect(preview.ignoredHeaders).toEqual([m['resource.importMappingNoHeader']({ number: 3 })]);
	});
});

describe('importRowKind', () => {
	it('id あり = 更新、なし = 新規', () => {
		expect(importRowKind({ id: 5 })).toBe('update');
		expect(importRowKind({ id: 0 })).toBe('update');
		expect(importRowKind({ id: 'A' })).toBe('update');
		expect(importRowKind({ id: undefined })).toBe('create');
	});
});

describe('previewRows', () => {
	it('上限を超える行は先頭 N 行だけを返す', () => {
		const rows = makeRows(IMPORT_PREVIEW_ROW_LIMIT + 25);
		const shown = previewRows(rows);
		expect(shown).toHaveLength(IMPORT_PREVIEW_ROW_LIMIT);
		expect(shown).toEqual(rows.slice(0, IMPORT_PREVIEW_ROW_LIMIT));
		expect(shown[0].csvLine).toBe(2);
	});

	it('上限以下なら全行を返す', () => {
		expect(previewRows(makeRows(3))).toHaveLength(3);
		expect(previewRows([])).toEqual([]);
	});

	it('limit を指定できる', () => {
		expect(previewRows(makeRows(8), 2)).toHaveLength(2);
	});

	it('表示行は新規/更新が混在しても区別できる', () => {
		const kinds = previewRows(makeRows(4)).map(importRowKind);
		expect(kinds).toEqual(['update', 'create', 'update', 'create']);
	});
});

describe('toImportPayload (プレビューと同じ行)', () => {
	it('プレビューに出る行は、送信ペイロードの先頭と同じ値になる', () => {
		const rows = makeRows(IMPORT_PREVIEW_ROW_LIMIT + 5);
		const payload = toImportPayload(rows);
		// 送信は全行（プレビューの表示行数に切り詰めない）
		expect(payload).toHaveLength(rows.length);
		previewRows(rows).forEach((row, i) => {
			expect(payload[i]).toEqual({ id: row.id, ...row.values });
		});
	});
});

describe('withImportResult', () => {
	const preview = () => previewOf('name,price\nfoo,1\nbar,2')!;

	it('全件取り消し: エラーを残し、直して再実行できる状態は変えない', () => {
		const next = withImportResult(preview(), {
			created: 0,
			updated: 0,
			errors: [{ row: 1, message: 'dup' }]
		});
		expect(next.serverErrors).toEqual([{ row: 1, message: 'dup' }]);
		expect(next.applied).toBeNull();
		expect(importStatusVariant(next)).toBe('danger');
	});

	it('一部だけ反映: 反映した件数を覚え、同じファイルの再実行を止める', () => {
		const next = withImportResult(preview(), {
			created: 1,
			updated: 0,
			errors: [{ row: 1, message: 'dup' }]
		});
		expect(next.applied).toEqual({ created: 1, updated: 0 });
		expect(canRunImport(next)).toBe(false);
	});
});

describe('csvColumnName（同じ見出しの列を見分ける）', () => {
	const numbered = (name: string, number: number) =>
		m['resource.importMappingDuplicateHeader']({ name, number });
	const names = (header: string[]) => header.map((_, index) => csvColumnName(header, index));

	it('重なる見出しの列にだけ、CSV の左からの列番号を添える', () => {
		expect(names(['商品名', '価格', '在庫', '価格'])).toEqual([
			'商品名',
			numbered('価格', 2),
			'在庫',
			numbered('価格', 4)
		]);
	});

	it('3 つ重なる', () => {
		expect(names(['a', 'a', 'a'])).toEqual([numbered('a', 1), numbered('a', 2), numbered('a', 3)]);
	});

	it('前後の空白だけが違う見出しは、画面では同じに見えるので重なりとする', () => {
		expect(names(['価格', ' 価格 '])).toEqual([numbered('価格', 1), numbered(' 価格 ', 2)]);
	});

	it('空の見出しは、見出しなしの名前（列番号つき）で見分ける', () => {
		expect(names(['', 'x', ' '])).toEqual([
			m['resource.importMappingNoHeader']({ number: 1 }),
			'x',
			m['resource.importMappingNoHeader']({ number: 3 })
		]);
	});

	it('無視される列にも同じ名前が出る', () => {
		const preview = previewOf('name,price,メモ,メモ\nfoo,10,x,y');
		expect(preview?.ignoredHeaders).toEqual([numbered('メモ', 3), numbered('メモ', 4)]);
	});
});
