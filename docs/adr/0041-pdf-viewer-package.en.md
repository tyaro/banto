# ADR-0041: Showing a PDF inside the page lives in a new optional package, `@banto/pdf-viewer-svelte`, that depends on pdf.js

> 日本語: [0041-pdf-viewer-package.md](0041-pdf-viewer-package.md)

- Status: Accepted
- Date: 2026-12-10 (owner decision: make it an optional package and record the exception of adding a dependency in an ADR)
- Related: Issue #1189 / [conventions.md](../conventions.en.md) §3, §4, §5, §9, §13 /
  [template-scope.md](../template-scope.md) §1, §3, §3.1 (Japanese) /
  [ADR-0040](0040-local-pdf-document-window.en.md) (the separate window for local PDFs),
  [ADR-0036](0036-touch-keys-package.en.md), [ADR-0020](0020-image-assets-package.en.md),
  [ADR-0005](0005-i18n-paraglide.en.md), [ADR-0013](0013-sysinfo-system-metrics-feature.en.md)

## Context

Several downstream apps need to show a PDF kept on the server (procedures, reference material) **in a dialog inside
the page** (Issue #1189). Relying on the browser's own PDF viewer does not work on banto's pages.

- The page CSP is `default-src 'self'`, and `frame-src` / `object-src` follow it. A blob URL cannot be shown in an
  iframe or an object.
- The API needs a bearer token. The PDF's URL cannot be handed to an iframe or a new tab as it is.
- On a kiosk (full screen, touch) the browser's PDF toolbar is hard to press. Its look and behaviour also differ
  between WebView2 and browsers.

One downstream app already has a component that draws on a canvas with pdf.js (`pdfjs-dist`), written without that
app's names or rules in it. Other downstream apps need the same thing. On the other hand banto does not add
dependencies (conventions §3). The `@banto/*` packages have empty `dependencies` and bare imports of `svelte` only,
and machine checks have kept it that way (§4, §5). Drawing a PDF needs an exception to that rule.

## Decision

### 1. A new optional package, `@banto/pdf-viewer-svelte` (`packages/pdf-viewer-svelte`)

- One component, `PdfViewer` (Svelte 5). It takes the PDF bytes (`ArrayBuffer`) and draws one page at a time on a
  canvas. **Reading the bytes and authentication stay with the caller** (it passes bytes it read with `apiFetch` or
  the like; the injection shape of conventions §5).
- Page turning, and zoom steps relative to "fit to width" (0.5x to 3x by default). No number is typed. The side of a
  button is the CSS variable `--banto-pdf-viewer-button-size` (48px by default; not added to the theme, the same
  treatment as the touch keys).
- It draws at `devicePixelRatio` times the size on screen and redraws when the width of its place changes. The
  canvas area has an upper bound; past it the density drops (the size on screen does not).
- When the data is replaced, becomes `null`, or the component is removed, the previous document is destroyed. The
  result of a load or a render that was overtaken is dropped (a page is rendered on an off-screen canvas, and only
  the current run's result is copied to the visible one).
- When the bytes cannot be opened (broken, not a PDF, password-protected) or a page cannot be drawn, the component
  says so itself (it owns the states; conventions §5).
- Wording comes in as a bundle of functions, `PdfViewerMessages` (with Japanese defaults), through `messages`. No
  dictionary and no Paraglide (conventions §13).
- Page range, zoom steps and canvas size are computed by functions without IO or DOM (`src/core/`), unit-tested.
- It is not added to `@banto/ui` (core). A dependency in core would be inherited by every app, PDF or not.

### 2. `pdfjs-dist` becomes a runtime dependency (the tenth "add it" exception to conventions §3)

- One entry, `pdfjs-dist` (6.5.x, Apache-2.0), in the `dependencies` of `packages/pdf-viewer-svelte/package.json`.
  **It is the only `@banto/*` package with a runtime dependency.**
- **Loaded on use.** Only one file, `src/pdfjs.ts`, touches `pdfjs-dist`, and it does so with a dynamic `import()`.
  An app does not load pdf.js until it opens a PDF (bundlers split it into its own chunk).
- **Every URL comes from the caller.** The package does not guess where the worker (`pdf.worker.min.mjs`), the CMaps
  or the standard fonts are. They can point at files the app serves from its own origin (CSP `script-src 'self'`
  stays as it is; no CDN).
- **WebAssembly is off by default** (on only when `wasmUrl` is passed). banto's CSP does not allow
  `'wasm-unsafe-eval'`. JPEG 2000 / JBIG2 images may be slow or missing.
- **Only drawing is used.** The pdf.js viewer (`web/`), the text layer, the annotation layer, forms and running the
  scripts inside a PDF (`pdf.sandbox`) are not loaded. Links inside a PDF cannot be followed.
- Not a `peerDependency`. For downstream apps that install by Git tag ([ADR-0011](0011-git-tag-distribution.en.md)),
  pnpm brings a `dependency` along, and the version is decided in one place.
- `@napi-rs/canvas` is added to `pnpm.ignoredOptionalDependencies` in the root `package.json`. It is an optional
  dependency of `pdfjs-dist`, a native binary used only to draw in Node. A browser does not need it, so it stays out
  of banto's lockfile (the lockfile gains one package, `pdfjs-dist`).

### 3. The machine-check exception is one named entry

`scripts/verify-architecture.mjs` gets `PACKAGE_DEPENDENCY_ALLOWLIST`. The rules `empty-deps` and
`package-bare-imports` read it.

- The `dependencies` of `packages/pdf-viewer-svelte` are exactly `pdfjs-dist` (it fails when one is added, and when
  the dependency is gone but the entry stays). `peerDependencies` are empty without exception.
- Only `packages/pdf-viewer-svelte/src/pdfjs.ts` may import `pdfjs-dist`.
- Nothing changes for the other packages (empty dependencies; bare imports of `svelte` and `svelte/*` only).

### 4. Not wired into the template app for now (as of PR1; PR2 wired it into `/ui-demo`, §6)

The PR of this ADR (PR1) is the package, its unit tests and the registrations. admin-template does not depend on it.
scaffold touches it in no preset, and no visual baseline changes (the same shape as image-assets, template-scope §3.1).

The next PR (PR2) adds the wiring into `/ui-demo` (with a scaffold remover, the same shape as the touch keys), the
e2e under the CSP (with a CJK PDF that does not embed its fonts as the fixture), and the recipe for serving the
worker and the CMaps.

### 5. The external-consumer fixture (rule `external-consumer-fixture`)

The package has no `.svelte.ts`, so the rule does not apply (and no `optimizeDeps.exclude` is needed). The fixture's
ref was the latest tag (v11.6.0), which does not contain this package, so the preparation PR did not add it to the
fixture (as in ADR-0036 §3). Because it is the first package with a dependency, it was added to the fixture's
dependencies and imports in the cleanup PR after tag v11.7.0, which contains it. This confirms that `pdfjs-dist`
comes along when installed from outside, that `PdfViewer` / `pdfjsAssetUrls` type-check, and that the build with
`pdfjsAssets()` (`@banto/pdf-viewer-svelte/vite`) in `vite.config` passes. The fixture's `package.json` also has
`pnpm.ignoredOptionalDependencies: ["@napi-rs/canvas"]`, as the recipe recommends.

### 6. Wiring into `/ui-demo`, and how the worker, CMaps and standard fonts are served (PR2, added 2026-12-10)

**Wiring**: the template has one card on `/ui-demo` (the same shape as the touch keys). It reads the bundled sample
PDFs with `fetch` and hands them to a `PdfViewer` inside the Modal of `@banto/ui`. scaffold has the remover
`pdfViewer`: `minimal`, `standard` and `display` remove the wiring, `full` keeps it. An answer that arrives after
the user switched to another PDF, or closed the dialog, is **matched by the caller with a generation number and
dropped** (the component drops overtaken loads of the `data` it was given, but does not know the order of the app's
own requests). The recipe is written the same way.

**Serving**: the package has a Vite plugin, `pdfjsAssets()` (`@banto/pdf-viewer-svelte/vite`).

- Under `vite dev` it answers requests for `/pdfjs/<version>/...` with the files of `pdfjs-dist`. Under `vite build`
  it emits the same files into the client output as `pdfjs/<version>/...` (no hash), so they end up in the
  `adapter-static` output, in `banto-serve` (`embed-ui`) and in the Tauri bundle like any other static file.
- **The URL carries the version of `pdfjs-dist`** (`/pdfjs/6.5.438/pdf.worker.min.mjs`; review of PR #1192). After
  an app is updated, a page that was opened before the update still holds the old pdf.js code. With a fixed URL
  that has no version in it, the next PDF that page opens would pair that code with the new worker, and pdf.js
  refuses the pair. With the version as a folder name, the old page asks for the URL of its own version. If the
  server no longer has that version, the request fails and the existing "cannot open" notice is shown (no silent
  breakage; a reload fixes it). Since issue #1309, after a failed open the component asks for `workerSrc` and, if the
  server no longer has it, words the notice as a request to reload (it never reloads by itself). Nothing is served
  under a URL without the version.
- The URLs are built by `pdfjsAssetUrls(base)` of the package. `src/pdfjs.ts` takes the version from
  `pdfjs-dist/package.json` (only the version string enters the bundle; "only `src/pdfjs.ts` may import
  `pdfjs-dist`" of §3 still holds). It is the version of the same package whose code is in the app's bundle, so the
  code a page holds and the version in its URLs always agree. The plugin reads the same file from disk
  (`pdfjsVersion()`). Alternatives considered: reading `pdfjs.version` at run time (the URLs could only be built
  after `loadPdfjs()`, which means reworking the component's props), and letting the caller write the version
  (easy to forget or get wrong).
- The files are read from the `pdfjs-dist` this package depends on, so **the library and the worker cannot drift
  apart** (pdf.js refuses to open when they do). Nothing is copied into the source tree. The `LICENSE` and the
  licence files inside `cmaps/` and `standard_fonts/` are emitted with them.
- A downstream app does the same with one line in its `vite.config.ts`. For apps not built with Vite,
  `pdfjsAssetFiles()` returns the table of files.
- **No dependency is added.** The plugin imports Node built-ins only (not even `vite`). It does not import
  `pdfjs-dist`; it resolves its location and reads files, so "only `src/pdfjs.ts` may import `pdfjs-dist`" (§3)
  still holds.
- The plugin lives outside `src/` (`packages/pdf-viewer-svelte/vite/index.js` and its `.d.ts`), in plain
  JavaScript. It is build-time code that runs in Node and never enters the browser bundle. `vite.config.ts` is
  loaded by Node, and Node does not strip types from `.ts` files under `node_modules`, so a `.ts` plugin could not
  be loaded by a downstream app that installs from a Git tag. The rule `package-bare-imports` looks at
  `packages/*/src`, so this file is outside it (no exception was added to allow `node:` imports).
- Alternatives considered: (a) a script that copies from `pdfjs-dist` into `static/pdfjs/`: the copy goes stale
  (library and worker drift apart), and every app needs a `.gitignore` entry and a copy-before-build step. (b)
  importing only the worker with `?url`: Vite can emit the worker as an asset, but not the CMap and standard-font
  folders, so there would be two ways of serving.
- The build output grows by about 3.5 MB (187 files: worker 1.3 MB, CMaps 1.5 MB, standard fonts 0.8 MB). Only what
  an opened PDF needs is downloaded. Removing the wiring (scaffold's `pdfViewer`) removes them from the output.

**The CSP does not change** (`banto_server::security_headers` and `tauri.conf.json`). Confirmed under the CSP that
`banto-serve` sends (`e2e/tests/pdf-viewer.spec.ts`, Chromium):

- The worker starts under `script-src 'self'` (there is no `worker-src`, so `script-src` applies). It is a real
  worker, not pdf.js's fallback that runs on the main thread when a worker cannot start.
- The CMap and standard-font files are read with `fetch` (`connect-src 'self'`).
- A standard font is turned into a `FontFace` from the bytes read. It is not a font loaded from a URL, so it draws
  without adding `font-src` (confirmed with ZapfDingbats). By default pdf.js draws Helvetica and the like with a
  font of the device.
- The text of a Japanese PDF that embeds no font (Type0, `UniJIS-UTF16-H`) is shown, and is not when the CMaps are
  blocked.
- `'wasm-unsafe-eval'` is not added (as in §2, WebAssembly is not used unless `wasmUrl` is passed).

### 7. Opening a PDF attachment (#1355, added 2026-12-28)

The "one card only" wiring of §6 now also has "open" on the PDF attachments of items. The two packages are not
connected to each other: `@banto/attachments` only has the slots (`canOpen`, `onOpen`), and the app hands the item to
a dialog with `PdfViewer`. scaffold removes attachments and the PDF viewer independently; this wiring stays only when
both are there.

## Why this decision differs from ADR-0040

[ADR-0040](0040-local-pdf-document-window.en.md) rejected "bundle PDF.js and draw it ourselves" (a large dependency;
scripts and the PDF sharing one page). This ADR adopts pdf.js. The situation is different.

|                          | ADR-0040 (separate window for a local PDF)                                           | This ADR (inside the page)                                                  |
| ------------------------ | ------------------------------------------------------------------------------------ | --------------------------------------------------------------------------- |
| Where it runs            | Desktop (Tauri) only                                                                 | Browser (LAN, headless) and desktop                                         |
| Where the PDF comes from | A local file, returned by the custom scheme `banto-doc`                              | Bytes read from an authenticated API                                        |
| Authentication           | The scheme handler checks every request in Rust; the URL can be given to the WebView | Bearer token; the URL cannot be given to an iframe or a tab                 |
| Where it is shown        | A separate window (that page has none of the app's scripts)                          | Inside the page (a dialog)                                                  |
| Built-in viewer          | Usable; saving and printing can be hidden per window with WebView2 settings          | Blocked by the CSP (`frame-src`, `object-src`); looks different per browser |

- In ADR-0040 there was **a path that needed no dependency**, the built-in viewer, so there was no reason to pay
  for pdf.js. Here that path exists only by loosening the CSP (`frame-src blob:`) or by putting the token in a URL
  (or adding cookie / one-time-ticket authentication just for PDFs). Both move a security rule (conventions §6),
  which weighs more than adding one dependency.
- The "large dependency" is contained in an optional package this time. It enters neither core nor the template
  app; only apps that use it pay. It is loaded on use, so the first screen does not get heavier (measurement below).
- "Scripts and the PDF sharing one page" remains. To keep it small: parsing runs in a worker, scripts inside the PDF
  are not run (`pdf.sandbox` is not loaded), no annotation / link / form layer is built, and only a canvas is drawn.
  pdf.js 6.x does not use `eval` (the CSP has no `'unsafe-eval'`). What remains is defects in pdf.js itself, tracked
  through dependabot's npm updates. Which PDFs are shown (how far their source is trusted) is the downstream app's
  decision.
- ADR-0040 stands. Opening a local PDF on the desktop still uses the separate window and the built-in viewer.

## Alternatives considered

- **Option A (adopted)**: an optional package plus a dependency on `pdfjs-dist`. As above.
- **Option B (rejected): do not draw in banto (each downstream app keeps its own)**. Today's shape. banto gains no
  dependency. But the document's life (destroy, dropping overtaken results), dense displays, and serving the worker
  and CMaps under the CSP would be rebuilt per downstream app. One already has it and others need it (the owner's
  ground: "several downstream apps now use it"). Several of the criteria in conventions §3 also apply (below).
- **Option C (rejected): rely on the browser's viewer** (iframe, object, new tab). No dependency. Unusable for the
  three points in Context (CSP, bearer token, kiosk handling and differing looks). Adding `frame-src blob:` to the
  CSP, or cookie / ticket authentication for PDFs, both widen the security surface of every app.
- **Option D (rejected): put it directly in the template** (a component under `apps/admin-template/src/lib`,
  `pdfjs-dist` in the app's `package.json`). Every app copied from the template inherits `pdfjs-dist`, and apps that
  do not need it must remove it (template-scope §1, criterion 2). Fixes reach apps only by the copy route (route B in
  upgrading). As a package, only apps that use it add the dependency and fixes arrive with the tag (route A).
- **Adding it to `@banto/ui` (rejected)**: a runtime dependency in core, inherited by everyone.
- **Writing a PDF parser ourselves (rejected)**: the format is large, and it needs tolerance for broken files and
  support for font and image formats. We would maintain a parser of untrusted input alone (the opposite of the
  criteria in conventions §3).
- **Rasterising pages on the server (rejected)**: no front-end dependency, but the Rust side needs a PDF rendering
  dependency (a native library), a per-page API and temporary files, and a round trip on every zoom.
- **A Svelte component that wraps pdf.js (rejected)**: two layers of dependency. What we need is small, and fitting
  wording, lifetime and URL passing to banto's rules would mean wrapping it again anyway.

Against the criteria of conventions §3 (P1-5): our own implementation would bloat (yes); it touches a security
boundary (yes; parsing untrusted binary); an area with many edge cases (yes); mature enough (yes; maintained by
Mozilla and the built-in viewer of Firefox, with no runtime dependencies); only the needed part can be pulled in
(partly; the viewer UI is not pulled in, but the parser and renderer are needed whole); the increase was measured
and accepted (yes; next section).

## Bundle increase (how it was measured, and the result)

How (2026-12-10, development machine; production build with `pdfjs-dist` 6.5.438, Svelte 5.60.2, Vite 8.4.1): two
minimal Svelte 5 pages, one with only a counter button (baseline) and one with a single `PdfViewer`. Each was built
with `vite build` and the output chunk sizes compared. Files served statically were measured inside
`node_modules/pdfjs-dist` (gzip is `gzip -9`). The measurement pages are not in the repository.

| What                                                       |                      Size |     gzip | Loaded when                         |
| ---------------------------------------------------------- | ------------------------: | -------: | ----------------------------------- |
| Increase of the first chunk (component and pure functions) | +18.9 kB (29.4 → 48.3 kB) |  +7.3 kB | A screen that imports the component |
| CSS                                                        |                    2.1 kB |   0.7 kB | Same                                |
| pdf.js itself (separate chunk)                             |                  444.2 kB | 133.6 kB | The first PDF is passed             |
| Worker `pdf.worker.min.mjs` (static file)                  |                1,271.9 kB | 378.1 kB | Same                                |
| CMaps `cmaps/` (169 files; static)                         |                1,167.7 kB |        - | Only the CMap needed, one at a time |
| Standard fonts `standard_fonts/` (16 files; static)        |                  798.0 kB |        - | Only the font needed                |
| (optional) `wasm/` (15 files), `iccs/`                     |       1,388.5 kB, 15.0 kB |        - | Only when `wasmUrl` is passed       |

- **A screen that opens no PDF gains nothing** (a screen that does not import the component gets none of it). Even a
  screen with the component gains only +7.3 kB (gzip) until a PDF is passed.
- Opening a PDF loads about 512 kB (gzip) for pdf.js and the worker. They are static files on the same origin, so
  the cache serves them from the second time on.
- The app's distributable (the `embed-ui` binary, the installer) grows by about 3.2 MB with the worker, CMaps and
  standard fonts in it (only the CMaps and fonts that are needed may be shipped; the recipe in PR2 covers how).
- banto's lockfile gains one package, `pdfjs-dist` (`@napi-rs/canvas` is kept out; decision §2). Unpacked in
  `node_modules` it is about 37.6 MB (development only; it includes source maps and the legacy build).

Why this is acceptable: only apps that use it pay, and nothing is loaded until the moment of use. What conventions
§3 wants to avoid is "every user's bundle and audit surface growing silently", and this is not that.

## The four criteria of template-scope

| #   | Criterion       | Verdict                                                                                                                                                                                                                                         |
| --- | --------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | Cross-cutting   | Partly. Not every admin screen needs it. Screens that let operators read procedures and reference material commonly do, and several downstream apps use it                                                                                      |
| 2   | Easy to remove  | Yes. Not wired into the template. Removing it is one folder, the docs references and one allowlist entry in the check ([remove-optional-assets](../recipes/remove-optional-assets.md), Japanese). scaffold removes the `/ui-demo` wiring of PR2 |
| 3   | Not replaceable | Partly. Drawing itself is left to proven external software (pdf.js). What banto holds is the thin component on top (lifetime, dense displays, wording, URL passing). The browser's viewer cannot replace it (option C)                          |
| 4   | Domain-free     | Yes. No industry knowledge. Which PDF is opened from which screen, where it is kept and who may see it are the downstream app's decisions                                                                                                       |

Criteria 1 and 3 hold only conditionally, so it is **optional, not core** (template-scope §3). They are made up for
by "several downstream apps use it" (as with image-assets and the touch keys).

## Consequences

- One more `@banto/*` package (the fourteenth). Its version is kept equal to the others (`check:versions`).
- "`@banto/*` dependencies are empty" becomes "**empty except for one entry with an ADR**". conventions §3, §4, §5
  and the description of the machine checks were changed to say so. A second entry needs an ADR and an allowlist
  entry in the same way.
- A downstream app that adds this package also gets `pdfjs-dist`. Putting the worker, CMap and standard-font files
  on its own origin is the downstream app's job (it then distributes Apache-2.0 and other licensed files, so the
  `LICENSE` of `pdfjs-dist` and the licence files inside `cmaps/` and `standard_fonts/` go with them; the package's
  Vite plugin `pdfjsAssets()` serves them together: decision §6 and the
  [recipe](../recipes/pdf-viewer.md)).
- **What it cannot do**: selecting or searching text, having a screen reader read the body (it is a picture on a
  canvas with no text layer; a page only carries an `aria-label`), links and forms inside the PDF, printing and
  saving, password-protected PDFs, continuous scrolling and thumbnails, pinch zoom. Material that must be readable
  by a screen reader should also be offered in a form other than PDF.
- pdf.js keeps one worker URL globally (`GlobalWorkerOptions.workerSrc`). Do not mix different URLs in one app.
- The component copies the bytes it is given (pdf.js moves the bytes it receives to its worker and makes the
  original buffer unusable). A large PDF uses twice its size in memory while it loads.
- **Not confirmed yet** (downstream): WebView2 (the packaged desktop app, including the MIME type the Tauri asset
  protocol returns for the worker's `.mjs`) and browsers other than Chromium. **banto does not check on a real
  touch device** (out of scope by the decision of 2026-12-06); downstream apps are asked to confirm it. Behaviour
  under banto's CSP and a CJK PDF that does not embed its fonts were confirmed by the e2e of PR2 (decision §6).
- Confirmed (2026-12-10, a browser on the development machine, without a CSP): with the real `pdfjs-dist` 6.5.438, a
  two-page PDF is shown, pages turn, zooming in works (at `devicePixelRatio` 1.5 the canvas has 1.5 times the
  pixels), broken data shows the notice, and a document reopens. The component's unit tests replace pdf.js (they
  cover the lifetime and not drawing overtaken results).

## When to reconsider

- **If the users drop to one, remove it from banto** (that downstream app keeps it itself; the same signal as
  image-assets and the touch keys).
- `pdfjs-dist` leaves a serious defect unfixed, stops being maintained, or changes its licence.
- pdf.js comes to **require** `'unsafe-eval'` or `'wasm-unsafe-eval'`, or otherwise stops working unless banto's
  CSP is loosened.
- A text layer (selection, search, reading aloud), annotations / forms, or printing become necessary. Do not let
  the component grow bit by bit; decide the scope and the attack surface (annotations, links, scripts) again.
- pdf.js and its worker grow a lot (guide: the gzip total doubles).
- banto's authentication or CSP changes so that the browser's built-in viewer can be used safely inside the page
  (revisit option C).
