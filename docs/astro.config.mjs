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
			title: 'retro-mugen',
			description: 'A M.U.G.E.N 1.1–compatible engine, written in Rust, that you can play in your browser.',
			social: [
				{ icon: 'github', label: 'GitHub', href: 'https://github.com/jefersondaniel/retro-mugen' },
			],
			customCss: ['@fontsource/silkscreen/latin-700.css', './src/styles/theme.css'],
			sidebar: [
				{
					label: 'Start here',
					items: [
						{ label: 'Play', slug: 'play' },
						{ label: 'Controls', slug: 'controls' },
						{ label: 'What it plays', slug: 'what-it-plays' },
					],
				},
			],
		}),
	],
});
