import { describe, expect, it } from 'vitest';
import { parseSkinManifest, resolveSkinPalette } from './skin-format';
import { bundledSkins } from './bundled-skins';

const paper = {
	format: 1,
	id: 'paper-copy',
	name: 'Paper Copy',
	default: 'dark',
	modes: {
		dark: {
			paper: '#050505',
			paperLift: '#0d0d0c',
			ink: '#d7cfc6',
			inkDim: '#b6aea5',
			bone: '#d7cfc6',
			inkOnBone: '#090807',
			sun: '#e2342a',
			alert: '#d33b32'
		},
		light: {
			paper: '#c8c4bc',
			paperLift: '#d5d0c7',
			ink: '#211f1c',
			inkDim: '#403b35',
			bone: '#292620',
			inkOnBone: '#eee8de',
			sun: '#e2342a',
			alert: '#d33b32'
		}
	},
	type: { display: 'Fraunces', ui: 'Space Grotesk', mono: 'SpaceMono Nerd Font' }
};

const shippedSkins = import.meta.glob('../../../skins/*/skin.json', {
	eager: true,
	import: 'default'
});

describe('format-1 skin import', () => {
	it('accepts every shipped skin manifest', () => {
		expect(bundledSkins).toHaveLength(10);
		for (const [path, manifest] of Object.entries(shippedSkins)) {
			expect(() => parseSkinManifest(JSON.stringify(manifest)), path).not.toThrow();
		}
	});

	it('accepts palettes and font roles and fills missing mode colors from Paper', () => {
		const skin = parseSkinManifest(JSON.stringify({
			format: 1,
			id: 'mono-night',
			modes: { dark: { paper: '#050505', ink: '#ffffff' } },
			type: { ui: 'IBM Plex Sans' }
		}));

		expect(skin.name).toBe('mono-night');
		expect(skin.type).toEqual({
			display: 'Fraunces',
			ui: 'IBM Plex Sans',
			mono: 'SpaceMono Nerd Font'
		});
		expect(resolveSkinPalette(skin, 'dark')).toMatchObject({
			paper: '#050505',
			ink: '#ffffff',
			sun: '#e2342a'
		});
		expect(resolveSkinPalette(skin, 'light').paper).toBe('#050505');
	});

	it('accepts the shipped Paper format-1 manifest', () => {
		const skin = parseSkinManifest(JSON.stringify(paper));
		expect(skin.name).toBe('Paper Copy');
		expect(resolveSkinPalette(skin, 'light').paper).toBe('#c8c4bc');
	});

	it.each([
		['invalid JSON', '{'],
		['unsupported format', JSON.stringify({ ...paper, format: 2 })],
		['missing required colors', JSON.stringify({ format: 1, modes: { dark: { paper: '#000000' } } })],
		['malformed color', JSON.stringify({ format: 1, modes: { dark: { paper: '#000000', ink: 'red' } } })],
		['poor text contrast', JSON.stringify({ format: 1, modes: { dark: { paper: '#ffffff', ink: '#eeeeee' } } })],
		['unsupported palette field', JSON.stringify({ format: 1, modes: { dark: { paper: '#000000', ink: '#ffffff', border: '#ffffff' } } })],
		['unsafe font family', JSON.stringify({ format: 1, modes: { dark: { paper: '#000000', ink: '#ffffff' } }, type: { ui: 'sans-serif; color:red' } })]
	])('rejects %s', (_label, raw) => {
		expect(() => parseSkinManifest(raw)).toThrow();
	});
});
