<script lang="ts">
	import { onMount } from 'svelte';
	import { Button } from '$lib/components/ui/button';
	import { Input } from '$lib/components/ui/input';
	import { Switch } from '$lib/components/ui/switch';
	import RyokuPageHeader from '$lib/components/RyokuPageHeader.svelte';
	import * as api from '$lib/api';
	import { toast } from '$lib/player.svelte';
	import { t } from '$lib/i18n.svelte';
	import { thumb } from '$lib/thumb';
	import {
		canRetryJob,
		failureSuggestsUpdate,
		jobStatusLabel,
		missingToolCommands,
		orderJobs,
		ytDlpLooksStale
	} from '$lib/downloads';

	let tools = $state<api.DownloadTools | null>(null);
	let checking = $state(false);
	let snapshot = $state<api.DownloadsSnapshot | null>(null);
	let settings = $state<api.DownloadSettings | null>(null);
	let saving = $state(false);
	let folder = $state('');

	const FORMATS: { id: api.DownloadFormat; label: string }[] = [
		{ id: 'original', label: t('Original (no conversion)') },
		{ id: 'mp3', label: 'MP3 320k' },
		{ id: 'opus', label: 'Opus 160k' }
	];
	let error = $state('');

	let managing = $state<api.DownloadTool | null>(null);

	const jobs = $derived(orderJobs(snapshot?.jobs ?? []));
	const commands = $derived(missingToolCommands(tools));
	const staleYtDlp = $derived(ytDlpLooksStale(tools?.ytDlp.version ?? null, new Date()));
	const failedNeedsUpdate = $derived(jobs.history.slice(0, 10).some(failureSuggestsUpdate));

	async function manage(tool: api.DownloadTool, update: boolean) {
		managing = tool;
		try {
			toast.success(await api.manageDownloadTool(tool, update));
		} catch (e) {
			toast.error(String(e));
		} finally {
			managing = null;
			await checkTools();
		}
	}
	const readout = $derived([
		`ACTIVE|${snapshot?.activeCount ?? 0}`,
		`QUEUED|${snapshot?.queuedCount ?? 0}`,
		`TOOLS|${tools ? (tools.ready ? 'READY' : 'MISSING') : '…'}`
	]);

	async function checkTools() {
		checking = true;
		try {
			tools = await api.getDownloadTools();
		} catch (e) {
			toast.error(String(e));
		} finally {
			checking = false;
		}
	}

	async function load() {
		try {
			[snapshot, settings] = await Promise.all([api.getDownloads(), api.getDownloadSettings()]);
			folder = settings.path;
		} catch (e) {
			error = String(e);
		}
	}

	/** Applies like the Settings dialog: each choice saves at once. A rejected change reverts. */
	async function update(patch: Partial<api.DownloadSettings>, announce = false) {
		if (!settings) return;
		const previous = settings;
		settings = { ...settings, ...patch };
		saving = true;
		try {
			settings = await api.setDownloadSettings(settings);
			folder = settings.path;
			if (announce) toast.success(t('Download settings saved'));
		} catch (e) {
			settings = previous;
			toast.error(String(e));
		} finally {
			saving = false;
		}
	}

	async function act(action: () => Promise<unknown>) {
		try {
			await action();
		} catch (e) {
			toast.error(String(e));
		}
	}

	async function copy(text: string) {
		try {
			await navigator.clipboard.writeText(text);
			toast.success(t('Command copied'));
		} catch (e) {
			toast.error(String(e));
		}
	}

	onMount(() => {
		checkTools();
		load();
		const unlisten = api.onDownloadsChanged((next) => (snapshot = next));
		return () => {
			unlisten.then((stop) => stop());
		};
	});
</script>

<div class="ryo-route-page">
	<RyokuPageHeader
		eyebrow="MUSIC / OFFLINE"
		title={t('Downloads')}
		blurb={t('Save tracks to a folder on this computer. Downloads keep running when the window is closed.')}
		code="DOWNLOADS · QUEUE"
		artSub="OFFLINE"
		{readout}
	/>

	<div class="mx-auto max-w-4xl space-y-6 px-4 pb-10">
		<section class="rounded border p-4" aria-labelledby="dl-tools">
			<div class="flex flex-wrap items-center justify-between gap-2">
				<h2 id="dl-tools" class="font-medium">{t('Required tools')}</h2>
				<Button variant="ghost" size="sm" disabled={checking} onclick={checkTools}>{checking ? t('Checking…') : t('Check again')}</Button>
			</div>
			<p class="mt-1 text-sm text-muted-foreground">
				{t('yt-dlp fetches the audio; FFmpeg extracts, converts and tags it. Ryotunes Omni does not ship them: Install and Update use winget, which gets them from their publishers.')}
			</p>
			{#if tools}
				<ul class="mt-3 space-y-2 text-sm">
					{#each [{ id: 'yt-dlp' as const, label: 'yt-dlp', status: tools.ytDlp }, { id: 'ffmpeg' as const, label: 'FFmpeg', status: tools.ffmpeg }] as tool (tool.id)}
						<li class="flex flex-wrap items-center gap-2">
							<span class="w-16 font-medium">{tool.label}</span>
							<span class="min-w-0 flex-1 truncate font-mono text-xs {tool.status.version ? '' : 'text-destructive'}" title={tool.status.version ?? ''}>{tool.status.version ?? t('Not found')}</span>
							<Button
								variant={tool.status.version ? 'ghost' : 'default'}
								size="sm"
								disabled={managing !== null}
								onclick={() => manage(tool.id, !!tool.status.version)}
							>
								{managing === tool.id ? t('Working…') : tool.status.version ? t('Update') : t('Install')}
							</Button>
						</li>
					{/each}
				</ul>
				{#if staleYtDlp || failedNeedsUpdate}
					<p class="mt-2 text-sm" role="status">
						{failedNeedsUpdate
							? t('A download failed in a way an older yt-dlp often causes. Updating it usually fixes this.')
							: t('Your yt-dlp is more than two weeks old. YouTube changes often break older versions; consider updating.')}
					</p>
				{/if}
				{#if commands.length}
					<div class="mt-3 space-y-2" role="status">
						<p class="text-sm">{t('Install installs through winget. If winget is not available, run these from a terminal, then press Check again:')}</p>
						{#each commands as command (command)}
							<div class="flex items-center gap-2">
								<code class="flex-1 overflow-x-auto rounded border bg-muted/40 px-2 py-1 font-mono text-xs">{command}</code>
								<Button variant="outline" size="sm" onclick={() => copy(command)} aria-label={`${t('Copy')}: ${command}`}>{t('Copy')}</Button>
							</div>
						{/each}
					</div>
				{/if}
			{/if}
		</section>

		{#if settings}
			<section class="rounded border p-4" aria-labelledby="dl-settings">
				<h2 id="dl-settings" class="font-medium">{t('Settings')}</h2>
				<div class="mt-3 space-y-4 text-sm">
					<form
						class="space-y-1"
						onsubmit={(event) => {
							event.preventDefault();
							update({ path: folder }, true);
						}}
					>
						<label for="dl-folder">{t('Download folder')}</label>
						<div class="flex flex-wrap gap-2">
							<Input id="dl-folder" bind:value={folder} class="min-w-64 flex-1 font-mono text-xs" />
							<Button type="submit" size="sm" disabled={saving || folder === settings.path}>{t('Save')}</Button>
							<Button type="button" variant="outline" size="sm" onclick={() => act(api.openDownloadFolder)}>{t('Open folder')}</Button>
						</div>
					</form>
					<div class="space-y-1">
						<div id="dl-format">{t('Format')}</div>
						<div class="flex flex-wrap gap-2" role="group" aria-labelledby="dl-format">
							{#each FORMATS as option (option.id)}
								<Button
									variant={settings.format === option.id ? 'default' : 'outline'}
									size="sm"
									aria-pressed={settings.format === option.id}
									disabled={saving}
									onclick={() => update({ format: option.id })}>{option.label}</Button
								>
							{/each}
						</div>
					</div>
					<div class="space-y-1">
						<div id="dl-workers">{t('Simultaneous downloads')}</div>
						<div class="flex gap-2" role="group" aria-labelledby="dl-workers">
							{#each [1, 2, 3, 4] as n (n)}
								<Button
									variant={settings.workers === n ? 'default' : 'outline'}
									size="sm"
									aria-pressed={settings.workers === n}
									disabled={saving}
									onclick={() => update({ workers: n })}>{n}</Button
								>
							{/each}
						</div>
					</div>
					<div class="flex items-center justify-between gap-4">
						<label for="dl-organize">{t('Folder per artist')}</label>
						<Switch id="dl-organize" checked={settings.organizeByArtist} disabled={saving} onCheckedChange={(value) => update({ organizeByArtist: value })} />
					</div>
					<div class="flex items-center justify-between gap-4">
						<label for="dl-embed">{t('Embed title, artist and cover')}</label>
						<Switch id="dl-embed" checked={settings.embedMetadata} disabled={saving} onCheckedChange={(value) => update({ embedMetadata: value })} />
					</div>
				</div>
			</section>
		{/if}

		{#if error}<p class="text-sm text-destructive" role="alert">{error}</p>{/if}

		<section aria-labelledby="dl-queue">
			<div class="flex items-center justify-between gap-2">
				<h2 id="dl-queue" class="font-medium">{t('Queue')}</h2>
				{#if jobs.history.length}
					<Button variant="ghost" size="sm" onclick={() => act(api.clearDownloadHistory)}>{t('Clear history')}</Button>
				{/if}
			</div>
			{#if !jobs.active.length && !jobs.history.length}
				<p class="mt-2 text-sm text-muted-foreground">{t('Nothing downloaded yet. Use "Download" in any track menu.')}</p>
			{/if}
			<ul class="mt-2 divide-y rounded border" aria-label={t('Downloads')}>
				{#each [...jobs.active, ...jobs.history] as job (job.id)}
					<li class="flex items-center gap-3 px-3 py-2">
						{#if job.thumbnail}
							<img src={thumb(job.thumbnail, 80)} alt="" class="size-10 shrink-0 rounded object-cover" loading="lazy" />
						{/if}
						<div class="min-w-0 flex-1">
							<div class="truncate text-sm font-medium">{job.title}</div>
							<div class="truncate text-xs text-muted-foreground">
								{job.artists}{job.collection ? ` · ${job.collection}` : ''} · {job.source}
							</div>
							{#if job.status === 'downloading'}
								<div class="mt-1 h-1 rounded bg-muted" role="progressbar" aria-valuenow={job.progress} aria-valuemin={0} aria-valuemax={100} aria-label={job.title}>
									<div class="h-1 rounded bg-primary" style="width:{Math.min(100, job.progress)}%"></div>
								</div>
							{/if}
							{#if job.error}<div class="mt-1 text-xs text-destructive">{job.error}</div>{/if}
						</div>
						<span class="shrink-0 font-mono text-xs text-muted-foreground">{t(jobStatusLabel(job))}</span>
						<div class="flex shrink-0 gap-1">
							{#if job.status === 'queued' || job.status === 'downloading'}
								<Button variant="ghost" size="sm" onclick={() => act(() => api.cancelDownload(job.id))}>{t('Cancel')}</Button>
							{:else if canRetryJob(job)}
								<Button variant="ghost" size="sm" onclick={() => act(() => api.retryDownload(job.id))}>{t('Retry')}</Button>
							{:else if job.status === 'completed'}
								<Button variant="ghost" size="sm" onclick={() => act(() => api.openDownload(job.id))}>{t('Show')}</Button>
							{/if}
						</div>
					</li>
				{/each}
			</ul>
		</section>
	</div>
</div>
