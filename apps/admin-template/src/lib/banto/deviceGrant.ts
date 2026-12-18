import type { GrantStatus } from '@banto/admin-core';

// #1294: the server exposes the grant for this connection only. Never pick
// an arbitrary role if a misconfigured server advertises multiple devices.
export function isDeviceGrant(kind: string | null): boolean {
	return kind !== null && /^device_[a-zA-Z0-9_-]{1,25}$/.test(kind);
}

export function deviceGrant({ grants }: GrantStatus): string | undefined {
	const devices = Object.keys(grants ?? {}).filter(
		(kind) => isDeviceGrant(kind) && grants?.[kind] === true
	);
	return devices.length === 1 ? devices[0] : undefined;
}
