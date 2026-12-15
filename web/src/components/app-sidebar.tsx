import { Link, useRouterState } from '@tanstack/react-router'
import { ArrowLeftRight, Award, ChartColumnStacked, LayoutDashboard, Monitor, Moon, Repeat, ShieldCheck, Sun, TrendingUp } from 'lucide-react'
import type * as React from 'react'
import { Menu, MenuContent, MenuGroup, MenuGroupLabel, MenuRadioGroup, MenuRadioItem, MenuTrigger } from '@/components/ui/menu'
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupLabel,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
} from '@/components/ui/sidebar'
import { setTheme, useTheme, type ThemeChoice } from '@/lib/theme'

type NavPath = '/' | '/spending' | '/recurring' | '/forecast' | '/charges' | '/rewards' | '/transactions'

export const NAV: Array<{ to: NavPath; label: string; icon: React.ComponentType<{ 'aria-hidden'?: boolean }> }> = [
  { to: '/', label: 'Overview', icon: LayoutDashboard },
  { to: '/spending', label: 'Spending', icon: ChartColumnStacked },
  { to: '/recurring', label: 'Subscriptions & EMIs', icon: Repeat },
  { to: '/forecast', label: 'Forecast', icon: TrendingUp },
  { to: '/charges', label: 'Charges & checks', icon: ShieldCheck },
  { to: '/rewards', label: 'Rewards', icon: Award },
  { to: '/transactions', label: 'Transactions', icon: ArrowLeftRight },
]

function isActive(path: string, to: NavPath) {
  return to === '/' ? path === '/' : path === to || path.startsWith(`${to}/`)
}

const themeIcon: Record<ThemeChoice, React.ComponentType<{ 'aria-hidden'?: boolean }>> = { light: Sun, dark: Moon, system: Monitor }
const themeName: Record<ThemeChoice, string> = { light: 'Light', dark: 'Dark', system: 'System' }

function ThemeMenu() {
  const theme = useTheme()
  const Icon = themeIcon[theme]
  return (
    <Menu>
      <MenuTrigger render={<SidebarMenuButton tooltip={`Theme: ${themeName[theme]}`} />}>
        <Icon aria-hidden />
        <span>Theme: {themeName[theme]}</span>
      </MenuTrigger>
      <MenuContent side="top" className="w-40">
        <MenuGroup>
          <MenuGroupLabel>Theme</MenuGroupLabel>
          <MenuRadioGroup value={theme} onValueChange={(v: string) => setTheme(v as ThemeChoice)}>
            {(['light', 'dark', 'system'] as const).map((t) => (
              <MenuRadioItem key={t} value={t} closeOnSelect>
                {themeName[t]}
              </MenuRadioItem>
            ))}
          </MenuRadioGroup>
        </MenuGroup>
      </MenuContent>
    </Menu>
  )
}

export function AppSidebar() {
  const path = useRouterState({ select: (s) => s.location.pathname })
  return (
    <Sidebar label="cardwatch">
      <SidebarHeader>
        <Link
          to="/"
          className="flex h-8 items-center gap-2 rounded-md px-2 font-semibold tracking-tight outline-none focus-visible:ring-2 focus-visible:ring-ring group-data-collapsed/sidebar:justify-center group-data-collapsed/sidebar:px-0"
        >
          <Logo />
          <span className="truncate group-data-collapsed/sidebar:hidden">cardwatch</span>
        </Link>
      </SidebarHeader>
      <SidebarContent>
        <SidebarGroup>
          <SidebarGroupLabel>Cards</SidebarGroupLabel>
          <SidebarMenu>
            {NAV.map(({ to, label, icon: Icon }) => (
              <SidebarMenuItem key={to}>
                <SidebarMenuButton isActive={isActive(path, to)} tooltip={label} render={<Link to={to} />}>
                  <Icon aria-hidden />
                  <span>{label}</span>
                </SidebarMenuButton>
              </SidebarMenuItem>
            ))}
          </SidebarMenu>
        </SidebarGroup>
      </SidebarContent>
      <SidebarFooter>
        <SidebarMenu>
          <SidebarMenuItem>
            <ThemeMenu />
          </SidebarMenuItem>
        </SidebarMenu>
      </SidebarFooter>
    </Sidebar>
  )
}

function Logo() {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true" className="size-6 shrink-0">
      <rect x="1.5" y="4.5" width="21" height="15" rx="3.5" className="fill-primary" />
      <rect x="1.5" y="8.25" width="21" height="2.5" className="fill-primary-foreground/70" />
      <rect x="5" y="14" width="6" height="2" rx="1" className="fill-primary-foreground/80" />
    </svg>
  )
}
