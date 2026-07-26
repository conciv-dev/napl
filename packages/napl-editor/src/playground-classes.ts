export const PLAYGROUND =
  'flex flex-col overflow-hidden border border-[var(--napl-border)] rounded-[12px] bg-[var(--napl-bg)] text-[var(--napl-text)] shadow-[var(--napl-shadow)] [font-family:var(--napl-sans)] [container-type:inline-size] [&_.cm-editor]:max-h-[min(72vh,620px)] [&_.cm-scroller]:overflow-auto'

export const CHROME =
  'flex items-center gap-2.5 px-3.5 py-[9px] bg-[var(--napl-chrome)] border-b border-[var(--napl-border)]'

export const DOTS = 'flex gap-[7px]'

export const DOT = 'w-[11px] h-[11px] rounded-full'

export const DOT_RED = 'bg-[#ff5f57]'

export const DOT_AMBER = 'bg-[#febc2e]'

export const DOT_GREEN = 'bg-[#28c840]'

export const TITLE = 'text-[12px] text-[var(--napl-muted)] tracking-[0.01em] [font-family:var(--napl-code)]'

export const SHELL_TABS =
  'flex gap-1 px-2 pt-1.5 bg-[var(--napl-chrome)] border-b border-[var(--napl-border)] overflow-x-auto [scrollbar-width:thin]'

export const SHELL_TAB =
  'flex flex-col items-start gap-px pt-1.5 px-3 pb-2 border-0 border-b-2 border-b-transparent rounded-t-[7px] bg-transparent text-[var(--napl-muted)] cursor-pointer [font:inherit] whitespace-nowrap transition-[color,background-color] duration-[160ms] ease-[var(--napl-ease)] hover:text-[var(--napl-text)] hover:bg-[color-mix(in_srgb,var(--napl-text)_5%,transparent)] aria-selected:text-[var(--napl-text)] aria-selected:bg-[var(--napl-bg)] aria-selected:border-b-[var(--napl-accent)] motion-reduce:transition-none'

export const SHELL_TAB_KIND = 'text-[9px] uppercase tracking-[0.07em] opacity-70'

export const SHELL_TAB_NAME = 'text-[12.5px] [font-family:var(--napl-code)]'

export const EDITOR_PANE = 'flex-auto min-w-0 min-h-0 overflow-hidden bg-[var(--napl-bg)]'

export const MARGIN_PANE =
  'border-t border-[var(--napl-border)] px-4 py-3.5 text-[13px] max-h-[min(48vh,360px)] overflow-auto bg-[var(--napl-chrome)] [font-family:var(--fd-font-sans,ui-sans-serif,system-ui,-apple-system,sans-serif)]'

export const PLACEHOLDER = 'text-[var(--napl-muted)]'
