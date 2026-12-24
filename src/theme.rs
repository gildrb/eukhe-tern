//! Local Studio's visual language, expressed as one Tern program stylesheet.
//!
//! Tern confines a program sheet to the surface and colors it through the active
//! theme's variables, so every length, hairline and wash here follows the
//! surrounding light or dark appearance without hard-coded palette values.

/// The eukhe-tern surface sheet. Install it with
/// [`tern_sdk::Session::stylesheet`] under a stable name such as `"theme"`.
pub const STYLESHEET: &str = r##"/* Local Studio: centered 820px transcript column, calm hairlines, quiet
   hierarchy, and a composer card that reads as the one place to type. */

/* ---------- transcript column ---------- */
.sf-card[data-role='omp.welcome'],
.sf-card[data-role='omp.user'],
.sf-card[data-role='omp.error'],
.sf-col[data-role='omp.assistant'],
.sf-tool[data-role^='omp.tool.'],
.sf-rule {
	box-sizing: border-box;
	width: 100%;
	max-width: 820px !important;
	align-self: center;
}

/* ---------- welcome hero ---------- */
.sf-card[data-role='omp.welcome'] {
	overflow: visible !important;
	border-radius: 0 !important;
	background: none !important;
	box-shadow: none !important;
	margin-top: 0 !important;
}
.sf-card[data-role='omp.welcome'] > .sf-card-body {
	display: flex;
	flex-direction: column;
	align-items: center;
	gap: 0 !important;
	padding: 52px 16px 24px !important;
}
[data-role='omp.welcome.lockup'] {
	display: flex;
	flex-wrap: wrap;
	align-items: center;
	justify-content: center;
	gap: 0 14px;
	min-height: 52px;
}
[data-role='omp.welcome.logo'] {
	width: 30px !important;
	height: 30px !important;
	margin: 0 !important;
	color: var(--accent) !important;
	animation: none !important;
}
[data-role='omp.welcome.logo'] .ico {
	width: 30px;
	height: 30px;
}
[data-role='omp.welcome.mark'] {
	align-items: flex-start;
	gap: 3px;
	animation: none !important;
}
[data-role='omp.welcome.wordmark'] {
	font: 600 30px/1.05 var(--sans) !important;
	letter-spacing: -0.035em;
	color: var(--t1) !important;
}
[data-role='omp.welcome.version'] {
	font: 12px/1.2 var(--sans) !important;
	color: var(--t4) !important;
}
.sf-col[data-role='omp.welcome.hero'] {
	display: flex;
	flex-direction: column;
	align-items: center;
	width: 100%;
	max-width: 720px;
	margin: 0 auto;
	gap: 14px !important;
}
.sf-text[data-role='omp.welcome.question'] {
	max-width: 720px;
	margin: 0 !important;
	font: 600 26px/1.25 var(--sans) !important;
	letter-spacing: -0.02em;
	color: var(--t1) !important;
	text-align: center !important;
}
.sf-row[data-role='omp.welcome.chips'] {
	display: flex;
	flex-wrap: wrap;
	justify-content: center;
	align-items: center;
	gap: 8px !important;
	margin: 0;
	padding: 0;
}
.sf-row[data-role='omp.welcome.project'],
.sf-row[data-role='omp.welcome.model'] {
	display: inline-flex;
	align-items: center;
	height: 28px !important;
	gap: 5px !important;
	padding: 0 10px !important;
	border-radius: 999px !important;
	background: transparent !important;
	box-shadow: inset 0 0 0 1px var(--l2) !important;
	font: 500 12.5px/1 var(--sans) !important;
	letter-spacing: -0.003em;
	color: var(--t2) !important;
	transition:
		background-color 0.15s var(--ease),
		color 0.15s var(--ease),
		box-shadow 0.15s var(--ease);
}
.sf-row[data-role='omp.welcome.project']:hover,
.sf-row[data-role='omp.welcome.model']:hover {
	color: var(--t1) !important;
	background: var(--fill-2) !important;
	box-shadow: inset 0 0 0 1px var(--l3) !important;
}
.sf-row[data-role='omp.welcome.project'] .sf-icon,
.sf-row[data-role='omp.welcome.model'] .sf-icon {
	width: 14px;
	height: 14px;
	color: var(--t3);
}
.sf-row[data-role='omp.welcome.model'] > .sf-icon:first-child {
	color: var(--accent);
}
.sf-row[data-role='omp.welcome.project'] .sf-text,
.sf-row[data-role='omp.welcome.model'] .sf-text {
	font: inherit !important;
	color: inherit !important;
}
[data-role='omp.welcome.tip'] {
	display: flex;
	justify-content: center;
	width: 100%;
	max-width: 560px;
	margin-top: 2px !important;
	gap: 8px;
	font: 13px/1.45 var(--sans) !important;
	color: var(--t3) !important;
	animation: tern-welcome-in 0.5s var(--out) both !important;
}
[data-role='omp.welcome.tip-icon'] {
	flex: none;
	width: 14px;
	height: 14px;
	margin-top: 2px;
	color: var(--warn);
}
[data-role='omp.welcome.tip-icon'] .ico {
	width: 14px;
	height: 14px;
}
[data-role='omp.welcome.tip-text'] {
	flex: 0 1 auto;
	text-align: center;
}
@keyframes tern-welcome-in {
	from {
		opacity: 0;
		transform: translateY(4px);
	}
	to {
		opacity: 1;
		transform: none;
	}
}

/* ---------- user prompt ---------- */
.sf-card[data-role='omp.user'] {
	display: flex !important;
	flex-direction: column;
	align-items: flex-end;
	margin-top: 8px !important;
	padding: 0 !important;
	border-radius: 0 !important;
	background: none !important;
	box-shadow: none !important;
}
.sf-card[data-role='omp.user'] > .sf-card-body {
	max-width: 620px !important;
	padding: 9px 14px !important;
	border-radius: 18px !important;
	background: var(--bg-5) !important;
	box-shadow: inset 0 0 0 1px var(--l1) !important;
}

/* ---------- assistant prose ---------- */
.sf-col[data-role='omp.assistant'] {
	display: flex;
	flex-direction: column;
	gap: 12px !important;
	padding: 0 !important;
}
.sf-col[data-role='omp.assistant'] > .sf-md {
	gap: 12px !important;
	font: 13.5px/20px var(--sans) !important;
	letter-spacing: -0.004em;
}
.sf-card[data-role='omp.user'] .sf-md .md,
.sf-col[data-role='omp.assistant'] > .sf-md .md {
	font: inherit !important;
	letter-spacing: inherit;
	color: var(--t1);
}
.sf-card[data-role='omp.user'] .sf-md .md p,
.sf-col[data-role='omp.assistant'] > .sf-md .md p {
	margin: 0 0 10px !important;
}
.sf-card[data-role='omp.user'] .sf-md .md > :last-child,
.sf-col[data-role='omp.assistant'] > .sf-md .md > :last-child {
	margin-bottom: 0 !important;
}
.sf-card[data-role='omp.user'] .sf-md .md :not(pre) > code,
.sf-col[data-role='omp.assistant'] > .sf-md .md :not(pre) > code {
	font: 12.5px/1.2 var(--tv-font, var(--mono)) !important;
	padding: 1px 5px;
	border-radius: 5px;
	color: var(--t1);
	background: var(--fill-2) !important;
	box-shadow: inset 0 0 0 1px var(--l1);
}
.sf-card[data-role='omp.user'] .sf-md .md a,
.sf-col[data-role='omp.assistant'] > .sf-md .md a {
	color: var(--accent-ink);
	text-decoration-color: var(--l3);
}
.sf-card[data-role='omp.user'] .sf-md .md a:hover,
.sf-col[data-role='omp.assistant'] > .sf-md .md a:hover {
	text-decoration-color: var(--accent);
}
.sf-md .md blockquote {
	margin: 0 0 10px;
	padding-left: 12px;
	box-shadow: inset 2px 0 0 var(--l2);
	color: var(--t2);
}
.sf-md .md .code {
	margin: 4px 0 12px;
	border-radius: 10px !important;
	background: var(--bg-4) !important;
	box-shadow: inset 0 0 0 1px var(--l1) !important;
}
.sf-md .md .code pre {
	padding: 10px 12px !important;
	font: 12.5px/1.6 var(--tv-font, var(--mono)) !important;
	letter-spacing: 0;
}
.sf-md .md .code-head {
	height: 32px;
	padding: 0 8px 0 12px !important;
	font: 12px/1 var(--sans) !important;
	color: var(--t3) !important;
	box-shadow: inset 0 -1px 0 var(--l1);
}

/* ---------- thinking disclosure ---------- */
.sf-section[data-role^='omp.thinking'] > .sf-section-head {
	gap: 6px !important;
	min-height: 26px !important;
	font: 400 12.5px/1.3 var(--sans) !important;
	letter-spacing: -0.003em;
	color: var(--t3) !important;
}
.sf-section[data-role^='omp.thinking'].collapsible > .sf-section-head:hover {
	color: var(--t1) !important;
}
.sf-section[data-role^='omp.thinking'] > .sf-section-body {
	margin: 4px 0 2px 4px !important;
	padding: 0 0 0 12px !important;
	box-shadow: inset 2px 0 0 var(--l2) !important;
	font: 12.5px/20px var(--sans) !important;
	color: var(--t3) !important;
}
.sf-section[data-role^='omp.thinking'] > .sf-section-body .md p {
	margin: 0 0 8px !important;
}

/* ---------- errors and notes ---------- */
.sf-card[data-role='omp.error'] {
	border-radius: 10px !important;
	background: var(--bad-tint) !important;
	box-shadow: inset 0 0 0 1px var(--bad-border) !important;
	overflow: hidden;
}
.sf-card[data-role='omp.error'] > .sf-card-head {
	min-height: 36px;
	padding: 0 12px;
	font: 600 12.5px/1.4 var(--sans);
	color: var(--bad-ink);
}
.sf-card[data-role='omp.error'] > .sf-card-body {
	padding: 0 12px 10px;
	font: 12.5px/1.5 var(--sans);
	color: var(--t2);
}
.sf-card[data-role='omp.error'] .sf-code {
	padding: 0 !important;
	background: none !important;
	box-shadow: none !important;
}
.sf-rule.v-note {
	font: 12.5px/1.45 var(--sans);
	color: var(--t3);
}
.sf-rule.v-note .sf-rule-ic {
	color: var(--t3);
}

/* ---------- tools: quiet heads and subtle boxes ---------- */
.sf-tool[data-role^='omp.tool.'] {
	border-radius: 10px !important;
}
.sf-tool.card[data-role^='omp.tool.'] {
	border-radius: 10px !important;
	background: var(--bg-4) !important;
	box-shadow: inset 0 0 0 1px var(--l1) !important;
}
.sf-tool.card[data-role^='omp.tool.'].st-running,
.sf-tool.card[data-role^='omp.tool.'].st-pending {
	background: var(--live-tint) !important;
	box-shadow: inset 0 0 0 1px var(--live-border) !important;
}
.sf-tool.card[data-role^='omp.tool.'].st-error {
	background: var(--bad-tint) !important;
	box-shadow: inset 0 0 0 1px var(--bad-border) !important;
}
.sf-tool[data-role^='omp.tool.'] > .sf-tool-head {
	min-height: 26px !important;
	gap: 8px !important;
	margin: 0 !important;
	padding: 0 6px !important;
	border-radius: 8px !important;
}
.sf-tool.card[data-role^='omp.tool.'] > .sf-tool-head {
	min-height: 36px !important;
	padding: 0 10px !important;
	border-radius: 10px !important;
}
.sf-tool.collapsible[data-role^='omp.tool.'] > .sf-tool-head:hover {
	background: var(--fill-2) !important;
}
.sf-tool-ic {
	width: 14px;
	height: 14px;
	color: var(--t3) !important;
}
.sf-tool-ic .ico {
	width: 14px;
	height: 14px;
}
.sf-tool-line {
	gap: 8px;
}
.sf-tool-title {
	font: 500 12.5px/1.3 var(--sans) !important;
	letter-spacing: -0.003em;
	color: var(--t1) !important;
}
.sf-tool-target {
	font-size: 12.5px;
	color: var(--t2);
}
.sf-tool-target:is(.query, .text) {
	font: 12.5px/1.3 var(--sans);
	letter-spacing: -0.003em;
}
.sf-tool-meta,
.sf-tool-time {
	font: 11.5px/1 var(--sans) !important;
	font-variant-numeric: tabular-nums;
	color: var(--t3) !important;
}
.sf-tool-note {
	font: 11.5px/1 var(--sans);
	color: var(--t3);
}
.sf-tool.card[data-role^='omp.tool.'] > .sf-tool-body {
	margin: 0 !important;
	padding: 2px 10px 10px !important;
	gap: 8px !important;
	box-shadow: none !important;
}
.sf-tool.inline[data-role^='omp.tool.'] > .sf-tool-body {
	margin: 6px 0 2px 22px !important;
	padding: 0 !important;
	gap: 6px !important;
	box-shadow: none !important;
	flex-direction: column !important;
	flex-wrap: nowrap !important;
}
.sf-tool[data-role^='omp.tool.'] > .sf-tool-more {
	margin: 4px 0 0 0 !important;
	font: 12px/1 var(--sans) !important;
	color: var(--t3) !important;
}

/* run boxes: command, output and foot share one quiet well */
.sf-tool-body > :is(.sf-code, .sf-diff, .sf-ansi) {
	border-radius: 10px !important;
	background: var(--bg-4) !important;
	box-shadow: inset 0 0 0 1px var(--l1) !important;
}
.sf-tool-body > .sf-ansi {
	padding: 8px 12px;
}
.sf-tool [data-role='omp.run'] {
	overflow: hidden;
	border-radius: 10px !important;
	background: var(--bg-4) !important;
	box-shadow: inset 0 0 0 1px var(--l2) !important;
}
.sf-tool [data-role='omp.run'][data-tone='error'] {
	box-shadow: inset 0 0 0 1px var(--bad-border) !important;
}
.sf-tool [data-role='omp.run'] > * {
	padding: 8px 12px !important;
}
.sf-tool [data-role='omp.run'] > * + * {
	box-shadow: inset 0 1px 0 var(--l1) !important;
}
.sf-tool [data-role='omp.run'] > .sf-code,
.sf-tool [data-role='omp.run'] > .sf-ansi {
	border-radius: 0 !important;
	background: none !important;
	box-shadow: none !important;
}
.sf-tool [data-role='omp.run'] > .sf-code .sf-code-head {
	display: none !important;
}
.sf-tool [data-role='omp.run'] > .sf-code .sf-code-body {
	padding: 0 !important;
}
.sf-tool [data-role='omp.run'] > .sf-code[data-role='omp.tool.bash.command'] {
	color: var(--t1) !important;
}
.sf-tool [data-role='omp.run'] > .sf-ansi {
	color: var(--t2) !important;
}
.sf-tool [data-role='omp.run.foot'] {
	display: flex;
	align-items: center;
	gap: 8px;
	min-height: 26px;
	padding: 5px 12px !important;
	font: 11.5px/1.4 var(--sans) !important;
	color: var(--t3) !important;
}
[data-role='omp.run.state'] {
	font-weight: 500;
	color: var(--t3);
}
[data-role='omp.run.state'][data-tone='success'] {
	color: var(--ok-ink);
}
[data-role='omp.run.state'][data-tone='error'] {
	color: var(--bad-ink);
}
[data-role='omp.run.state'][data-tone='pending'] {
	color: var(--live-ink, var(--live));
}
[data-role='omp.run.time'] {
	font-variant-numeric: tabular-nums;
	color: var(--t4);
}
[data-role='omp.run.facts'] {
	color: var(--t3);
}

/* file lists inside a tool read as quiet rows, not pills */
[data-role='omp.tool.files'] {
	display: flex !important;
	flex-direction: column !important;
	flex-wrap: nowrap !important;
	gap: 0 !important;
}
.sf-tool-body .sf-row[data-role='omp.tool.file'] {
	flex: 1 1 100%;
	min-height: 24px;
	height: auto !important;
	padding: 2px 6px !important;
	border-radius: 8px !important;
	background: transparent !important;
	box-shadow: none !important;
	font: 12.5px/1.5 var(--sans) !important;
	color: var(--t2) !important;
}
.sf-tool-body .sf-row[data-role='omp.tool.file']:hover {
	background: var(--fill-2) !important;
}
.sf-tool-body .sf-row[data-role='omp.tool.file'] .sf-text {
	white-space: pre;
	overflow: hidden;
	text-overflow: ellipsis;
}
.sf-row[data-role='omp.tool.file'] .sf-icon {
	width: 14px;
	height: 14px;
	color: var(--t3);
}
.sf-row[data-role='omp.tool.file'] .sf-t-path {
	color: var(--t2);
}
.sf-row[data-role='omp.tool.file'] .sf-t-path .dir {
	color: var(--t4);
}

/* ---------- dock: working row and composer card ---------- */
.sf-row[data-role='omp.working'] {
	align-self: center;
	box-sizing: border-box;
	width: 100%;
	max-width: 820px;
	min-height: 26px;
	height: 26px;
	margin: 0 auto 4px;
	padding: 0 4px;
	gap: 8px;
	font: 500 12.5px/1 var(--sans);
	color: var(--t3);
}
[data-role='omp.working.label'] {
	font: 500 12.5px/26px var(--sans);
	color: var(--t3);
}
.sf-col[data-role='omp.tray'] {
	align-self: center;
	box-sizing: border-box;
	width: 100%;
	max-width: 820px;
}
.sf-col:not([data-role]):has(> [data-role^='omp.editor']) {
	align-self: center;
	box-sizing: border-box;
	width: 100%;
	max-width: 820px;
	margin: 0 auto;
}
.sf-col:not([data-role]):has(> [data-role^='omp.editor'])::before,
.sf-col:not([data-role]):has(> [data-role^='omp.editor'])::after {
	display: none !important;
}
.sf-col[data-role^='omp.editor'] {
	position: relative;
	isolation: isolate;
	align-self: center !important;
	box-sizing: border-box !important;
	width: calc(100% - 32px) !important;
	max-width: 820px !important;
	min-height: 44px !important;
	margin: 0 auto 8px !important;
	padding: 14px 16px 8px !important;
	gap: 6px !important;
	border-radius: 20px !important;
	background: var(--bg-4) !important;
	box-shadow:
		inset 0 0 0 1px var(--l2),
		0 1px 2px light-dark(rgb(0 0 0 / 5%), rgb(0 0 0 / 22%)) !important;
	backdrop-filter: none !important;
	-stencil-rim: none !important;
	-stencil-backdrop-sense: none !important;
	transition: box-shadow 0.2s var(--ease);
}
.sf-col[data-role^='omp.editor']::before {
	display: none !important;
}
.sf-row[data-role='omp.composer.context-strip'] {
	display: flex;
	align-items: center;
	gap: 8px !important;
	box-sizing: border-box;
	height: 28px;
	min-height: 28px;
	margin: -4px 16px 8px !important;
	padding: 0 6px !important;
	font: 12px/1 var(--sans) !important;
	color: var(--t3) !important;
	overflow: hidden;
}
.sf-row[data-role='omp.composer.context-strip'] > .sf-icon {
	flex: none;
	width: 13px;
	height: 13px;
	color: var(--t3);
}
.sf-row[data-role='omp.composer.context-strip'] > .sf-text {
	min-width: 0;
	overflow: hidden;
	text-overflow: ellipsis;
	white-space: pre;
}
[data-role='omp.composer.cwd'] {
	flex: 0 1 auto;
	font: 12px/1 var(--sans) !important;
	color: var(--t3) !important;
}
[data-role='omp.composer.session'] {
	flex: none;
	max-width: 40%;
	font: 12px/1 var(--sans) !important;
	color: var(--t4) !important;
}
[data-role='omp.composer.session']::before {
	content: '·';
	margin-right: 8px;
	color: var(--t4);
}
.sf-meter[data-role='omp.composer.context'] {
	position: static !important;
	left: auto !important;
	right: auto !important;
	top: auto !important;
	z-index: auto !important;
	display: flex !important;
	align-items: center !important;
	flex: 0 1 auto !important;
	gap: 6px !important;
	width: auto !important;
	min-width: 0 !important;
	height: 20px !important;
	margin-left: 2px;
	--sf-mt-gap: 0px;
}
[data-role='omp.composer.context'] .sf-mt-track {
	position: relative !important;
	flex: 0 1 48px !important;
	left: auto !important;
	right: auto !important;
	top: auto !important;
	width: 48px !important;
	min-width: 24px !important;
	height: 3px !important;
	border-radius: 999px !important;
	background: var(--fill-2) !important;
	overflow: hidden;
}
[data-role='omp.composer.context'] .sf-mt-rail {
	border-radius: 999px !important;
	background: var(--fill-2) !important;
}
[data-role='omp.composer.context'] :is(.sf-mt-fill, .sf-mt-part) {
	height: 100% !important;
	border-radius: 999px !important;
	background-color: var(--accent) !important;
}
[data-role='omp.composer.context'][data-level='warn'] :is(.sf-mt-fill, .sf-mt-part) {
	background-color: var(--warn) !important;
}
[data-role='omp.composer.context'][data-level='bad'] :is(.sf-mt-fill, .sf-mt-part) {
	background-color: var(--bad) !important;
}
[data-role='omp.composer.context'] :is(.sf-mt-lbl, .sf-mt-total) {
	position: static !important;
	left: auto !important;
	right: auto !important;
	top: auto !important;
	width: auto !important;
	margin: 0 !important;
	text-align: left !important;
	font: 11px/1 var(--sans) !important;
	font-variant-numeric: tabular-nums;
	color: var(--t3) !important;
}
[data-role='omp.composer.context'] .sf-mt-total {
	color: var(--t4) !important;
}
[data-role='omp.composer.context'] .sf-mt-mark {
	display: none !important;
}
[data-role='omp.composer.chips'] {
	display: flex;
	flex-wrap: wrap;
	align-items: center;
	gap: 6px;
	margin: 0;
	padding: 0;
}
.sf-card[data-role='omp.composer.chip'] {
	border-radius: 9px !important;
	background: var(--fill-2) !important;
	box-shadow: inset 0 0 0 1px var(--l1) !important;
	padding: 0 !important;
}
.sf-card[data-role='omp.composer.chip'] > .sf-card-body {
	padding: 4px 8px !important;
	font: 12px/1.3 var(--sans);
	color: var(--t2);
}
[data-role='omp.composer.line'] {
	flex: none;
	align-items: flex-start;
	gap: 8px;
	flex-wrap: wrap;
	row-gap: 6px;
	min-height: 22px;
}
[data-role='omp.composer.line'] > .sf-editor {
	flex: 1 1 0;
	min-width: 60%;
	min-height: 22px;
	padding: 0 !important;
	border-radius: 0 !important;
	background: none !important;
	box-shadow: none !important;
	font: 14px/22px var(--sans) !important;
	letter-spacing: -0.005em;
	color: var(--t1) !important;
}
[data-role='omp.composer.line'] > .sf-editor.code {
	font: 13px/22px var(--tv-font, var(--mono)) !important;
	letter-spacing: 0;
}
[data-role='omp.composer.line'] > .sf-editor.focused {
	background: none !important;
	box-shadow: none !important;
}
.sf-col[data-role^='omp.editor'] .sf-ed-ph {
	color: var(--t3) !important;
}
.sf-row[data-role='omp.composer.bar'] {
	align-items: center;
	min-height: 30px !important;
	height: 30px;
	gap: 6px !important;
	margin: 2px 0 0 !important;
	padding: 0 !important;
}
.sf-row[data-role='omp.composer.model'],
.sf-row[data-role='omp.composer.project'] {
	display: inline-flex;
	align-items: center;
	flex: 0 1 auto;
	height: 28px !important;
	gap: 5px !important;
	padding: 0 8px !important;
	border-radius: 8px !important;
	background: transparent !important;
	box-shadow: none !important;
	font: 500 12.5px/1 var(--sans) !important;
	letter-spacing: -0.003em;
	color: var(--t2) !important;
	transition: background-color 0.15s var(--ease);
}
.sf-row[data-role='omp.composer.model'] {
	color: var(--t1) !important;
}
.sf-row[data-role='omp.composer.model']:hover,
.sf-row[data-role='omp.composer.project']:hover {
	background: var(--fill-2) !important;
}
[data-role='omp.composer.model'] > .sf-text,
[data-role='omp.composer.model'] .sf-text span,
[data-role='omp.composer.project'] > .sf-text {
	font: inherit !important;
	color: inherit !important;
}
[data-role='omp.composer.model'] .sf-icon,
[data-role='omp.composer.project'] .sf-icon {
	width: 14px;
	height: 14px;
	color: var(--t3);
}
[data-role='omp.composer.model'] > [data-role='omp.composer.model.effort'] {
	height: 22px;
	padding: 0 4px;
	border-radius: 6px;
	font-size: 12px;
	color: var(--t3) !important;
	background: transparent !important;
	box-shadow: none !important;
}
.sf-status[data-role='omp.composer.extras'] {
	height: 28px !important;
	padding: 0 4px !important;
	background: transparent !important;
	box-shadow: none !important;
	font: 12px/1 var(--sans) !important;
	color: var(--t3) !important;
}
.sf-status[data-role='omp.composer.extras'] .sf-seg {
	height: 24px;
	padding: 0 4px;
	border-radius: 8px;
	background: transparent !important;
	box-shadow: none !important;
	color: var(--t3) !important;
}
.sf-status[data-role='omp.composer.extras'] .sf-seg-t {
	font: 12px/1 var(--sans) !important;
}
[data-role='omp.composer.usage'] {
	padding: 0 4px !important;
	font: 12px/1 var(--sans) !important;
	font-variant-numeric: tabular-nums;
	color: var(--t3) !important;
}
[data-role='omp.composer.send'] {
	display: inline-flex;
	align-items: center;
	margin-left: auto;
}
[data-role='omp.composer.send'] .kbd {
	display: grid;
	place-items: center;
	width: 28px !important;
	min-width: 28px !important;
	height: 28px !important;
	border-radius: 50% !important;
	font: 600 12.5px/1 var(--sans) !important;
	color: white !important;
	background: var(--accent-fill) !important;
	box-shadow: none !important;
	transition: background-color 0.15s var(--ease);
}
[data-role='omp.composer.send']:hover .kbd {
	color: white !important;
	background: var(--accent-fill-hover) !important;
}
[data-role='omp.composer.stop'] {
	position: relative !important;
	display: block !important;
	flex: none;
	width: 28px !important;
	height: 28px !important;
	min-width: 28px;
	margin-left: auto !important;
	padding: 0 !important;
	overflow: hidden;
	border-radius: 50% !important;
	font-size: 0 !important;
	color: transparent !important;
	background: var(--bad-fill) !important;
	box-shadow: none !important;
}
[data-role='omp.composer.stop']::before {
	content: '';
	position: absolute;
	left: 10px !important;
	top: 10px !important;
	width: 8px !important;
	height: 8px !important;
	border-radius: 2px !important;
	background: white !important;
}
[data-role='omp.composer.stop']:hover {
	background: var(--bad-fill-hover) !important;
}

/* ---------- overlays, completion and panels ---------- */
.sf-ov-card {
	border-radius: 16px !important;
	background: var(--bg-5) !important;
	box-shadow:
		inset 0 0 0 1px var(--l2),
		0 18px 44px light-dark(rgb(0 0 0 / 12%), rgb(0 0 0 / 45%)) !important;
	backdrop-filter: var(--modal-filter, none) !important;
}
.sf-ov-head {
	min-height: 52px;
	padding: 0 18px;
}
.sf-ov-title {
	font: 600 14px/1.3 var(--sans);
	letter-spacing: -0.012em;
	color: var(--t1);
}
.sf-ov-body {
	display: flex;
	flex-direction: column;
	gap: 12px;
	padding: 16px 18px;
}
.sf-ov-foot {
	padding: 10px 14px;
	box-shadow: inset 0 1px 0 var(--l1);
}
.sf-overlay .sf-list .sf-item {
	min-height: 32px;
	padding: 0 10px;
	border-radius: 10px;
	font: 13px/1.35 var(--sans);
	color: var(--t1);
}
.sf-overlay .sf-list .sf-item:hover {
	background: var(--fill-2) !important;
}
.sf-overlay .sf-list .sf-item.sel,
.sf-overlay .sf-list .sf-item.sel:hover {
	background: var(--row-cur) !important;
	box-shadow: none !important;
}
.sf-overlay .sf-item-ic {
	color: var(--t3);
}
.sf-overlay .sf-item-detail {
	font-size: 12.5px;
	color: var(--t3);
}
.sf-overlay .sf-list-empty {
	padding: 8px 10px;
	font: 12.5px/1.4 var(--sans);
	color: var(--t3);
}
.sf-overlay[data-role='omp.autocomplete'] .sf-ov-card {
	border-radius: 12px !important;
}
.sf-overlay[data-role='omp.autocomplete'] .sf-ov-body {
	gap: 2px;
	padding: 4px;
}
.sf-overlay[data-role='omp.autocomplete'] .sf-list .sf-item {
	min-height: 30px;
	border-radius: 8px;
}

@media (max-width: 720px) {
	.sf-col[data-role^='omp.editor'] {
		width: calc(100% - 24px) !important;
	}
	.sf-card[data-role='omp.user'] > .sf-card-body {
		max-width: 88% !important;
	}
}
@media (prefers-reduced-motion: reduce) {
	[data-role='omp.welcome.tip'] {
		animation: none !important;
	}
}
"##;

/// The eukhe-tern surface stylesheet.
pub fn stylesheet() -> &'static str {
    STYLESHEET
}

#[cfg(test)]
mod tests {
    use super::STYLESHEET;

    #[test]
    fn stylesheet_is_safe_and_balanced() {
        assert!(!STYLESHEET.trim().is_empty());
        assert!(STYLESHEET.len() < 256 * 1024);
        let lower = STYLESHEET.to_ascii_lowercase();
        assert!(!lower.contains("url("));
        let compact: String = lower.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(!compact.contains("position:fixed"));
        let mut depth: i32 = 0;
        for ch in STYLESHEET.chars() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    assert!(depth >= 0, "unbalanced closing brace");
                }
                _ => {}
            }
        }
        assert_eq!(depth, 0, "unbalanced braces");
    }
}
