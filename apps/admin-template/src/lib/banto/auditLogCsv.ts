import { csvForExcel, toCsv, type GridColumn } from '@banto/grid-svelte';
import type { AuditLogEntry } from './auditLogAdmin';

// Stable wire names, not localized labels or the grid's '-' placeholders.
// Keep the recorded identity and JSON even when the list only shows a summary.
const fields: (keyof AuditLogEntry)[] = [
	'id',
	'ts',
	'actorUsername',
	'actorId',
	'actorUid',
	'actorRole',
	'actorKind',
	'action',
	'resource',
	'entityId',
	'origin',
	'result',
	'detail'
];
const columns: GridColumn<AuditLogEntry>[] = fields.map((id) => ({ id, header: id, accessor: id }));

export function auditLogCsv(rows: AuditLogEntry[]): string {
	return csvForExcel(toCsv(columns, rows, { formulaSafe: true }));
}
