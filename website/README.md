# axle-website

The axlers.dev website, built with Astro and Starlight: the landing page and the user docs. Run it with `pnpm website`.

| Where                         | What it holds                                                                                                                        |
| ----------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| `src/content/docs/index.mdx`  | the landing page; its hero is `src/components/Hero.astro`, which replaces Starlight's, and its sections are in `src/components/home` |
| `src/content/docs/docs/`      | the user docs                                                                                                                        |
| `src/styles/tokens.css`       | the colors, fonts and radii, for light and dark, that the website, the Generate form, the graph and the run report all use           |
| `src/styles/theme.css`        | the landing page and docs' own look, on top of `tokens.css`: light only, in black, white and grey                                    |
| `src/components/Header.astro` | the header every page shares: the version banner, the logo, Docs, the Plugins menu, search and GitHub                                |
| `src/icons.ts`                | draws the logo, the Lucide line icons and the tools' logos as inline SVG                                                             |
| `src/assets/logo.svg`         | the logo, also served as the favicon; `node scripts/icons.ts` copies it into the editors after a change                              |
| `src/assets/wordmark.svg`     | the logo beside the name, for the README                                                                                             |
| `src/route-data.ts`           | adds the landing page's structured data and each doc's link to its Markdown copy                                                     |
| `public/`                     | files served as they are: the favicon, the social card `og.png` and `robots.txt`, which points at the sitemap Starlight writes       |
