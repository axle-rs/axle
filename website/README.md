# axle-website

The axlers.dev website, built with Astro and Starlight: the landing page and the user docs. Run it with `pnpm website`.

| Where                          | What it holds                                                                                                                                                       |
| ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `src/content/docs/index.mdx`   | the landing page; `src/components/Hero.astro` replaces Starlight's hero with the page's own, and its sections are in `src/components/home`                          |
| `src/content/docs/cloud.mdx`   | the Axle Cloud page at `/cloud`; its hero and sections are in `src/components/cloud`                                                                                |
| `src/content/docs/pricing.mdx` | the Pricing page at `/pricing`; its plans are in `src/components/cloud/Pricing.astro`                                                                               |
| `src/content/docs/docs/`       | the user docs                                                                                                                                                       |
| `src/styles/tokens.css`        | the colors, fonts and radii that the website, the Generate form, the graph and the run report all use                                                               |
| `src/styles/cloud.css`         | the parts the Axle Cloud page and the landing page share: hero, figures and feature row                                                                             |
| `src/styles/motion.css`        | the look of the animations on the two pages; the animations are in `src/components/motion`, one in each hero and one in a panel under it                            |
| `src/cloud.ts`                 | Axle Cloud's address                                                                                                                                                |
| `src/styles/theme.css`         | the landing page and docs' own look, on top of `tokens.css`: light only, in black on pale green                                                                     |
| `src/components/Header.astro`  | the header every page shares: the version banner, the logo, Docs, the Plugins menu, Axle Cloud, search and GitHub, plus Pricing and Sign in on the Axle Cloud pages |
| `src/icons.ts`                 | draws the logo, the Lucide line icons and the tools' logos as inline SVG                                                                                            |
| `src/assets/logo.svg`          | the logo, also served as the favicon; `node scripts/icons.ts` copies it into the editors after a change                                                             |
| `src/assets/wordmark.svg`      | the logo beside the name, for the README                                                                                                                            |
| `src/route-data.ts`            | adds the landing page's structured data and each doc's link to its Markdown copy                                                                                    |
| `public/`                      | files served as they are: the favicon, the social card `og.png` and `robots.txt`, which points at the sitemap Starlight writes                                      |
