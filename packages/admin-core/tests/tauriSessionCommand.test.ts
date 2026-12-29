/**
 * `TauriAuthProvider.runSessionCommand` (Issue #1363): ending every session of
 * one's own account keeps the window's session - unless the account was
 * changed in between. The controller must stay signed in for the first and
 * reach `none` for the second.
 */
import { describe, expect, it } from 'vitest';
import { createTauriAuthProvider } from '../src/providers/tauri';
import { createSessionController } from '../src/sessionController.svelte';

/** The Rust session slot: `seq` and whether the window's session is still valid. */
function backend() {
	const slot = { seq: 1, signedIn: true, keep: true };
	const invoke = async (cmd: string): Promise<unknown> => {
		if (cmd === 'users_end_sessions') {
			// Kept: re-bound, `seq` moves. Cut: the slot is left to the next check.
			if (slot.keep) slot.seq += 1;
			return { seq: slot.seq };
		}
		const checked = slot.seq;
		if (!slot.keep && slot.signedIn) {
			slot.signedIn = false;
			slot.seq += 1;
		}
		return {
			identity: slot.signedIn ? { id: 'alice', name: 'Alice', role: 'admin' } : null,
			kind: slot.signedIn ? 'account' : null,
			checked,
			current: slot.seq,
			stale: false
		};
	};
	return { slot, invoke };
}

async function signedIn() {
	const server = backend();
	const provider = createTauriAuthProvider({ invoke: server.invoke });
	const controller = createSessionController(provider, { onNone: () => {}, onActive: () => {} });
	await controller.resolve();
	expect(controller.snapshot.status).toBe('active');
	return { ...server, provider, controller };
}

describe('runSessionCommand', () => {
	it('takes the answered seq: a kept session is confirmed again, not signed out', async () => {
		const { provider, controller, slot } = await signedIn();
		let changes = 0;
		provider.onCredentialChanged(() => (changes += 1));
		const before = provider.credentialRevision();

		await provider.runSessionCommand('users_end_sessions', { id: 2 });
		expect(provider.credentialRevision()).not.toBe(before);
		expect(changes).toBe(1);

		await controller.resolve({ cause: 'signal' });
		expect(controller.snapshot).toMatchObject({ status: 'active' });
		expect(slot.signedIn).toBe(true);
	});

	it('a session that was cut is found by the next check: none, not the old user', async () => {
		const { provider, controller, slot } = await signedIn();
		slot.keep = false;

		await provider.runSessionCommand('users_end_sessions', { id: 2 });
		await controller.resolve({ cause: 'signal' });

		expect(controller.snapshot).toMatchObject({ status: 'none', identity: null });
	});
});
