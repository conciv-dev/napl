import type {BaseLayoutProps} from 'fumadocs-ui/layouts/shared'
import {appName, gitConfig} from './shared'
import {SiteThemeToggle} from '@/components/theme/site-theme-toggle'

export function baseOptions(): BaseLayoutProps {
  return {
    nav: {
      title: appName,
    },
    githubUrl: `https://github.com/${gitConfig.user}/${gitConfig.repo}`,
    themeSwitch: {
      component: <SiteThemeToggle />,
    },
  }
}
