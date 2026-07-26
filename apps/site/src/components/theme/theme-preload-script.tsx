const THEME_PRELOAD_SCRIPT =
  "try{if(window.matchMedia('(prefers-color-scheme: dark)').matches){document.documentElement.classList.add('dark')}}catch(error){}"

export function ThemePreloadScript() {
  return <script dangerouslySetInnerHTML={{__html: THEME_PRELOAD_SCRIPT}} />
}
