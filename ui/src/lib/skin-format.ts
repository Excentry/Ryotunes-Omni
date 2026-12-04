export type SkinMode = 'dark' | 'light';
export type SkinPalette = Record<string, string>;

export interface RyotuneSkin {
	id: string;
	name: string;
	defaultMode: SkinMode;
	modes: Partial<Record<SkinMode, SkinPalette>>;
	type: {
		display: string;
		ui: string;
		mono: string;
	};
}

const COLOR_KEYS = ['paper', 'paperLift', 'ink', 'inkDim', 'bone', 'inkOnBone', 'sun', 'alert'] as const;
const FONT_KEYS = ['display', 'ui', 'mono'] as const;
const DEFAULTS: Record<SkinMode, SkinPalette> = {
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
};

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function luminance(hex: string): number {
	const channels = hex.slice(1).match(/.{2}/g)!.map((channel) => {
		const value = parseInt(channel, 16) / 255;
		return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
	});
	return channels[0] * 0.2126 + channels[1] * 0.7152 + channels[2] * 0.0722;
}

function contrast(a: string, b: string): number {
	const values = [luminance(a), luminance(b)].sort((left, right) => right - left);
	return (values[0] + 0.05) / (values[1] + 0.05);
}

function parseMode(value: unknown, name: string): SkinPalette {
	if (!isRecord(value)) throw new Error(`${name} palette must be an object`);
	if (typeof value.paper !== 'string' || typeof value.ink !== 'string') {
		throw new Error(`${name} palette needs paper and ink`);
	}
	if (Object.keys(value).some((key) => !COLOR_KEYS.includes(key as (typeof COLOR_KEYS)[number]))) {
		throw new Error(`${name} palette contains an unsupported color role`);
	}

	const palette: SkinPalette = {};
	for (const key of COLOR_KEYS) {
		const color = value[key];
		if (color === undefined) continue;
		if (typeof color !== 'string' || !/^#[\da-f]{6}$/i.test(color)) {
			throw new Error(`${name}.${key} must be an #rrggbb color`);
		}
		palette[key] = color.toLowerCase();
	}

	if (contrast(palette.ink, palette.paper) < 4.5) {
		throw new Error(`${name} ink and paper need a contrast ratio of at least 4.5:1`);
	}
	const bone = palette.bone ?? DEFAULTS[name as SkinMode].bone;
	const inkOnBone = palette.inkOnBone ?? DEFAULTS[name as SkinMode].inkOnBone;
	if (contrast(inkOnBone, bone) < 4.5) {
		throw new Error(`${name} inkOnBone and bone need a contrast ratio of at least 4.5:1`);
	}
	return palette;
}

function parseFont(value: unknown, key: string): string {
	if (value === undefined) return key === 'display' ? 'Fraunces' : key === 'ui' ? 'Space Grotesk' : 'SpaceMono Nerd Font';
	if (
		typeof value !== 'string' ||
		value.length > 80 ||
		!/^[\p{L}\p{N} ._-]+$/u.test(value.trim()) ||
		!value.trim()
	) {
		throw new Error(`type.${key} must be a font family name`);
	}
	return value.trim();
}

export function parseSkinManifest(raw: string): RyotuneSkin {
	if (raw.length > 256 * 1024) throw new Error('Skin manifest exceeds 256 KiB');
	let value: unknown;
	try {
		value = JSON.parse(raw);
	} catch {
		throw new Error('Skin manifest is not valid JSON');
	}
	if (!isRecord(value) || value.format !== 1 || !isRecord(value.modes)) {
		throw new Error('Expected a format-1 skin with a modes object');
	}

	const modes: RyotuneSkin['modes'] = {};
	for (const mode of ['dark', 'light'] as const) {
		if (value.modes[mode] !== undefined) modes[mode] = parseMode(value.modes[mode], mode);
	}
	if (!modes.dark && !modes.light) throw new Error('Skin needs a dark or light palette');

	if (value.default !== undefined && value.default !== 'dark' && value.default !== 'light') {
		throw new Error('Skin default must be dark or light');
	}
	if (value.type !== undefined && !isRecord(value.type)) throw new Error('Skin type must be an object');
	const type = isRecord(value.type) ? value.type : {};

	const id = typeof value.id === 'string' ? value.id : 'custom';
	if (id.length > 64 || !/^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(id)) {
		throw new Error('Skin id must use lowercase kebab-case and be at most 64 characters');
	}
	const name = typeof value.name === 'string' ? value.name.trim() : id;
	if (!name || name.length > 80) throw new Error('Skin name must be between 1 and 80 characters');

	return {
		id,
		name,
		defaultMode: value.default === 'light' ? 'light' : 'dark',
		modes,
		type: {
			display: parseFont(type.display, 'display'),
			ui: parseFont(type.ui, 'ui'),
			mono: parseFont(type.mono, 'mono')
		}
	};
}

export function resolveSkinPalette(skin: RyotuneSkin, mode: SkinMode): SkinPalette {
	const palette = skin.modes[mode] ?? skin.modes[mode === 'dark' ? 'light' : 'dark'];
	if (!palette) return DEFAULTS.dark;
	return { ...DEFAULTS[mode], ...palette };
}
