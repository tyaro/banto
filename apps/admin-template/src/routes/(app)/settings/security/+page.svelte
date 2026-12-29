<script lang="ts">
	/**
	 * セキュリティカテゴリのルート（settings-routes step 2）。カードごとに出し分ける
	 * （`securityCards.ts`）: 認証モードは SecuritySection.svelte（デスクトップ版だけ）、
	 * ログイン中のセッションは SessionsCard.svelte（管理者だけ、#1363）。
	 */
	import * as m from '#lib/paraglide/messages.js';
	import SecuritySection from '../SecuritySection.svelte';
	import SessionsCard from '../SessionsCard.svelte';

	let { data } = $props();
</script>

<section id="security" class="settings-section" aria-labelledby="security-heading">
	<h2 id="security-heading" class="section-heading">{m['settings.sectionSecurity']()}</h2>
	{#if data.securityCards.authMode}
		<SecuritySection />
	{/if}
	{#if data.securityCards.sessions}
		<SessionsCard />
	{/if}
</section>
