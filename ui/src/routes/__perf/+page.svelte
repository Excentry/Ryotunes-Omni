<script lang="ts">
	import { dev } from '$app/environment';
	import { onMount, tick } from 'svelte';
	import { filterSongItems, indexSongs, match } from '$lib/localsearch';
	import type { SongItem } from '$lib/api';
	import { ROW_PX, rowWindow } from '$lib/rows';
	import TrackRow from '$lib/components/TrackRow.svelte';

	type Summary = {
		p50Ms: number;
		p95Ms: number;
		maxMs: number;
	};

	type Result = {
		size: number;
		coldSearchMs: number;
		indexMs: number;
		search: Record<string, Summary>;
		controlDispatch: Summary;
		control: Summary;
		scroll: Summary;
		list: Summary;
		artwork: Summary;
		renderedRows: number;
	};

	type TraceHook = {
		target: string;
		waiting: string;
		done: string;
		release?: () => void;
		summary?: Summary;
		searchDiagnostic?: SearchDiagnostic;
	};

	type SearchDiagnostic = {
		rows: number;
		indexMs: number;
		repeatedIndexMs: number;
		firstFuzzy: { ms: number; matches: number };
		substring: { ms: number; matches: number };
		prefix: { ms: number; matches: number };
		repeatedFuzzy: { ms: number; matches: number };
	};

	const sizes = [1_000, 10_000, 50_000];
	const samples = 100;
	const warmup = 10;
	const viewportPx = 560;
	const artworkPalette = Array.from({ length: 24 }, (_, index) => {
		const hue = index * 47 % 360;
		const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96"><rect width="96" height="96" fill="hsl(${hue} 58% 42%)"/><circle cx="48" cy="48" r="26" fill="hsl(${(hue + 120) % 360} 70% 76%)"/></svg>`;
		return `data:image/svg+xml,${encodeURIComponent(svg)}`;
	});
	let status = $state('Ready');
	let results = $state<Result[]>([]);
	let activeSongs = $state.raw<SongItem[]>([]);
	let activeSize = $state(0);
	let scrollTop = $state(0);
	let controlCount = $state(0);
	let controlButton = $state<HTMLButtonElement>();
	let scroller = $state<HTMLDivElement>();

	const syntheticSongs: SongItem[] = Array.from({ length: Math.max(...sizes) }, (_, index) => ({
		video_id: `w71-${index}`,
		title: `Synthetic Track ${String(index).padStart(5, '0')}`,
		artists: `Artist ${index % 1_000}`,
		album: `Album ${index % 500}`,
		thumbnail: artworkPalette[index % artworkPalette.length]
	}) as SongItem);

	const windowed = $derived(rowWindow(scrollTop, viewportPx, activeSize));
	const visibleRows = $derived(
		Array.from({ length: windowed.end - windowed.start }, (_, offset) => windowed.start + offset)
	);

	function summarize(values: number[]): Summary {
		const sorted = [...values].sort((a, b) => a - b);
		return {
			p50Ms: sorted[Math.ceil(sorted.length * 0.5) - 1],
			p95Ms: sorted[Math.ceil(sorted.length * 0.95) - 1],
			maxMs: sorted.at(-1) ?? 0
		};
	}

	function frame(): Promise<void> {
		return new Promise((resolve) => requestAnimationFrame(() => resolve()));
	}

	function decodeImage(image: HTMLImageElement): Promise<void> {
		return new Promise((resolve, reject) => {
			const timeout = window.setTimeout(() => reject(new Error('Artwork decode exceeded 5 seconds')), 5_000);
			image.decode().then(
				() => {
					window.clearTimeout(timeout);
					resolve();
				},
				(error) => {
					window.clearTimeout(timeout);
					reject(error);
				}
			);
		});
	}

	async function measure(operation: () => void | Promise<void>): Promise<Summary> {
		for (let i = 0; i < warmup; i += 1) await operation();
		const values: number[] = [];
		for (let i = 0; i < samples; i += 1) {
			const start = performance.now();
			await operation();
			values.push(performance.now() - start);
		}
		return summarize(values);
	}

	async function measureArtwork(size: number, container: HTMLDivElement): Promise<Summary> {
		let imageRun = 0;
		const images = Array.from(container.querySelectorAll('img')).slice(0, 24);
		if (images.length !== 24) throw new Error(`Expected 24 rendered TrackRow artworks; found ${images.length}`);
		return measure(async () => {
			const run = imageRun++;
			await Promise.all(images.map((image, index) => {
				const hue = ((index * 47) + size) % 360;
				const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" data-run="${run}-${index}"><rect width="96" height="96" fill="hsl(${hue} 58% 42%)"/><circle cx="48" cy="48" r="26" fill="hsl(${(hue + 120) % 360} 70% 76%)"/></svg>`;
				image.loading = 'eager';
				image.decoding = 'async';
				image.src = `data:image/svg+xml,${encodeURIComponent(svg)}`;
				return decodeImage(image);
			}));
		});
	}

	function waitForTrace(phase: string): Promise<boolean> {
		const hook = (window as Window & { __W71_TRACE_HOOK__?: TraceHook }).__W71_TRACE_HOOK__;
		if (!hook || hook.target !== phase) return Promise.resolve(false);
		hook.waiting = phase;
		return new Promise((resolve) => {
			hook.release = () => {
				hook.waiting = '';
				resolve(true);
			};
		});
	}

	function finishTrace(phase: string, summary: Summary, shouldStop: boolean) {
		const hook = (window as Window & { __W71_TRACE_HOOK__?: TraceHook }).__W71_TRACE_HOOK__;
		if (!hook || hook.target !== phase) return false;
		hook.summary = summary;
		hook.done = phase;
		return shouldStop;
	}

	function diagnoseSearch(): SearchDiagnostic {
		const items = activeSongs;
		const indexStart = performance.now();
		const index = indexSongs(items);
		const indexMs = performance.now() - indexStart;
		const measureMatch = (query: string) => {
			const start = performance.now();
			const matches = match(index, query);
			return { ms: performance.now() - start, matches: matches.length };
		};
		const firstFuzzy = measureMatch('synthetik');
		const substring = measureMatch('synthetic');
		const prefix = measureMatch('synthetic track 000');
		const repeatedFuzzy = measureMatch('synthetik');
		const repeatedIndexStart = performance.now();
		indexSongs(items);
		const repeatedIndexMs = performance.now() - repeatedIndexStart;
		return {
			rows: items.length,
			indexMs,
			repeatedIndexMs,
			firstFuzzy,
			substring,
			prefix,
			repeatedFuzzy
		};
	}

	function finishSearchDiagnostic(phase: string, diagnostic: SearchDiagnostic) {
		const hook = (window as Window & { __W71_TRACE_HOOK__?: TraceHook }).__W71_TRACE_HOOK__;
		if (!hook || hook.target !== phase) return false;
		hook.searchDiagnostic = diagnostic;
		hook.done = phase;
		return true;
	}

	async function run(runSizes = sizes) {
		if (!dev || status === 'Running') return;
		const button = controlButton;
		const scrollContainer = scroller;
		if (!button || !scrollContainer) throw new Error('W71 controls were not mounted');
		status = 'Running';
		results = [];

		try {
			for (const size of runSizes) {
				activeSize = size;
				activeSongs = syntheticSongs.slice(0, size);
				scrollTop = 0;
				await tick();

				const searchDiagnosticPhase = `${size}:search-diagnostic`;
				const traceSearchDiagnostic = await waitForTrace(searchDiagnosticPhase);
				if (traceSearchDiagnostic) {
					finishSearchDiagnostic(searchDiagnosticPhase, diagnoseSearch());
					status = 'Complete';
					return;
				}

				const coldSearchPhase = `${size}:cold-search`;
				const traceColdSearch = await waitForTrace(coldSearchPhase);
				performance.mark(`W71:${size}:cold-search:start`);
				const coldSearchStart = performance.now();
				filterSongItems(activeSongs, 'synthetik');
				const coldSearchMs = performance.now() - coldSearchStart;
				performance.mark(`W71:${size}:cold-search:end`);
				if (finishTrace(coldSearchPhase, {
					p50Ms: coldSearchMs,
					p95Ms: coldSearchMs,
					maxMs: coldSearchMs
				}, traceColdSearch)) {
					status = 'Complete';
					return;
				}
				const indexStart = performance.now();
				indexSongs(activeSongs);
				const indexMs = performance.now() - indexStart;
				const search: Record<string, Summary> = {};
				for (const query of ['synthetic track 000', 'artist 42', 'synthetik']) {
					search[query] = await measure(() => {
						filterSongItems(activeSongs, query);
					});
				}

				const controlDispatch = await measure(async () => {
					button.click();
					await tick();
				});

				const controlPhase = `${size}:control`;
				const traceControl = await waitForTrace(controlPhase);
				performance.mark(`W71:${size}:control:start`);
				const control = await measure(async () => {
					button.click();
					await tick();
					await frame();
				});
				performance.mark(`W71:${size}:control:end`);
				if (finishTrace(controlPhase, control, traceControl)) {
					status = 'Complete';
					return;
				}

				let scrollSample = 0;
				const scrollPhase = `${size}:scroll`;
				const traceScroll = await waitForTrace(scrollPhase);
				performance.mark(`W71:${size}:scroll:start`);
				const scroll = await measure(async () => {
					scrollSample = (scrollSample + 37) % Math.max(1, size * ROW_PX - viewportPx);
					scrollContainer.scrollTop = scrollSample;
					scrollContainer.dispatchEvent(new Event('scroll'));
					await tick();
					await frame();
				});
				performance.mark(`W71:${size}:scroll:end`);
				if (finishTrace(scrollPhase, scroll, traceScroll)) {
					status = 'Complete';
					return;
				}

				const listPhase = `${size}:list`;
				const traceList = await waitForTrace(listPhase);
				performance.mark(`W71:${size}:list:start`);
				const list = await measure(async () => {
					scrollTop = (scrollTop + 83) % Math.max(1, size * ROW_PX - viewportPx);
					await tick();
					await frame();
				});
				performance.mark(`W71:${size}:list:end`);
				if (finishTrace(listPhase, list, traceList)) {
					status = 'Complete';
					return;
				}

				const artwork = await measureArtwork(size, scrollContainer);
				results = [
					...results,
					{
						size,
						coldSearchMs,
						indexMs,
						search,
						controlDispatch,
						control,
						scroll,
						list,
						artwork,
						renderedRows: visibleRows.length
					}
				];
			}

			const result = {
				protocol: 'W71',
				date: new Date().toISOString(),
				userAgent: navigator.userAgent,
				visibilityState: document.visibilityState,
				hasFocus: document.hasFocus(),
				viewport: { width: innerWidth, height: innerHeight, devicePixelRatio },
				samples,
				warmup,
				artwork: '24 unique 96x96 inline SVG images decoded in parallel; no network',
				results
			};
			(window as Window & { __W71_RESULT__?: typeof result }).__W71_RESULT__ = result;
			status = 'Complete';
		} catch (error) {
			status = `Failed: ${error instanceof Error ? error.message : String(error)}`;
			throw error;
		}
	}

	async function prepareProfile(size: number, primeSearch = false) {
		if (!dev || !scroller) throw new Error('W71 profile controls were not mounted');
		activeSize = size;
		activeSongs = syntheticSongs.slice(0, size);
		scrollTop = 0;
		scroller.scrollTop = 0;
		await tick();
		if (primeSearch) filterSongItems(activeSongs, 'synthetik');
	}

	async function profile(
		scenario: 'cold-search' | 'warm-search' | 'control' | 'scroll' | 'list',
		repetitions = 3,
		warmupCount = 0
	) {
		if (!dev || !controlButton || !scroller) throw new Error('W71 profile controls were not mounted');
		const profileControl = controlButton;
		const profileScroller = scroller;
		const sample = async () => {
			const start = performance.now();
			if (scenario === 'cold-search' || scenario === 'warm-search') {
				filterSongItems(activeSongs, 'synthetik');
			} else if (scenario === 'control') {
				profileControl.click();
				await tick();
				await frame();
			} else if (scenario === 'scroll') {
				profileScroller.scrollTop += 37;
				profileScroller.dispatchEvent(new Event('scroll'));
				await tick();
				await frame();
			} else {
				scrollTop += 83;
				await tick();
				await frame();
			}
			return performance.now() - start;
		};
		for (let index = 0; index < warmupCount; index += 1) await sample();
		const durations: number[] = [];
		for (let index = 0; index < repetitions; index += 1) {
			durations.push(await sample());
		}
		return {
			scenario,
			size: activeSize,
			warmupCount,
			...summarize(durations),
			durationsMs: durations
		};
	}

	onMount(() => {
		const target = window as Window & {
			__W71_RUN__?: (runSizes?: number[]) => Promise<void>;
			__W71_PREPARE__?: (size: number, primeSearch?: boolean) => Promise<void>;
			__W71_TRACE_HOOK__?: TraceHook;
			__W71_PROFILE__?: (
				scenario: 'cold-search' | 'warm-search' | 'control' | 'scroll' | 'list',
				repetitions?: number,
				warmupCount?: number
			) => Promise<{
				scenario: string;
				size: number;
				warmupCount: number;
				p50Ms: number;
				p95Ms: number;
				maxMs: number;
				durationsMs: number[];
			}>;
			__W71_DIAGNOSE_SEARCH__?: () => SearchDiagnostic;
		};
		target.__W71_RUN__ = run;
		target.__W71_PREPARE__ = prepareProfile;
		target.__W71_PROFILE__ = profile;
		target.__W71_DIAGNOSE_SEARCH__ = diagnoseSearch;
		return () => {
			delete target.__W71_RUN__;
			delete target.__W71_PREPARE__;
			delete target.__W71_PROFILE__;
			delete target.__W71_TRACE_HOOK__;
			delete target.__W71_DIAGNOSE_SEARCH__;
		};
	});
</script>

<svelte:head>
	<title>W71 performance harness</title>
</svelte:head>

{#if dev}
	<main>
		<h1>W71 WebView2 performance harness</h1>
		<p>{status}</p>
		<button bind:this={controlButton} onclick={() => (controlCount += 1)}>
			Control sample {controlCount}
		</button>
		<div bind:this={scroller} class="scroller" onscroll={() => {
			if (scroller) scrollTop = scroller.scrollTop;
		}}>
			<div style={`height: ${windowed.padTop}px`}></div>
			{#each visibleRows as index (index)}
				<TrackRow
					song={activeSongs[index]}
					{index}
					onplay={() => {}}
					showMenu={false}
					hideRating={true}
					contextMenu={false}
				/>
			{/each}
			<div style={`height: ${windowed.padBottom}px`}></div>
		</div>
		<pre>{JSON.stringify(results, null, 2)}</pre>
	</main>
{:else}
	<p>Not available.</p>
{/if}

<style>
	main {
		padding: 24px;
		font: 14px sans-serif;
	}

	.scroller {
		height: 560px;
		overflow: auto;
		margin-block: 16px;
		pointer-events: none;
	}

	pre {
		white-space: pre-wrap;
	}
</style>
