/** Admin-only machine credentials (#1295). The secret is present only in the issuance response. */
import { ProviderError } from '@banto/admin-core';
import type { Role } from '../permissions';
import { httpRequest, invokeCommand } from './adminTransport';
import { demoModeMessage } from './clientText';
import { getBantoMode } from './setup';

export interface MachineTokenInput {
	name: string;
	role: Role;
	/** UTC Unix seconds. */
	expiresAt: number | null;
}
export interface MachineTokenInfo extends MachineTokenInput {
	id: string;
	lastUsedAt: number | null;
	revoked: boolean;
}
interface MachineTokenList {
	enabled: boolean;
	tokens: MachineTokenInfo[];
}
interface IssuedToken {
	token: string;
	info: MachineTokenInfo;
}

const path = '/api/machine-tokens';

function mode() {
	const current = getBantoMode();
	if (current === 'demo') throw new ProviderError({ kind: 'other', message: demoModeMessage() });
	return current;
}

export async function listMachineTokens(): Promise<MachineTokenList> {
	if (getBantoMode() === 'demo') return { enabled: false, tokens: [] };
	if (mode() === 'tauri') return invokeCommand('machine_tokens_list');
	return httpRequest(path, { method: 'GET' });
}

export async function issueMachineToken(input: MachineTokenInput): Promise<IssuedToken> {
	if (mode() === 'tauri') return invokeCommand('machine_tokens_issue', { input });
	return httpRequest(path, { method: 'POST', body: input });
}

export async function revokeMachineToken(id: string): Promise<void> {
	if (mode() === 'tauri') return invokeCommand('machine_tokens_revoke', { id });
	return httpRequest(`${path}/${encodeURIComponent(id)}`, { method: 'DELETE' });
}
