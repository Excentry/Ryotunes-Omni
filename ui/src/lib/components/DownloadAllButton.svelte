<script lang="ts">
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { Download04Icon } from '@hugeicons/core-free-icons';
	import * as api from '$lib/api';
	import type { SongItem } from '$lib/api';
	import { toast } from '$lib/player.svelte';
	import { t } from '$lib/i18n.svelte';
	import { collectionEntries } from '$lib/downloads';

	let {
		items,
		name,
		kind,
		partial = false,
		class: className = ''
	}: {
		items: SongItem[];
		name: string;
		kind: 'album' | 'playlist';
		/** More tracks exist than are loaded; only the loaded ones are queued. */
		partial?: boolean;
		class?: string;
	} = $props();

	let busy = $state(false);
	const entries = $derived(collectionEntries(items, name, kind));

	async function download() {
		busy = true;
		try {
			const result = await api.enqueueCollection(entries);
			const parts = [`${result.added} ${t('added to downloads')}`];
			if (result.alreadyDownloaded) parts.push(`${result.alreadyDownloaded} ${t('already downloaded')}`);
			if (result.skipped) parts.push(`${result.skipped} ${t('skipped')}`);
			toast.success(parts.join(' · ') + (partial ? ` — ${t('only the loaded tracks')}` : ''));
		} catch (e) {
			toast.error(String(e));
		} finally {
			busy = false;
		}
	}
</script>

<button
	class={className}
	onclick={download}
	disabled={busy || !entries.length}
	aria-label={`${t('Download all')}: ${name}`}
>
	<HugeiconsIcon icon={Download04Icon} class="h-4 w-4" />
	{busy ? t('Adding…') : t('Download all')}
</button>
