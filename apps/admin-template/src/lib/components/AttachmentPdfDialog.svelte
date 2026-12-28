<!--
	One PDF attachment in a dialog, drawn by `@banto/pdf-viewer-svelte`
	(ADR-0041, docs/recipes/pdf-viewer.md). `item` opens it, `null` closes it.
	Closing unmounts the viewer and lets the bytes go. What is read, and which
	late answers are dropped, is `lib/banto/attachmentPdf.ts`.

	The dialog is moved to `<body>`: this component is used inside the list's
	drawer and inside cards, and a `backdrop-filter` on those (the glass preset
	asks for one) would confine a fixed overlay to them.

	The scaffold removes this file with the attachments or with the PDF viewer.
-->
<script lang="ts">
	import { onDestroy, untrack } from 'svelte';
	import { resolve } from '$app/paths';
	import { PdfViewer, pdfjsAssetUrls } from '@banto/pdf-viewer-svelte';
	import { Modal } from '@banto/ui';
	import * as m from '#lib/paraglide/messages.js';
	import {
		createAttachmentPdf,
		saveBlob,
		type AttachmentPdfState
	} from '#lib/banto/attachmentPdf.js';
	import { getAttachmentBlob, type AttachmentMeta } from '#lib/banto/attachmentsAdmin.js';
	import { pdfViewerMessages } from '#lib/banto/pdfViewerMessages.js';
	import { whileLive } from '#lib/resource/sessionUpload.js';

	interface Props {
		item: AttachmentMeta | null;
		/** Whether the session the caller was mounted for is still the live one. */
		live: () => boolean;
		onclose: () => void;
	}

	let { item, live, onclose }: Props = $props();

	const assets = pdfjsAssetUrls(`${resolve('/')}pdfjs/`);
	const viewerMessages = pdfViewerMessages();

	let view = $state.raw<AttachmentPdfState>({ status: 'closed' });
	// Derived, so that the viewer sees a change only when the bytes change: it
	// opens its `data` again each time the prop is invalidated.
	const data = $derived(view.status === 'ready' ? view.data : null);
	/** Kept while the dialog fades out. */
	let title = $state('');

	const pdf = createAttachmentPdf({
		read: (target) =>
			whileLive(
				getAttachmentBlob,
				(): boolean => live(),
				() => m['connection.saveFailed']()
			)(target),
		live: () => live(),
		reason: (error) =>
			error instanceof Error && error.message ? error.message : m['attachments.unknownError'](),
		onChange: (next) => (view = next),
		onEnded: () => onclose(),
		save: saveBlob
	});

	$effect(() => {
		const target = item;
		untrack(() => {
			if (!target) return pdf.close();
			title = target.fileName;
			void pdf.open(target);
		});
	});
	onDestroy(() => pdf.close());

	function toBody(node: HTMLElement) {
		document.body.appendChild(node);
		return () => node.remove();
	}
</script>

<!-- The outer element stays where the component is; only the inner one moves. -->
<div hidden>
	<div {@attach toBody}>
		<Modal
			open={view.status !== 'closed'}
			{title}
			width="960px"
			messages={{ overlayClose: () => m['common.close']() }}
			{onclose}
		>
			{#if view.status !== 'closed'}
				<div class="content" data-testid="attachment-pdf" data-status={view.status}>
					{#if view.status === 'loading'}
						<p class="message" role="status">{m['attachments.loading']()}</p>
					{:else if view.status === 'failed'}
						<p class="message" role="alert">{view.reason}</p>
						<button
							type="button"
							class="banto-btn banto-btn--primary action"
							onclick={() => pdf.retry()}
						>
							{m['attachments.retry']()}
						</button>
					{:else}
						<div class="viewer">
							<PdfViewer
								{data}
								{...assets}
								messages={viewerMessages}
								onerror={({ kind }) => {
									if (kind === 'open') pdf.markUnreadable();
								}}
							/>
						</div>
						{#if view.unreadable}
							<button
								type="button"
								class="banto-btn banto-btn--secondary action"
								onclick={() => pdf.download()}
							>
								{m['attachments.download']()}
							</button>
						{/if}
					{/if}
				</div>
			{/if}
		</Modal>
	</div>
</div>

<style>
	.content {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-3);
		height: min(70vh, 720px);
	}

	.viewer {
		flex: 1;
		min-height: 0;
	}

	.message {
		margin: 0;
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-md);
		overflow-wrap: anywhere;
	}

	.action {
		align-self: flex-start;
	}
</style>
