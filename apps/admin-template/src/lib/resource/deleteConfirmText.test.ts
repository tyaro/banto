import { describe, expect, it } from 'vitest';
import * as m from '#lib/paraglide/messages.js';
import { bulkDeleteConfirmText, deleteConfirmText, deleteTargetName } from './deleteConfirmText';
import { recordPageTitle } from './recordPageTitle';

const definition = { label: '商品', capabilities: { edit: true } };

describe('deleteTargetName', () => {
	it('is the record name, else the resource and id', () => {
		expect(deleteTargetName(definition, { id: 3, name: 'ペン' })).toBe('ペン');
		expect(deleteTargetName(definition, { id: 3 })).toBe(
			m['resource.drawerTitle']({ resource: '商品', id: '3' })
		);
	});
});

describe('delete confirmation text', () => {
	const question = m['resource.deleteConfirmRecord']({ name: 'ペン' });
	it('adds whether the record comes back', () => {
		expect(deleteConfirmText('ペン', 'restorable', false)).toBe(
			`${question}\n${m['resource.deleteRestorable']()}`
		);
		expect(deleteConfirmText('ペン', 'irreversible', true)).toBe(
			`${question}\n${m['resource.deleteIrreversible']()}`
		);
		expect(deleteConfirmText('ペン', 'unknown', true)).toBe(question);
	});
	it('says the unsaved input does not come back with the record', () => {
		expect(deleteConfirmText('ペン', 'restorable', true)).toBe(
			m['resource.deleteConfirmUnsavedRecord']({ name: 'ペン' })
		);
	});
	it('keeps the bulk question', () => {
		expect(bulkDeleteConfirmText('q', 'unknown')).toBe('q');
		expect(bulkDeleteConfirmText('q', 'irreversible')).toBe(
			`q\n${m['resource.deleteIrreversible']()}`
		);
	});
});

describe('recordPageTitle', () => {
	it('says "edit" only to a role that may edit', () => {
		const edit = m['resource.editTitle']({ resource: '商品' });
		const details = m['resource.detailTitle']({ resource: '商品' });
		expect(recordPageTitle(definition, 'admin')).toBe(edit);
		expect(recordPageTitle(definition, 'viewer')).toBe(details);
		expect(recordPageTitle({ label: '商品', capabilities: {} }, 'admin')).toBe(details);
		expect(recordPageTitle(definition, undefined)).toBe(edit);
	});
});
