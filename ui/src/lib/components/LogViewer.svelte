<script lang="ts">
	import { onMount } from 'svelte';
	import { Button } from '$lib/components/ui/button';
	import { Input } from '$lib/components/ui/input';
	import * as api from '$lib/api';
	import { toast } from '$lib/player.svelte';
	import { t } from '$lib/i18n.svelte';
	import {
		LOG_FETCH_LIMIT,
		LOG_VISIBLE_LIMIT,
		formatLogBytes,
		formatLogTime,
		logsAsText,
		type LogLevelFilter,
		type LogSourceFilter
	} from '$lib/diagnostics';

	let log = $state<api.LogSnapshot | null>(null);
	let loading = $state(false);
	let error = $state('');
	let level = $state<LogLevelFilter>('warn');
	let source = $state<LogSourceFilter>('all');
	let query = $state('');

	const entries = $derived(log?.entries ?? []);
	const visible = $derived(entries.slice(0, LOG_VISIBLE_LIMIT));

	const levels: { id: LogLevelFilter; label: string }[] = [
		{ id: 'all', label: t('Everything') },
		{ id: 'warn', label: t('Warnings +') },
		{ id: 'error', label: t('Errors') }
	];
	const sources: { id: LogSourceFilter; label: string }[] = [
		{ id: 'all', label: t('Both') },
		{ id: 'host', label: t('Backend') },
		{ id: 'client', label: t('Interface') }
	];

	async function refresh() {
		loading = true;
		error = '';
		try {
			log = await api.getLogs({ level, source, query, limit: LOG_FETCH_LIMIT });
		} catch (e) {
			error = String(e);
		} finally {
			loading = false;
		}
	}

	async function copyAll() {
		try {
			await navigator.clipboard.writeText(logsAsText(entries));
			toast.success(`${entries.length} ${t('log lines copied')}`);
		} catch (e) {
			toast.error(String(e));
		}
	}

	function setLevel(next: LogLevelFilter) {
		level = next;
		refresh();
	}

	function setSource(next: LogSourceFilter) {
		source = next;
		refresh();
	}

	onMount(refresh);
</script>

<div class="space-y-3" data-ryo-log-viewer>
	<div class="flex flex-wrap items-center gap-2">
		<div class="min-w-0 flex-1">
			<div class="text-sm font-medium">
				{log ? `${log.errors} ${t('errors')} · ${log.warnings} ${t('warnings recorded')}` : '—'}
			</div>
			<div class="truncate font-mono text-xs text-muted-foreground" title={log?.path}>
				{log?.path ? `${log.path} (${formatLogBytes(log.fileBytes)})` : t('Log file not available')}
			</div>
		</div>
		<Button variant="outline" size="sm" onclick={() => api.openLogsFolder().catch((e) => toast.error(String(e)))}>{t('Open logs folder')}</Button>
		<Button variant="outline" size="sm" disabled={!entries.length} onclick={copyAll}>{t('Copy all')}</Button>
		<Button variant="ghost" size="sm" disabled={loading} onclick={refresh}>{loading ? t('Refreshing…') : t('Refresh')}</Button>
	</div>

	<div class="flex flex-wrap items-center gap-2">
		<div class="flex gap-1" role="group" aria-label={t('Log level')}>
			{#each levels as option (option.id)}
				<Button variant={level === option.id ? 'default' : 'outline'} size="sm" aria-pressed={level === option.id} onclick={() => setLevel(option.id)}>{option.label}</Button>
			{/each}
		</div>
		<div class="flex gap-1" role="group" aria-label={t('Log source')}>
			{#each sources as option (option.id)}
				<Button variant={source === option.id ? 'default' : 'outline'} size="sm" aria-pressed={source === option.id} onclick={() => setSource(option.id)}>{option.label}</Button>
			{/each}
		</div>
		<form
			class="flex min-w-48 flex-1 gap-1"
			onsubmit={(e) => {
				e.preventDefault();
				refresh();
			}}
		>
			<Input bind:value={query} placeholder={t('Search messages…')} aria-label={t('Search log messages')} class="h-8" />
			<Button type="submit" variant="outline" size="sm" disabled={loading}>{t('Search')}</Button>
		</form>
	</div>

	<p class="text-sm" role="status" aria-live="polite">
		{#if error}
			<span class="text-destructive">{error}</span>
		{:else if !loading && log && !entries.length}
			<span class="text-muted-foreground">{t('Nothing here. No failures have been recorded with these filters.')}</span>
		{/if}
	</p>

	{#if visible.length}
		<ul class="max-h-80 divide-y overflow-y-auto rounded border" aria-label={t('Log entries, newest first')}>
			{#each visible as entry, i (`${entry.ts}-${i}`)}
				<li class="space-y-0.5 px-2 py-1.5 font-mono text-xs">
					<div class="flex min-w-0 items-center gap-2 text-muted-foreground">
						<span
							class="size-2 shrink-0 rounded-full {entry.level === 'error' ? 'bg-destructive' : 'bg-amber-500'}"
							aria-label={entry.level}
							role="img"
						></span>
						<span class="shrink-0">{formatLogTime(entry.ts)}</span>
						<span class="min-w-0 truncate" title={`${entry.source} ${entry.target}`}>{entry.source} · {entry.target}</span>
					</div>
					<div class="break-words pl-4">{entry.message}</div>
				</li>
			{/each}
		</ul>
		{#if entries.length > LOG_VISIBLE_LIMIT}
			<p class="text-xs text-muted-foreground">
				{t('Showing the newest')} {LOG_VISIBLE_LIMIT} / {entries.length}. {t('Narrow with the filters or open the file.')}
			</p>
		{/if}
	{/if}
</div>
