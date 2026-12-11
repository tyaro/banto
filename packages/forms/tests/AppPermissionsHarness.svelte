<script lang="ts">
	import AppPermissionsField from '../src/fields/AppPermissionsField.svelte';
	import type {
		AppPermissionsAccount,
		AppPermissionsClient,
		AppPermissionsDiff
	} from '../src/fields/appPermissions';

	// Plays the host: holds the account and hands over `next` on "refresh"
	// (a new object each time, as a host that reads the account again does).
	interface Props {
		client: AppPermissionsClient;
		initial: AppPermissionsAccount;
		next: AppPermissionsAccount;
		onreload?: () => void;
		onsaved?: (diff: AppPermissionsDiff, kind: string) => void;
	}
	let { client, initial, next, onreload, onsaved }: Props = $props();
	// svelte-ignore state_referenced_locally
	let account = $state<AppPermissionsAccount>(initial);
</script>

<AppPermissionsField {client} {account} {onreload} {onsaved} />
<button type="button" data-testid="refresh" onclick={() => (account = { ...next })}>refresh</button>
