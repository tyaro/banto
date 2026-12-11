<script lang="ts">
	import AppPermissionsField from '../src/fields/AppPermissionsField.svelte';
	import type { AppPermissionsAccount, AppPermissionsClient } from '../src/fields/appPermissions';

	// Plays the host: holds the account and hands over a newer one on "refresh".
	interface Props {
		client: AppPermissionsClient;
		initial: AppPermissionsAccount;
		next: AppPermissionsAccount;
		onreload?: () => void;
	}
	let { client, initial, next, onreload }: Props = $props();
	// svelte-ignore state_referenced_locally
	let account = $state<AppPermissionsAccount>(initial);
</script>

<AppPermissionsField {client} {account} {onreload} />
<button type="button" data-testid="refresh" onclick={() => (account = next)}>refresh</button>
