
pub const STYLESHEET: &str = r##"


.sf-col[data-role='omp.welcome'] {
	display: flex;
	flex-direction: column;
	align-items: center;
	justify-content: center;
	box-sizing: border-box;
	width: 100%;
	max-width: var(--rd-measure, 820px);

	height: calc(100vh - 255px);
	min-height: 120px;
	margin: 0 auto;
	padding: 0 24px !important;
	gap: 0 !important;
}
.sf-text[data-role='omp.welcome.quote'] {
	max-width: 14em;
	margin: 0 auto !important;
	font: 500 26px20px var(--sans) !important;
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
	font: 12.5px1.6 var(--tv-font, var(--mono)) !important;
	letter-spacing: 0;
}
.sf-md .md .code-head {
	height: 32px;
	padding: 0 8px 0 12px !important;
	font: 12px1.3 var(--sans) !important;
	letter-spacing: -0.003em;
	color: var(--t3) !important;
}
.sf-section[data-role^='omp.thinking'].collapsible > .sf-section-head:hover {
	color: var(--t1) !important;
}
.sf-section[data-role^='omp.thinking'] > .sf-section-body {
	font: 12.5px1.4 var(--sans);
	color: var(--bad-ink);
}
.sf-card[data-role='omp.error'] > .sf-card-body {
	padding: 0 12px 10px;
	font: 12.5px1.45 var(--sans);
	color: var(--t3);
}
.sf-rule.v-note .sf-rule-ic {
	color: var(--t3);
}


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
	font: 500 12.5px1.3 var(--sans);
	letter-spacing: -0.003em;
}
.sf-tool-meta,
.sf-tool-time {
	font: 11.5px1 var(--sans);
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
	font: 12px1.4 var(--sans) !important;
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
	font: 12.5px1 var(--sans);
	color: var(--t3);
}
[data-role='omp.working.label'] {
	font: 500 12.5px 5%), rgb(0 0 0 1 var(--sans) !important;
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
	font: 12px1 var(--sans) !important;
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
	font: 11px1.3 var(--sans);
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
	font: 14px22px var(--tv-font, var(--mono)) !important;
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
	font: 500 12.5px1 var(--sans) !important;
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
	font: 12px1 var(--sans) !important;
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
	font: 600 12.5px 12%), rgb(0 0 0 1.3 var(--sans);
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
	font: 13px1.4 var(--sans);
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
