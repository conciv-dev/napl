export const TOOLBAR =
  'flex items-center gap-2.5 px-3.5 py-[9px] bg-[var(--napl-chrome)] border-b border-[var(--napl-border)] flex-wrap'

export const GEN_BUTTON =
  'inline-flex items-center gap-1.5 h-auto px-[15px] py-1.5 border border-transparent rounded-lg bg-[var(--napl-accent)] text-[var(--fd-primary-foreground,#ffffff)] text-[12.5px] font-medium cursor-pointer transition-[transform,filter,opacity] duration-[160ms] ease-[var(--napl-ease)] hover:bg-[var(--napl-accent)] hover:brightness-[1.06] active:scale-[0.97] disabled:opacity-50 disabled:cursor-default disabled:transform-none motion-reduce:transition-none'

export const GHOST_BUTTON =
  'inline-flex items-center gap-[5px] h-auto px-3 py-1.5 border border-[var(--napl-border)] rounded-lg bg-[var(--napl-bg)] text-[var(--napl-text)] text-[12.5px] font-normal cursor-pointer transition-[transform,border-color] duration-[160ms] ease-[var(--napl-ease)] hover:bg-[var(--napl-bg)] hover:border-[color-mix(in_srgb,var(--napl-accent)_50%,var(--napl-border))] active:scale-[0.97] motion-reduce:transition-none'

export const SCRUB =
  'flex-1 min-w-[120px] cursor-pointer [&_[data-slot=slider-track]]:bg-[var(--napl-border)] [&_[data-slot=slider-range]]:bg-[var(--napl-accent)] [&_[data-slot=slider-thumb]]:size-3.5 [&_[data-slot=slider-thumb]]:border-[var(--napl-accent)] [&_[data-slot=slider-thumb]]:bg-[var(--napl-accent)]'

export const STATUS = 'text-[11px] text-[var(--napl-muted)] [font-variant-numeric:tabular-nums]'

export const PANES_HOST = 'min-w-0'

export const PANES = 'grid grid-cols-1 items-stretch @min-[720px]:grid-cols-2'

export const PANE = 'flex flex-col min-w-0 min-h-0 bg-[var(--napl-bg)] overflow-hidden'

export const PANE_DIVIDER = 'border-t border-[var(--napl-border)] @min-[720px]:border-t-0 @min-[720px]:border-l'

export const GROUP = 'flex items-stretch'

export const PANEL = 'flex flex-col min-w-0 min-h-0'

export const PANE_IN_GROUP = 'flex-auto'

export const RESIZE_HANDLE =
  "relative flex-none self-stretch w-px border-0 p-0 bg-[var(--napl-border)] cursor-col-resize outline-none transition-[background-color] duration-[160ms] ease-[var(--napl-ease)] before:content-[''] before:absolute before:inset-y-0 before:-inset-x-[5px] hover:bg-[var(--napl-accent)] data-[separator=hover]:bg-[var(--napl-accent)] data-[separator=active]:bg-[var(--napl-accent)] focus-visible:outline-2 focus-visible:outline-[color-mix(in_srgb,var(--napl-accent)_60%,transparent)] motion-reduce:transition-none"

export const TAB_STRIP =
  'flex gap-0.5 px-2 bg-[var(--napl-chrome)] border-b border-[var(--napl-border)] overflow-x-auto overflow-y-hidden [scrollbar-width:none] [&::-webkit-scrollbar]:hidden'

export const TAB =
  'relative inline-flex items-center gap-[7px] flex-none pt-2.5 px-3.5 pb-[11px] border-0 bg-transparent text-[var(--napl-muted)] cursor-pointer whitespace-nowrap transition-colors duration-[160ms] ease-[var(--napl-ease)] hover:text-[var(--napl-text)] aria-selected:text-[var(--napl-text)] focus-visible:outline-2 focus-visible:outline-[color-mix(in_srgb,var(--napl-accent)_60%,transparent)] focus-visible:-outline-offset-2 focus-visible:rounded-md motion-reduce:transition-none'

export const TAB_DOT =
  'w-1.5 h-1.5 flex-none rounded-full bg-[var(--napl-muted)] transition-colors duration-[160ms] ease-[var(--napl-ease)] data-[language=napl]:bg-[var(--napl-accent)] data-[language=source]:bg-[#3fb950] data-[language=mapl]:bg-[#d29922] motion-reduce:transition-none'

export const TAB_NAME = '[font-family:var(--napl-code)] text-[12.5px] leading-none'

export const TAB_INDICATOR = 'absolute left-3 right-3 bottom-0 h-0.5 rounded-t-sm bg-[var(--napl-accent)]'

export const STATIC_EDITOR = 'h-full max-h-[min(72vh,620px)] overflow-hidden bg-[var(--napl-bg)]'

export const STATIC_SCROLLER =
  "flex items-start [font-family:var(--napl-code)] text-[13.5px] leading-[1.62] overflow-hidden [font-feature-settings:'calt'_1,'liga'_0]"

export const STATIC_GUTTER = 'flex-none py-3 text-[var(--napl-gutter-text)] text-right select-none'

export const STATIC_GUTTER_LINE = 'px-2 min-w-[20px]'

export const STATIC_CONTENT =
  'flex-auto min-w-0 py-3 text-[var(--napl-text)] whitespace-pre overflow-x-auto ' +
  'supports-[(scrollbar-width:thin)_and_(not_selector(::-webkit-scrollbar))]:[scrollbar-width:thin] ' +
  'supports-[(scrollbar-width:thin)_and_(not_selector(::-webkit-scrollbar))]:[scrollbar-color:var(--napl-border)_transparent] ' +
  '[&::-webkit-scrollbar]:w-[11px] [&::-webkit-scrollbar]:h-[11px] ' +
  '[&::-webkit-scrollbar-track]:bg-transparent ' +
  '[&::-webkit-scrollbar-thumb]:bg-[var(--napl-border)] [&::-webkit-scrollbar-thumb]:bg-clip-content ' +
  '[&::-webkit-scrollbar-thumb]:border-2 [&::-webkit-scrollbar-thumb]:border-transparent [&::-webkit-scrollbar-thumb]:rounded-[7px] ' +
  '[&::-webkit-scrollbar-thumb:hover]:bg-[var(--napl-muted)] ' +
  '[&::-webkit-scrollbar-corner]:bg-transparent'

export const STATIC_LINE = 'pr-0.5 pl-1.5'

export const MARGIN_SECTION = 'mb-4 last:mb-0'

export const MARGIN_LABEL = 'uppercase tracking-[0.07em] text-[10px] font-semibold text-[var(--napl-muted)] mb-[7px]'

export const MARGIN_TASK =
  'whitespace-pre-wrap text-[12.5px] leading-[1.55] text-[var(--napl-text)] [font-family:var(--napl-code)]'

export const MARGIN_ENTRY =
  'border-l-2 border-[var(--napl-border)] py-[3px] pl-2.5 mb-2.5 text-[12.5px] leading-[1.45] data-[severity=error]:border-l-[#f85149] data-[severity=warning]:border-l-[#d29922] data-[severity=info]:border-l-[var(--napl-accent)]'

export const MARGIN_KIND = 'text-[10px] uppercase tracking-[0.05em] text-[var(--napl-muted)] mb-0.5'

export const MARGIN_LOCK = 'inline-flex items-center gap-[7px] text-[12.5px] font-medium text-[#2ea043]'
