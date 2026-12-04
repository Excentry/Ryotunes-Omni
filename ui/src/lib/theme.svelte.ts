/* Ryotunes appearance and behaviour preferences.
 *
 * Light/dark ownership is explicit here so the app can follow the desktop without allowing
 * component-local hard-coded colours to fight the user's choice. Ryoku supplies live tokens when
 * available; an imported Windows skin can override the palette and typography.
 */

import { parseSkinManifest, resolveSkinPalette, type RyotuneSkin } from '$lib/skin-format';
import { getBundledSkin } from '$lib/bundled-skins';

const APPEARANCE_KEY = 'ryotunes:appearance';
const LEGACY_APPEARANCE_KEY = 'appearance';
const SKIN_KEY = 'ryotunes:skin';

export type ThemeMode = 'system' | 'light' | 'dark';
export type UiDensity = 'comfortable' | 'compact';
export type UiPreset = 'balanced' | 'compact' | 'focus' | 'compact-focus';
type SkinSource = 'bundled' | 'imported';

export const customSkin = $state<{
	value: { fileName: string; manifest: RyotuneSkin; source: SkinSource } | null;
}>({ value: null });

export const appearance = $state({
	/** Follow the desktop by default; Light/Dark are deliberate user overrides. */
	themeMode: 'system' as ThemeMode,
	/** The now-playing view owns Queue/Lyrics as tabs. Off (the default, as in the Linux client), the player-bar buttons open side panels. */
	tabbedPlayer: false,
	/** Starting a track brings the full now-playing instrument forward. */
	openPlayerOnPlay: true,
	/** Resource-first mode: disables speculative work and decorative motion while preserving audio. */
	lowResourceMode: false,
	/** Comfortable preserves the default spacing; compact reduces list and navigation row height. */
	uiDensity: 'comfortable' as UiDensity,
	/** Unmodified keys (Space, arrows, M, S, R, Q, L, /) act as playback shortcuts when focus is outside text fields. */
	singleKeyShortcuts: true
});

const UI_PRESETS: Record<UiPreset, { uiDensity: UiDensity; tabbedPlayer: boolean }> = {
	balanced: { uiDensity: 'comfortable', tabbedPlayer: false },
	compact: { uiDensity: 'compact', tabbedPlayer: false },
	focus: { uiDensity: 'comfortable', tabbedPlayer: true },
	'compact-focus': { uiDensity: 'compact', tabbedPlayer: true }
};

export function activeUiPreset(): UiPreset {
	return (Object.entries(UI_PRESETS).find(
		([, preset]) => preset.uiDensity === appearance.uiDensity && preset.tabbedPlayer === appearance.tabbedPlayer
	)?.[0] ?? 'balanced') as UiPreset;
}

export function setUiPreset(preset: UiPreset): void {
	const next = UI_PRESETS[preset];
	if (next) setAppearance(next);
}

let mediaQuery: MediaQueryList | null = null;
let mediaListener: ((event: MediaQueryListEvent) => void) | null = null;
// In Follow system mode, Ryoku's resolved Material surface is more authoritative than the generic
// portal/media-query hint. Native theme events keep this updated without polling.
let ryokuSystemLight: boolean | null = null;

export function resolvedTheme(): 'light' | 'dark' {
	if (appearance.themeMode === 'light' || appearance.themeMode === 'dark') return appearance.themeMode;
	if (customSkin.value) return customSkin.value.manifest.defaultMode;
	if (ryokuSystemLight !== null) return ryokuSystemLight ? 'light' : 'dark';
	return typeof window !== 'undefined' && window.matchMedia('(prefers-color-scheme: dark)').matches
		? 'dark'
		: 'light';
}

export function setRyokuSystemTheme(light: boolean | null): void {
	ryokuSystemLight = light;
	if (appearance.themeMode === 'system') applyTheme();
}

const SKIN_COLOR_PROPERTIES = [
	'--ryo-paper', '--ryo-paper-lift', '--ryo-panel', '--ryo-card', '--ryo-sidebar-surface',
	'--ryo-player-surface', '--ryo-ink', '--ryo-ink-dim', '--ryo-ink-muted', '--ryo-ink-faint',
	'--ryo-bone', '--ryo-ink-on-bone', '--ryo-sun', '--ryo-system-accent', '--ryo-alert',
	'--ryo-light-sage', '--ryo-light-sage-strong', '--ryo-light-on-sage', '--ryo-light-blue',
	'--ryo-light-blue-strong', '--ryo-light-on-blue', '--ryo-light-clay',
	'--ryo-light-clay-strong', '--ryo-light-on-clay', '--ryo-light-gold', '--ryo-light-rose'
];

function clearSkinStyle(root: HTMLElement): void {
	for (const property of SKIN_COLOR_PROPERTIES) root.style.removeProperty(property);
	for (const property of ['--font-sans', '--font-heading', '--font-serif', '--font-mono']) {
		root.style.removeProperty(property);
	}
	delete root.dataset.ryoCustomSkin;
}

function applyCustomSkin(root: HTMLElement): void {
	const skin = customSkin.value;
	if (!skin) {
		clearSkinStyle(root);
		return;
	}

	const palette = resolveSkinPalette(skin.manifest, resolvedTheme());
	const colors: Record<string, string> = {
		'--ryo-paper': palette.paper,
		'--ryo-paper-lift': palette.paperLift,
		'--ryo-panel': `color-mix(in srgb, ${palette.paperLift} 65%, ${palette.paper})`,
		'--ryo-card': palette.paperLift,
		'--ryo-sidebar-surface': palette.paper,
		'--ryo-player-surface': palette.paper,
		'--ryo-ink': palette.ink,
		'--ryo-ink-dim': palette.inkDim,
		'--ryo-ink-muted': palette.inkDim,
		'--ryo-ink-faint': palette.inkDim,
		'--ryo-bone': palette.bone,
		'--ryo-ink-on-bone': palette.inkOnBone,
		'--ryo-sun': palette.sun,
		'--ryo-system-accent': palette.sun,
		'--ryo-alert': palette.alert,
		'--ryo-light-sage': `color-mix(in srgb, ${palette.sun} 18%, ${palette.paper})`,
		'--ryo-light-sage-strong': palette.sun,
		'--ryo-light-on-sage': palette.ink,
		'--ryo-light-blue': palette.paperLift,
		'--ryo-light-blue-strong': palette.inkDim,
		'--ryo-light-on-blue': palette.ink,
		'--ryo-light-clay': `color-mix(in srgb, ${palette.sun} 12%, ${palette.paperLift})`,
		'--ryo-light-clay-strong': palette.sun,
		'--ryo-light-on-clay': palette.ink,
		'--ryo-light-gold': palette.sun,
		'--ryo-light-rose': palette.alert
	};
	for (const [property, value] of Object.entries(colors)) root.style.setProperty(property, value);

	root.style.setProperty('--font-sans', `"${skin.manifest.type.ui}", sans-serif`);
	root.style.setProperty('--font-heading', `"${skin.manifest.type.display}", serif`);
	root.style.setProperty('--font-serif', `"${skin.manifest.type.display}", serif`);
	root.style.setProperty('--font-mono', `"${skin.manifest.type.mono}", monospace`);
	root.dataset.ryoCustomSkin = skin.manifest.id;
}

function applyTheme(): void {
	if (typeof document === 'undefined') return;
	const root = document.documentElement;
	const resolved = resolvedTheme();
	root.dataset.ryoTheme = resolved;
	root.dataset.themePreference = appearance.themeMode;
	root.dataset.ryoDensity = appearance.uiDensity;
	root.dataset.lowResource = appearance.lowResourceMode ? 'true' : 'false';
	root.classList.toggle('dark', resolved === 'dark');
	root.style.colorScheme = resolved;
	applyCustomSkin(root);
}

function watchSystemTheme(): void {
	if (typeof window === 'undefined') return;
	mediaQuery ??= window.matchMedia('(prefers-color-scheme: dark)');
	if (mediaListener) mediaQuery.removeEventListener('change', mediaListener);
	mediaListener = () => {
		if (appearance.themeMode === 'system') applyTheme();
	};
	mediaQuery.addEventListener('change', mediaListener);
}

export function setAppearance(patch: Partial<typeof appearance>): void {
	Object.assign(appearance, patch);
	applyTheme();
	try {
		localStorage.setItem(APPEARANCE_KEY, JSON.stringify(appearance));
	} catch {
		// A locked/quota-limited store must never make playback or settings fail.
	}
	if (typeof window !== 'undefined') window.dispatchEvent(new Event('ryotunes-appearance-changed'));
}

export function setCustomSkin(raw: string, fileName: string): boolean {
	const manifest = parseSkinManifest(raw);
	const next = { fileName: fileName.slice(0, 160), manifest, source: 'imported' as const };
	customSkin.value = next;
	applyTheme();
	let saved = true;
	try {
		localStorage.setItem(SKIN_KEY, JSON.stringify({ source: next.source, fileName: next.fileName, raw }));
	} catch {
		saved = false;
	}
	if (typeof window !== 'undefined') window.dispatchEvent(new Event('ryotunes-appearance-changed'));
	return saved;
}

export function setBundledSkin(id: string): boolean {
	const manifest = getBundledSkin(id)?.manifest;
	if (!manifest) return false;
	customSkin.value = { fileName: '', manifest, source: 'bundled' };
	applyTheme();
	let saved = true;
	try {
		localStorage.setItem(SKIN_KEY, JSON.stringify({ source: 'bundled', id }));
	} catch {
		saved = false;
	}
	if (typeof window !== 'undefined') window.dispatchEvent(new Event('ryotunes-appearance-changed'));
	return saved;
}

export function resetCustomSkin(): void {
	customSkin.value = null;
	applyTheme();
	try {
		localStorage.removeItem(SKIN_KEY);
	} catch {
		// A locked store must not prevent returning to the default palette.
	}
	if (typeof window !== 'undefined') window.dispatchEvent(new Event('ryotunes-appearance-changed'));
}

/** Restore safe, shape-checked preferences and attach the system-theme watcher once. */
export function initAppearance(): void {
	try {
		let raw = localStorage.getItem(APPEARANCE_KEY);
		if (!raw) {
			raw = localStorage.getItem(LEGACY_APPEARANCE_KEY);
			if (raw) {
				localStorage.setItem(APPEARANCE_KEY, raw);
				localStorage.removeItem(LEGACY_APPEARANCE_KEY);
			}
		}
		const saved = JSON.parse(raw ?? '{}');
		if (saved?.themeMode === 'system' || saved?.themeMode === 'light' || saved?.themeMode === 'dark') {
			appearance.themeMode = saved.themeMode;
		}
		for (const key of ['tabbedPlayer', 'openPlayerOnPlay', 'lowResourceMode', 'singleKeyShortcuts'] as const) {
			if (typeof saved?.[key] === 'boolean') appearance[key] = saved[key];
		}
		if (saved?.uiDensity === 'comfortable' || saved?.uiDensity === 'compact') {
			appearance.uiDensity = saved.uiDensity;
		}
		const storedSkin = localStorage.getItem(SKIN_KEY);
		if (storedSkin) {
			try {
				const savedSkin = JSON.parse(storedSkin);
				if (savedSkin?.source === 'bundled') {
					const bundled = typeof savedSkin.id === 'string' ? getBundledSkin(savedSkin.id) : undefined;
					if (!bundled) throw new Error('Invalid saved bundled skin');
					customSkin.value = { fileName: '', manifest: bundled.manifest, source: 'bundled' };
				} else {
					if (typeof savedSkin?.raw !== 'string') throw new Error('Invalid saved skin');
					customSkin.value = {
						fileName: typeof savedSkin.fileName === 'string' ? savedSkin.fileName.slice(0, 160) : 'skin.json',
						manifest: parseSkinManifest(savedSkin.raw),
						source: 'imported'
					};
				}
			} catch {
				customSkin.value = null;
				localStorage.removeItem(SKIN_KEY);
			}
		}
		localStorage.removeItem('primary-theme');
		localStorage.removeItem('custom-theme');
	} catch {
		// Corrupt or inaccessible storage: defaults are already the safe state.
	}

	const root = document.documentElement;
	for (const cls of [...root.classList]) if (cls.startsWith('theme-')) root.classList.remove(cls);
	for (const variable of [
		'--primary', '--primary-foreground', '--accent', '--accent-foreground', '--hue', '--radius',
		'--font-sans', '--font-heading'
	]) root.style.removeProperty(variable);
	watchSystemTheme();
	applyTheme();
}
