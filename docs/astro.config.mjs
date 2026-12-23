// @ts-check
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

// The site is published with GitHub Pages, as the repository's project site.
export default defineConfig({
	site: 'https://jefersondaniel.com',
	base: '/retro-mugen',
	trailingSlash: 'always',
	integrations: [
		starlight({
			title: 'RetroMugen',
			logo: {
				light: './src/assets/brand/logo-light.svg',
				dark: './src/assets/brand/logo-dark.svg',
				alt: '',
				replacesTitle: true,
			},
			components: {
				Hero: './src/components/BrandHero.astro',
				SocialIcons: './src/components/HeaderLinks.astro',
			},
			description: 'A M.U.G.E.N 1.1–compatible engine, written in Rust, that you can play in your browser.',
			social: [
				{ icon: 'github', label: 'GitHub', href: 'https://github.com/jefersondaniel/retro-mugen' },
			],
			customCss: [
				'@fontsource/chakra-petch/latin-600.css',
				'@fontsource/chakra-petch/latin-700.css',
				'@fontsource-variable/inter',
				'@fontsource-variable/inter/wght-italic.css',
				'./src/styles/theme.css',
			],
			// Each Reference group lists its folder's pages, so a page only has to be added to its
			// folder. state-controllers/ and triggers/ are written by generate-reference-docs from
			// the code's comments, and are not committed (WRITING.md).
			sidebar: [
				{
					label: 'Start here',
					items: [
						{ label: 'Try the demo', slug: 'play' },
						{ label: 'Controls', slug: 'controls' },
						{ label: 'What it plays', slug: 'what-it-plays' },
					],
				},
				{
					label: 'Guides',
					items: [
						{ label: 'Run your M.U.G.E.N game', slug: 'guides/run-your-game' },
						{ label: 'Play online', slug: 'guides/online-play' },
					],
				},
				{
					label: 'Reference',
					items: [
						{ label: 'Find a file or feature', slug: 'reference' },
						{ label: 'Game settings and tools', collapsed: true, items: [{ autogenerate: { directory: 'reference/engine' } }] },
						{ label: 'Screenpacks and menus', collapsed: true, items: [{ autogenerate: { directory: 'reference/screens' } }] },
						{ label: 'Fight screen and stages', collapsed: true, items: [{ autogenerate: { directory: 'reference/fight-and-stages' } }] },
						{ label: 'Characters and file formats', collapsed: true, items: [{ autogenerate: { directory: 'reference/characters' } }] },
						{ label: 'Expressions', collapsed: true, items: [{ autogenerate: { directory: 'reference/expressions' } }] },
						{ label: 'State controllers', collapsed: true, items: [{ autogenerate: { directory: 'reference/state-controllers' } }] },
						{ label: 'Triggers', collapsed: true, items: [{ autogenerate: { directory: 'reference/triggers' } }] },
						{ label: 'Online services', collapsed: true, items: [{ autogenerate: { directory: 'reference/online' } }] },
					],
				},
				{ label: 'About', items: [{ autogenerate: { directory: 'about' } }] },
			],
		}),
	],
});
