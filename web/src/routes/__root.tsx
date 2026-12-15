import type { QueryClient } from '@tanstack/react-query'
import { createRootRouteWithContext, Link, Outlet, useRouterState } from '@tanstack/react-router'
import { AppSidebar, NAV } from '@/components/app-sidebar'
import { EmptyState, Page } from '@/components/page'
import { Button } from '@/components/ui/button'
import { Separator } from '@/components/ui/separator'
import { SidebarInset, SidebarProvider, SidebarTrigger } from '@/components/ui/sidebar'
import { Toaster } from '@/components/ui/toast'

export const Route = createRootRouteWithContext<{ queryClient: QueryClient }>()({
  component: Shell,
  notFoundComponent: () => (
    <Page title="Page not found">
      <EmptyState
        title="There is no page here"
        action={
          <Button variant="outline" size="sm" render={<Link to="/" />}>
            Go to the overview
          </Button>
        }
      >
        Check the address, or pick a page from the sidebar.
      </EmptyState>
    </Page>
  ),
})

function CurrentPage() {
  const path = useRouterState({ select: (s) => s.location.pathname })
  const nav = NAV.find((n) => (n.to === '/' ? path === '/' : path.startsWith(n.to)))
  return <span className="truncate text-sm text-muted-foreground">{nav?.label ?? (path.startsWith('/statements/') ? 'Statement' : 'cardwatch')}</span>
}

function Shell() {
  return (
    <SidebarProvider>
      <AppSidebar />
      <SidebarInset render={<main />}>
        <div className="sticky top-0 z-20 flex h-12 shrink-0 items-center gap-2 border-b border-border bg-background/85 px-3 backdrop-blur supports-[backdrop-filter]:bg-background/70">
          <SidebarTrigger />
          <Separator orientation="vertical" className="h-4 data-[orientation=vertical]:self-center" />
          <CurrentPage />
        </div>
        <Outlet />
      </SidebarInset>
      <Toaster />
    </SidebarProvider>
  )
}
