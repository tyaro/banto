import { describe, expect, it } from 'vitest';
import * as m from '#lib/paraglide/messages.js';
import { auditActorKindLabel, auditResourceDetail, auditResourceLabel } from './auditLogLabels';

describe('auditResourceLabel', () => {
	it('names a registered resource by its definition', () => {
		expect(auditResourceLabel('widgets', [{ name: 'widgets', label: '部品' }])).toBe('部品');
	});

	it('names the resources without a definition', () => {
		expect(auditResourceLabel('users', [])).toBe(m['audit.resourceUsers']());
		expect(auditResourceLabel('sessions', [])).toBe(m['audit.resourceSessions']());
	});

	it('keeps an unknown name', () => {
		expect(auditResourceLabel('orders', [])).toBe('orders');
		expect(auditResourceLabel('constructor', [])).toBe('constructor');
	});
});

describe('auditResourceDetail', () => {
	it('adds the stored name, once', () => {
		expect(auditResourceDetail('users', [])).toBe(
			m['audit.resourceWithName']({ label: m['audit.resourceUsers'](), name: 'users' })
		);
		expect(auditResourceDetail('orders', [])).toBe('orders');
	});
});

describe('auditActorKindLabel', () => {
	it('names the channels the server writes', () => {
		expect(auditActorKindLabel('account')).toBe(m['audit.actorKindAccount']());
		expect(auditActorKindLabel('grant:publicViewer')).toBe(m['audit.actorKindPublicViewer']());
		expect(auditActorKindLabel('grant:device_panel')).toBe(
			m['audit.actorKindDevice']({ kind: 'device_panel' })
		);
		expect(auditActorKindLabel(null)).toBe('-');
	});

	it('keeps an unknown value', () => {
		expect(auditActorKindLabel('grant:commissioning')).toBe('grant:commissioning');
		expect(auditActorKindLabel('apikey')).toBe('apikey');
		expect(auditActorKindLabel('constructor')).toBe('constructor');
	});
});
