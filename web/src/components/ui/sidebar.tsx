import * as React from 'react'
import { createDrawerController, type DrawerController } from '@ui-sdk/react/drawer'
import { renderElement, type RenderProp } from '@ui-sdk/react/primitive'
import { Button } from '@/components/ui/button'
import { Drawer, DrawerContent, DrawerTitle, DrawerTrigger } from '@/components/ui/drawer'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { type Transition } from '@/lib/motion'
import { useTransition } from '@/lib/use-motion'
import { cn } from '@/lib/utils'

/** Below this width the sidebar is a drawer from the left. */
const MOBILE = '(max-width: 767px)'

function useIsMobile(): boolean {
  return React.useSyncExternalStore(
    (changed) => {
      const media = matchMedia(MOBILE)
      media.addEventListener('change', changed)
      return () => media.removeEventListener('change', changed)
    },
    () => matchMedia(MOBILE).matches,
    () => false,
  )
}

interface SidebarState {
  /** Wide with labels, or narrowed to its icons. The drawer on a phone opens and closes on its own. */
  open: boolean
  setOpen: (open: boolean) => void
  /** Narrows or widens the sidebar, or on a phone opens or closes the drawer. */
  toggle: () => void
  isMobile: boolean
  drawer: DrawerController
  id: string
}

const SidebarContext = React.createContext<SidebarState | null>(null)

function useSidebar(): SidebarState {
  const state = React.useContext(SidebarContext)
  if (!state) throw new Error('useSidebar needs a SidebarProvider above it.')
  return state
}

type DivProps = React.ComponentProps<'div'> & { render?: RenderProp }

/**
 * Holds the sidebar's state and lays the sidebar beside the page. It fills the viewport's height
 * by default; give it another height to nest it. Ctrl or Cmd + B toggles the sidebar.
 */
function SidebarProvider({
  open: openProp,
  defaultOpen = true,
  onOpenChange,
  shortcut = 'b',
  className,
  style,
  children,
  ...props
}: React.ComponentProps<'div'> & { open?: boolean; defaultOpen?: boolean; onOpenChange?: (open: boolean) => void; shortcut?: string | false }) {
  const isMobile = useIsMobile()
  const [drawer] = React.useState(() => createDrawerController())
  const [uncontrolled, setUncontrolled] = React.useState(defaultOpen)
  const open = openProp ?? uncontrolled
  const id = React.useId()

  const state = React.useMemo<SidebarState>(() => {
    const setOpen = (next: boolean) => {
      setUncontrolled(next)
      onOpenChange?.(next)
    }
    return { open, setOpen, toggle: () => (isMobile ? drawer.toggle() : setOpen(!open)), isMobile, drawer, id }
  }, [open, onOpenChange, isMobile, drawer, id])

  React.useEffect(() => {
    if (!shortcut) return
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key.toLowerCase() !== shortcut || !(event.metaKey || event.ctrlKey) || event.altKey || event.shiftKey) return
      event.preventDefault()
      state.toggle()
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [shortcut, state])

  return (
    <SidebarContext.Provider value={state}>
      <div
        data-slot="sidebar-wrapper"
        style={{ '--sidebar-width': '16rem', '--sidebar-width-icon': '3rem', ...style } as React.CSSProperties}
        className={cn('flex h-svh w-full overflow-hidden', className)}
        {...props}
      >
        {children}
      </div>
    </SidebarContext.Provider>
  )
}

/** Widening and narrowing, timed by the motion tokens. */
const resize = { properties: ['width'], duration: 'base' } as const satisfies Transition

/**
 * The navigation itself, named by `label`. Beside the page it narrows to its icons when closed,
 * unless `collapsible="none"`. On a phone it is a drawer from the left that SidebarTrigger opens.
 */
function Sidebar({
  label = 'Main',
  collapsible = 'icon',
  className,
  children,
  ref,
  ...props
}: React.ComponentProps<'nav'> & { label?: string; collapsible?: 'icon' | 'none' }) {
  const { open, isMobile, drawer, id } = useSidebar()
  const motion = useTransition(resize, ref)
  const collapsed = !open && collapsible === 'icon'
  if (isMobile)
    return (
      <Drawer side="left" controller={drawer}>
        <DrawerContent className="w-(--sidebar-width) max-w-[85vw]">
          <DrawerTitle className="sr-only">{label}</DrawerTitle>
          <nav data-slot="sidebar" data-mobile="" aria-label={label} className={cn('group/sidebar flex min-h-0 flex-1 flex-col', className)} {...props}>
            {children}
          </nav>
        </DrawerContent>
      </Drawer>
    )
  return (
    <nav
      ref={motion}
      id={id}
      data-slot="sidebar"
      data-collapsed={collapsed || undefined}
      aria-label={label}
      className={cn(
        'group/sidebar flex h-full w-(--sidebar-width) shrink-0 flex-col overflow-hidden border-r border-border bg-card text-sm text-card-foreground data-collapsed:w-(--sidebar-width-icon)',
        className,
      )}
      {...props}
    >
      {children}
    </nav>
  )
}

const svg = { viewBox: '0 0 24 24', fill: 'none', stroke: 'currentColor', strokeWidth: 2, strokeLinecap: 'round', strokeLinejoin: 'round', 'aria-hidden': true } as const

function PanelIcon() {
  return (
    <svg {...svg}>
      <rect width="18" height="18" x="3" y="3" rx="2" />
      <path d="M9 3v18" />
    </svg>
  )
}

/** Toggles the sidebar: narrows and widens it beside the page, or opens the drawer on a phone. */
function SidebarTrigger({ className, onClick, ...props }: React.ComponentProps<typeof Button>) {
  const { open, toggle, isMobile, drawer, id } = useSidebar()
  const look = { variant: 'ghost', size: 'icon-sm', 'aria-label': 'Toggle sidebar', 'data-slot': 'sidebar-trigger', className: cn('text-muted-foreground', className) } as const
  if (isMobile)
    return (
      <DrawerTrigger controller={drawer} render={<Button {...look} {...props} />}>
        <PanelIcon />
      </DrawerTrigger>
    )
  return (
    <Button
      {...look}
      aria-expanded={open}
      aria-controls={id}
      onClick={(...args: Parameters<NonNullable<typeof onClick>>) => {
        onClick?.(...args)
        toggle()
      }}
      {...props}
    >
      <PanelIcon />
    </Button>
  )
}

function part(tag: 'div' | 'ul' | 'li', slot: string, base: string, { className, render, ...props }: DivProps) {
  return renderElement(tag, { ...props, 'data-slot': slot, className: cn(base, className) }, render)
}

/** The top of the sidebar, for a product name or a workspace switcher. Hide text when narrowed with `group-data-collapsed/sidebar:hidden`. */
function SidebarHeader(props: DivProps) {
  return part('div', 'sidebar-header', 'flex flex-col gap-2 p-2', props)
}

/** The bottom of the sidebar, for an account menu or settings. */
function SidebarFooter(props: DivProps) {
  return part('div', 'sidebar-footer', 'mt-auto flex flex-col gap-2 p-2', props)
}

/** The scrolling middle between header and footer. */
function SidebarContent(props: DivProps) {
  return part('div', 'sidebar-content', 'flex min-h-0 flex-1 flex-col gap-2 overflow-x-hidden overflow-y-auto', props)
}

function SidebarGroup(props: DivProps) {
  return part('div', 'sidebar-group', 'flex flex-col gap-1 p-2', props)
}

/** A group's heading. It hides while the sidebar is narrowed. */
function SidebarGroupLabel(props: DivProps) {
  return part('div', 'sidebar-group-label', 'flex h-7 items-center px-2 text-xs font-medium whitespace-nowrap text-muted-foreground group-data-collapsed/sidebar:sr-only', props)
}

function SidebarMenu(props: React.ComponentProps<'ul'> & { render?: RenderProp }) {
  return part('ul', 'sidebar-menu', 'flex flex-col gap-0.5', props as DivProps)
}

function SidebarMenuItem(props: React.ComponentProps<'li'> & { render?: RenderProp }) {
  return part('li', 'sidebar-menu-item', 'relative', props as DivProps)
}

/**
 * A row: an icon and a label in a `<span>`. `render={<a href="/bills" />}` makes it a link. `isActive`
 * marks the current page. While the sidebar is narrowed the label is hidden from view, still read
 * by screen readers, and `tooltip` shows it on hover and focus. On a phone, choosing a row closes the drawer.
 */
function SidebarMenuButton({
  isActive = false,
  tooltip,
  className,
  render,
  onClick,
  ...props
}: React.ComponentProps<'button'> & { isActive?: boolean; tooltip?: string; render?: RenderProp }) {
  const { open, isMobile, drawer } = useSidebar()
  const button = renderElement(
    'button',
    {
      ...(render ? {} : { type: 'button' as const }),
      ...props,
      'data-slot': 'sidebar-menu-button',
      'data-active': isActive || undefined,
      'aria-current': isActive ? 'page' : undefined,
      onClick: (event: React.MouseEvent<HTMLButtonElement>) => {
        onClick?.(event)
        if (isMobile) drawer.close()
      },
      className: cn(
        "flex h-8 w-full items-center gap-2 overflow-hidden rounded-md px-2 text-left text-sm whitespace-nowrap outline-none transition-[color,background-color,box-shadow] hover:bg-accent hover:text-accent-foreground focus-visible:ring-2 focus-visible:ring-ring data-active:bg-accent data-active:font-medium data-active:text-accent-foreground [&>span]:truncate [&>svg]:size-4 [&>svg]:shrink-0 [&>svg:not([class*='text-'])]:text-muted-foreground data-active:[&>svg]:text-foreground group-data-collapsed/sidebar:size-8 group-data-collapsed/sidebar:justify-center group-data-collapsed/sidebar:px-0 group-data-collapsed/sidebar:[&>span]:sr-only",
        className,
      ),
    },
    render,
  )
  if (!tooltip) return button
  return (
    <Tooltip disabled={open || isMobile}>
      <TooltipTrigger render={button} />
      <TooltipContent side="right">{tooltip}</TooltipContent>
    </Tooltip>
  )
}

/** The page beside the sidebar. Render it as your `<main>` with `render={<main />}`. */
function SidebarInset(props: DivProps) {
  return part('div', 'sidebar-inset', 'flex min-w-0 flex-1 flex-col overflow-auto bg-background', props)
}

export {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupLabel,
  SidebarHeader,
  SidebarInset,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarProvider,
  SidebarTrigger,
  useSidebar,
}
