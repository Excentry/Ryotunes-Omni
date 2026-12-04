import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
	customSkin,
	appearance,
	activeUiPreset,
	initAppearance,
	resetCustomSkin,
	resolvedTheme,
	setAppearance,
	setBundledSkin,
	setCustomSkin,
	setUiPreset
} from './theme.svelte';

const media = {
	matches: false,
	addEventListener: vi.fn(),
	removeEventListener: vi.fn()
} as unknown as MediaQueryList;

Object.defineProperty(window, 'matchMedia', {
	configurable: true,
	value: vi.fn(() => media)
});

const skin = JSON.stringify({
	format: 1,
	id: 'custom-ink',
	name: 'Custom Ink',
	default: 'dark',
	modes: {
		dark: { paper: '#050505', ink: '#ffffff' },
		light: { paper: '#f2eee8', ink: '#211f1c' }
	},
	type: { display: 'Georgia', ui: 'Arial', mono: 'Consolas' }
});

describe('custom skin appearance', () => {
	beforeEach(() => {
		resetCustomSkin();
		localStorage.clear();
		setAppearance({ themeMode: 'system', uiDensity: 'comfortable', tabbedPlayer: false });
	});

	it('applies and persists colors and type, then restores Paper', () => {
		expect(setCustomSkin(skin, 'custom-ink.json')).toBe(true);
		expect(customSkin.value?.manifest.name).toBe('Custom Ink');
		expect(resolvedTheme()).toBe('dark');
		expect(document.documentElement.dataset.ryoCustomSkin).toBe('custom-ink');
		expect(document.documentElement.style.getPropertyValue('--ryo-paper')).toBe('#050505');
		expect(document.documentElement.style.getPropertyValue('--font-sans')).toBe('"Arial", sans-serif');
		expect(localStorage.getItem('ryotunes:skin')).toContain('custom-ink.json');

		resetCustomSkin();
		expect(customSkin.value).toBeNull();
		expect(document.documentElement.dataset.ryoCustomSkin).toBeUndefined();
		expect(document.documentElement.style.getPropertyValue('--ryo-paper')).toBe('');
	});

	it('discards an invalid saved skin and still initializes the appearance', () => {
		localStorage.setItem('ryotunes:skin', JSON.stringify({ fileName: 'broken.json', raw: '{' }));

		expect(() => initAppearance()).not.toThrow();
		expect(customSkin.value).toBeNull();
		expect(localStorage.getItem('ryotunes:skin')).toBeNull();
		expect(document.documentElement.dataset.ryoCustomSkin).toBeUndefined();
	});

	it('applies bundled skins and restores their selected id on startup', () => {
		expect(setBundledSkin('ember')).toBe(true);
		expect(customSkin.value?.manifest.name).toBe('Ember');
		expect(customSkin.value?.source).toBe('bundled');
		expect(document.documentElement.style.getPropertyValue('--ryo-sun')).toBe('#f0a12a');
		expect(localStorage.getItem('ryotunes:skin')).toBe(JSON.stringify({ source: 'bundled', id: 'ember' }));

		customSkin.value = null;
		initAppearance();

		expect(customSkin.value).toMatchObject({ manifest: { id: 'ember' }, source: 'bundled' });
		expect(document.documentElement.dataset.ryoCustomSkin).toBe('ember');
	});

	it('persists density presets and restores compact layout preferences', () => {
		setUiPreset('compact-focus');

		expect(appearance.uiDensity).toBe('compact');
		expect(appearance.tabbedPlayer).toBe(true);
		expect(activeUiPreset()).toBe('compact-focus');
		expect(document.documentElement.dataset.ryoDensity).toBe('compact');

		appearance.uiDensity = 'comfortable';
		appearance.tabbedPlayer = false;
		initAppearance();

		expect(appearance.uiDensity).toBe('compact');
		expect(appearance.tabbedPlayer).toBe(true);
		expect(activeUiPreset()).toBe('compact-focus');
		expect(document.documentElement.dataset.ryoDensity).toBe('compact');
	});
});
