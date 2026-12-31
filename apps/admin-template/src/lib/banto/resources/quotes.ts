/**
 * The line-items sample (#1360): a quote and its lines, saved together. The
 * header is a form schema like any resource; `lines` has no schema field and
 * goes through `extraKeys` (the table in `../quotes/`).
 */
import { ReceiptText } from '@lucide/svelte';
import type { FormSchema } from '@banto/forms';
import * as m from '#lib/paraglide/messages.js';
import { formatCount } from '#lib/banto/i18n.js';
import { defineResource } from '#lib/resource/types.js';
import QuoteLines from '#lib/banto/quotes/QuoteLines.svelte';
import QuoteLinesView from '#lib/banto/quotes/QuoteLinesView.svelte';
import {
	duplicateLines,
	rebaseLines,
	rowsOf,
	sameLines,
	totalOf,
	validateLines
} from '#lib/banto/quotes/quoteLines.js';

// Labels are getters for the reason given in `items.ts`.
export const quotesSchema: FormSchema = {
	fields: [
		{
			name: 'title',
			get label() {
				return m['quotes.fieldTitle']();
			},
			type: 'text',
			required: true,
			max: 80
		},
		{
			name: 'customer',
			get label() {
				return m['quotes.fieldCustomer']();
			},
			type: 'text',
			max: 80
		},
		{
			name: 'issuedOn',
			get label() {
				return m['quotes.fieldIssuedOn']();
			},
			type: 'date'
		},
		{
			name: 'total',
			get label() {
				return m['quotes.fieldTotal']();
			},
			// The stored total: the table below shows the one being typed.
			get help() {
				return m['quotes.fieldTotalHelp']();
			},
			type: 'number',
			readonly: true
		},
		{
			name: 'updatedAt',
			get label() {
				return m['quotes.fieldUpdatedAt']();
			},
			type: 'date',
			readonly: true
		}
	]
};

/** The words for a path of the audit log's line changes (`/lines/<id>[/<field>]`). */
function auditLineLabel(path: string): string | null {
	const match = /^\/lines\/(\d+)(?:\/(description|quantity|unitPrice|position))?$/.exec(path);
	if (!match) return null;
	const [, id, field] = match;
	if (!field) return m['quotes.auditLine']({ id: id! });
	const names = {
		description: m['quotes.lineDescription'],
		quantity: m['quotes.lineQuantity'],
		unitPrice: m['quotes.lineUnitPrice'],
		position: m['quotes.linePosition']
	};
	return m['quotes.auditLineField']({ id: id!, field: names[field as keyof typeof names]() });
}

export const quotesResource = defineResource({
	name: 'quotes',
	path: '/quotes',
	description: () => m['quotes.description'](),
	duplicate: true,
	auditFieldLabel: auditLineLabel,
	list: {
		columns: {
			// #1357: the server folds these two too (`ColumnMap::folded_text_column`).
			title: { width: 240, searchFold: true },
			customer: { width: 180, searchFold: true },
			issuedOn: { width: 120 },
			total: { width: 120, format: (value) => `¥${formatCount(value as number)}` },
			updatedAt: { width: 140 }
		}
	},
	extraKeys: [
		{
			key: 'lines',
			label: () => m['quotes.lines'](),
			form: QuoteLines,
			equals: sameLines,
			validate: validateLines,
			summary: (value) =>
				m['quotes.linesSummary']({
					count: rowsOf(value).length,
					total: `¥${formatCount(totalOf(value))}`
				}),
			detail: QuoteLinesView,
			rebase: rebaseLines,
			duplicate: duplicateLines
		}
	],
	nav: {
		icon: ReceiptText,
		label: () => m['nav.quotes']()
	},
	get label() {
		return m['quotes.resourceLabel']();
	},
	icon: '🧾',
	schema: quotesSchema,
	capabilities: { list: true, create: true, edit: true, delete: true }
});
