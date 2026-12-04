import { parseSkinManifest, type RyotuneSkin } from './skin-format';

export interface BundledSkin {
	manifest: RyotuneSkin;
	fileName: string;
}

const manifests: Record<string, unknown> = import.meta.glob('../../../skins/*/skin.json', {
	eager: true,
	import: 'default'
});

export const bundledSkins: BundledSkin[] = Object.entries(manifests)
	.flatMap(([path, value]) => {
		try {
			const raw = JSON.stringify(value);
			if (!raw) return [];
			return [{ manifest: parseSkinManifest(raw), fileName: path.split('/').slice(-2).join('/') }];
		} catch {
			return [];
		}
	})
	.sort((left, right) => left.manifest.name.localeCompare(right.manifest.name));

export function getBundledSkin(id: string): BundledSkin | undefined {
	return bundledSkins.find((skin) => skin.manifest.id === id);
}
