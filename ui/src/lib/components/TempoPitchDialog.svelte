<script lang="ts">
	// "Advanced": tempo, pitch and effects for what's playing, from the player bar's ⋮ menu. Each
	// applies on its own (no Apply button), and none is persisted: mpv comes up at 1.00x / 0 with no
	// effects on every launch, so `playback` plus the core's `audio_fx` are the whole state.
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import {
		AudioWave02Icon,
		FastForwardIcon,
		MinusSignIcon,
		PlusSignIcon
	} from '@hugeicons/core-free-icons';
	import type { IconSvgElement } from '@hugeicons/svelte';
	import { Button } from '$lib/components/ui/button';
	import * as Dialog from '$lib/components/ui/dialog';
	import { inRoom } from '$lib/lt.svelte';
	import * as api from '$lib/api';
	import { playback, setTempoPitch as apply, toast } from '$lib/player.svelte';
	import { t } from '$lib/i18n.svelte';

	let { open = $bindable(false) }: { open: boolean } = $props();

	// Reverb, bass and width ride on the same mpv filter chain as tempo/pitch. Values preview while
	// dragging and apply on release, so a drag rebuilds the chain once instead of per pixel.
	let fx = $state({ reverb: 0, bass: 0, width: 0 });
	/** Last values the backend accepted; a rejected change snaps the sliders back to these. */
	let applied = { reverb: 0, bass: 0, width: 0 };
	const EFFECTS = [
		{ key: 'reverb', label: 'Reverb', min: 0, max: 1, step: 0.05, show: (v: number) => `${Math.round(v * 100)}%` },
		{ key: 'bass', label: 'Bass', min: -6, max: 12, step: 1, show: (v: number) => `${v > 0 ? '+' : ''}${v} dB` },
		{ key: 'width', label: 'Stereo width', min: 0, max: 1, step: 0.05, show: (v: number) => `${Math.round(v * 100)}%` }
	] as const;

	$effect(() => {
		if (!open) return;
		const sync = (current: api.AudioFx) => {
			applied = { reverb: current.reverb, bass: current.bass, width: current.width };
			fx = { ...applied };
			playback.speed = current.speed;
			playback.semitones = current.semitones;
		};
		api.getAudioFx().then(sync).catch(() => {});
		const unlisten = api.onAudioFx(sync);
		return () => {
			unlisten.then((stop) => stop());
		};
	});

	async function commitFx(next: typeof fx) {
		fx = next;
		try {
			await api.setAudioFx({ speed: playback.speed, semitones: playback.semitones, ...next });
			applied = { ...next };
		} catch (e) {
			fx = { ...applied };
			toast.error(String(e));
		}
	}

	// One request for everything: a separate tempo/pitch call would copy the old effects back over
	// the reset, because the core fills the untouched fields from whatever it holds at that moment.
	async function reset() {
		const previous = { speed: playback.speed, semitones: playback.semitones };
		playback.speed = 1;
		playback.semitones = 0;
		try {
			await api.setAudioFx({ speed: 1, semitones: 0, reverb: 0, bass: 0, width: 0 });
			applied = { reverb: 0, bass: 0, width: 0 };
			fx = { ...applied };
		} catch (e) {
			playback.speed = previous.speed;
			playback.semitones = previous.semitones;
			toast.error(String(e));
		}
	}

	// 0.25 → 2.00 in 0.05 steps, and the index is the source of truth. Storing the float and
	// searching the list back for it (Metrolist's version) walks off the end of the array the
	// moment anything sets a speed that isn't one of these 36 exact values.
	const SPEEDS = Array.from({ length: 36 }, (_, i) => Math.round((0.25 + i * 0.05) * 100) / 100);
	const SEMITONES = { min: -12, max: 12 };

	let speedIndex = $derived(Math.max(0, SPEEDS.indexOf(playback.speed)));
</script>

{#snippet stepper(
	icon: IconSvgElement,
	label: string,
	value: string,
	onStep: (dir: number) => void,
	atMin: boolean,
	atMax: boolean
)}
	<div class="flex items-center gap-4">
		<HugeiconsIcon {icon} class="h-5 w-5 shrink-0 text-muted-foreground" />
		<span class="flex-1 text-sm">{label}</span>
		<Button
			variant="ghost"
			size="icon-sm"
			disabled={atMin}
			onclick={() => onStep(-1)}
			aria-label="{t('Decrease')} {label}"
		>
			<HugeiconsIcon icon={MinusSignIcon} class="h-4 w-4" />
		</Button>
		<span class="w-16 text-center font-medium tabular-nums">{value}</span>
		<Button
			variant="ghost"
			size="icon-sm"
			disabled={atMax}
			onclick={() => onStep(1)}
			aria-label="{t('Increase')} {label}"
		>
			<HugeiconsIcon icon={PlusSignIcon} class="h-4 w-4" />
		</Button>
	</div>
{/snippet}

<Dialog.Root bind:open>
	<Dialog.Content class="ryo-overlay-sheet gap-5 sm:max-w-sm">
		<div class="grid gap-1">
			<Dialog.Title class="text-lg font-semibold">{t('Sound')}</Dialog.Title>
			<Dialog.Description class="text-xs text-muted-foreground">
				{t('Applies to everything you play, until you change it back or restart the app.')}
			</Dialog.Description>
		</div>

		<div class="flex flex-col gap-4">
			
			{#if !inRoom()}
				{@render stepper(
					FastForwardIcon,
					t('Tempo'),
					`${playback.speed.toFixed(2)}x`,
					(d) => apply(SPEEDS[speedIndex + d], playback.semitones),
					speedIndex === 0,
					speedIndex === SPEEDS.length - 1
				)}
			{/if}
			{@render stepper(
				AudioWave02Icon,
				t('Pitch'),
				playback.semitones > 0 ? `+${playback.semitones}` : String(playback.semitones),
				(d) => apply(playback.speed, playback.semitones + d),
				playback.semitones === SEMITONES.min,
				playback.semitones === SEMITONES.max
			)}
			{#each EFFECTS as effect (effect.key)}
				{@const value = fx[effect.key]}
				<div class="grid gap-1.5">
					<div class="flex items-center justify-between text-sm">
						<label for="fx-{effect.key}">{t(effect.label)}</label>
						<span class="font-medium tabular-nums">{effect.show(value)}</span>
					</div>
					<input
						id="fx-{effect.key}"
						type="range"
						class="range w-full"
						style="--pct:{((value - effect.min) / (effect.max - effect.min)) * 100}%"
						min={effect.min}
						max={effect.max}
						step={effect.step}
						{value}
						aria-valuetext={effect.show(value)}
						oninput={(e) => (fx = { ...fx, [effect.key]: Number(e.currentTarget.value) })}
						onchange={(e) => commitFx({ ...fx, [effect.key]: Number(e.currentTarget.value) })}
					/>
				</div>
			{/each}
		</div>

		<div class="flex justify-end gap-2">
			<Button variant="outline" size="sm" onclick={reset}>{t('Reset')}</Button>
			<Button size="sm" onclick={() => (open = false)}>{t('Done')}</Button>
		</div>
	</Dialog.Content>
</Dialog.Root>
