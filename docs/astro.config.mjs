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
			// Every page has its place here, in the order people read them, and shows its own title. A
			// new page is added to this list. state-controllers/ and triggers/ are written by
			// generate-reference-docs from the code's comments, and are not committed (WRITING.md).
			sidebar: [
				{
					label: 'Play',
					items: [
						'play',
						'play/windows',
						'play/macos',
						'play/linux',
						'play/retroarch',
						'play/h133',
						'play/vita',
						'play/pack',
						'demo',
						'play/online',
						'play/controls',
						'play/options',
						'play/problems',
						'play/retroarch-settings',
						'play/compatibility',
					],
				},
				{
					label: 'Edit',
					items: [
						'edit',
						'edit/title-screen',
						'edit/add-a-character',
						'edit/make-a-stage',
					],
				},
				{
					label: 'Reference',
					items: [
						'reference',
						{
							label: 'Game files',
							collapsed: true,
							items: [
								'reference/game-files/mugen-cfg',
								'reference/game-files/select-def',
								'reference/game-files/file-syntax',
								'reference/game-files/input-names',
								'reference/game-files/computer-players',
							],
						},
						{
							label: 'Screenpacks',
							collapsed: true,
							items: [
								'reference/screenpacks',
								'reference/screenpacks/system-def',
								'reference/screenpacks/title-screen',
								'reference/screenpacks/character-select',
								'reference/screenpacks/after-a-fight',
								'reference/screenpacks/options-screen',
								'reference/screenpacks/layout',
							],
						},
						{
							label: 'Fight screen',
							collapsed: true,
							items: [
								'reference/fight-screen',
								'reference/fight-screen/bars-and-portraits',
								'reference/fight-screen/rounds',
							],
						},
						{
							label: 'Stages',
							collapsed: true,
							items: [
								'reference/stages',
								'reference/stages/camera',
							],
						},
						{
							label: 'Characters',
							collapsed: true,
							items: [
								'reference/characters',
								'reference/characters/def-file',
								'reference/characters/constants',
								'reference/characters/commands',
								'reference/characters/states',
								'reference/characters/palettes',
							],
						},
						{
							label: 'Graphics and sound',
							collapsed: true,
							items: [
								'reference/formats/sprites',
								'reference/formats/animations',
								'reference/formats/audio',
								'reference/formats/fonts',
								'reference/formats/storyboards',
								'reference/formats/backgrounds',
								'reference/formats/background-controllers',
							],
						},
						{
							label: 'Expressions',
							collapsed: true,
							items: [
								'reference/expressions',
								'reference/expressions/calculations',
								'reference/expressions/in-controllers',
								'reference/expressions/trigger-syntax',
							],
						},
						{ label: 'State controllers', collapsed: true, items: [{ autogenerate: { directory: 'reference/state-controllers' } }] },
						{ label: 'Triggers', collapsed: true, items: [{ autogenerate: { directory: 'reference/triggers' } }] },
						{
							label: 'Tools',
							collapsed: true,
							items: [
								'reference/tools/packer',
								'reference/tools/starting-the-engine',
							],
						},
					],
				},
				{
					label: 'Hosting and development',
					collapsed: true,
					items: [
						'host',
						'host/publish-a-game',
						'host/lobby',
						'host/lobby-api',
						'host/relay-api',
						'host/protocol',
						'host/bot',
						'host/play-logs',
					],
				},
				'credits',
			],
		}),
	],
});
