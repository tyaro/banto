<script lang="ts">
	/**
	 * The three boxes of a password change (current, new, new again), shared by
	 * the settings screen and the forced change (Issue #1351). The form, its
	 * buttons and its error belong to the caller.
	 */
	import { PasswordInput } from '@banto/forms';
	import { passwordInputMessages } from '#lib/banto/i18n.js';
	import * as m from '#lib/paraglide/messages.js';

	let {
		currentPassword = $bindable(''),
		newPassword = $bindable(''),
		newPasswordConfirm = $bindable('')
	}: { currentPassword?: string; newPassword?: string; newPasswordConfirm?: string } = $props();

	// Ids for the password boxes' sibling labels (a wrapping <label> would take the eye button's name).
	const uid = $props.id();
</script>

<div class="banto-field banto-field--stacked">
	<PasswordInput
		id="{uid}-pw-1"
		class="banto-field-control"
		placeholder=" "
		bind:value={currentPassword}
		autocomplete="current-password"
		messages={passwordInputMessages()}
	/>
	<label class="banto-field-label" for="{uid}-pw-1">{m['settings.currentPassword']()}</label>
</div>
<div class="banto-field banto-field--stacked">
	<PasswordInput
		id="{uid}-pw-2"
		class="banto-field-control"
		placeholder=" "
		bind:value={newPassword}
		autocomplete="new-password"
		messages={passwordInputMessages()}
	/>
	<label class="banto-field-label" for="{uid}-pw-2">{m['common.newPasswordMinLabel']()}</label>
</div>
<div class="banto-field banto-field--stacked">
	<PasswordInput
		id="{uid}-pw-3"
		class="banto-field-control"
		placeholder=" "
		bind:value={newPasswordConfirm}
		autocomplete="new-password"
		messages={passwordInputMessages()}
	/>
	<label class="banto-field-label" for="{uid}-pw-3">{m['settings.newPasswordConfirm']()}</label>
</div>
