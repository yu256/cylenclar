import { useMemo } from "react";
import {
  Link,
  NavLink,
  Outlet,
  createBrowserRouter,
  redirect,
  useLocation,
  useNavigation,
  useRouteError,
} from "react-router";
import { ApiError } from "@/shared/lib/http";
import { RouterProvider } from "react-router/dom";
import {
  Bell,
  CalendarDays,
  CreditCard,
  ListChecks,
  Menu,
  Plus,
  CalendarClock,
  TriangleAlert,
} from "lucide-react";

import { calendarPageLoader, loadCalendarPage } from "./features/calendar";
import {
  contractOccurrencePageLoader,
  contractPageLoader,
  contractsPageLoader,
  loadContractFormPage,
  loadContractListPage,
  loadContractOccurrencePage,
} from "./features/contracts";
import { eventPageLoader, loadEventFormPage } from "./features/events";
import { loadNotificationSettingsPage, notificationPageLoader } from "./features/notifications";
import { loadPendingItemsPage, pendingItemsPageLoader } from "./features/pending-items";
import { loadUpcomingPage, upcomingPageLoader } from "./features/upcoming";
import { detectUserTimezone, formatTimezoneLabel } from "@/shared/lib/timezone";
import { Badge } from "@/shared/ui/badge";
import { Button } from "@/shared/ui/button";
import { Sheet, SheetContent, SheetHeader, SheetTitle, SheetTrigger } from "@/shared/ui/sheet";

const navItems = [
  { to: "/calendar", label: "カレンダー", icon: CalendarDays },
  { to: "/contracts", label: "契約", icon: CreditCard },
  { to: "/upcoming", label: "近日予定", icon: CalendarClock },
  { to: "/pending-items", label: "やること", icon: ListChecks },
  { to: "/settings/notifications", label: "通知", icon: Bell },
] as const;

function formatRouteTitle(pathname: string) {
  if (pathname.startsWith("/contracts")) {
    return "契約";
  }
  if (pathname.startsWith("/events")) {
    return "予定";
  }
  if (pathname.startsWith("/upcoming")) {
    return "近日予定";
  }
  if (pathname.startsWith("/pending-items")) {
    return "やること";
  }
  if (pathname.startsWith("/settings/notifications")) {
    return "通知";
  }
  return "カレンダー";
}

function NavigationLinks({ compact = false }: { compact?: boolean }) {
  return (
    <nav className={compact ? "grid gap-2" : "grid gap-2"}>
      {navItems.map((item) => {
        const Icon = item.icon;

        return (
          <NavLink
            key={item.to}
            to={item.to}
            viewTransition
            className={({ isActive }) =>
              [
                "flex items-center gap-3 rounded-3xl px-4 py-3 text-sm font-medium transition",
                isActive
                  ? "bg-primary text-primary-foreground shadow-[0_20px_45px_-30px_rgba(123,55,214,0.5)]"
                  : "text-foreground/72 hover:bg-background/70 hover:text-foreground",
              ].join(" ")
            }
          >
            <Icon className="size-4" />
            {item.label}
          </NavLink>
        );
      })}
    </nav>
  );
}

function AppShell() {
  const navigation = useNavigation();
  const location = useLocation();
  const timezone = useMemo(() => detectUserTimezone(), []);

  return (
    <div className="@container/app-shell min-h-screen px-3 py-3 sm:px-4 sm:py-4 lg:px-6">
      <div className="mx-auto grid max-w-400 gap-4 @5xl/app-shell:grid-cols-[280px_minmax(0,1fr)]">
        <aside className="hidden min-w-0 @5xl/app-shell:block">
          <div className="app-panel sticky top-4 flex max-h-[calc(100dvh-2rem)] flex-col overflow-hidden p-5">
            <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain pr-1">
              <div className="space-y-6">
                <NavigationLinks />

                <div className="space-y-3 rounded-[28px] border border-border/70 bg-background/70 p-4">
                  <div className="text-xs font-medium text-muted-foreground">新規作成</div>
                  <Button asChild className="w-full justify-start">
                    <NavLink to="/events/new" viewTransition>
                      <Plus />
                      予定を追加
                    </NavLink>
                  </Button>
                  <Button asChild variant="outline" className="w-full justify-start">
                    <NavLink to="/contracts/new" viewTransition>
                      <Plus />
                      契約を追加
                    </NavLink>
                  </Button>
                </div>
              </div>
            </div>
          </div>
        </aside>

        <div className="min-w-0 space-y-4">
          <header className="app-panel sticky top-4 z-20 overflow-hidden px-4 py-4 md:px-6">
            {navigation.state !== "idle" ? (
              <div className="absolute inset-x-0 top-0 h-1 bg-linear-to-r from-primary via-accent to-secondary" />
            ) : null}
            <div className="flex items-center justify-between gap-4">
              <div className="flex min-w-0 items-center gap-3">
                <Sheet>
                  <SheetTrigger asChild>
                    <Button className="@5xl/app-shell:hidden" size="icon-sm" variant="outline">
                      <Menu />
                    </Button>
                  </SheetTrigger>
                  <SheetContent side="left" className="p-0">
                    <div className="flex h-full min-h-0 flex-col">
                      <SheetHeader className="shrink-0 border-b border-border/70">
                        <SheetTitle>Cylenclar</SheetTitle>
                      </SheetHeader>
                      <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-6 pb-[calc(1.5rem+env(safe-area-inset-bottom))] pt-6">
                        <div className="space-y-6">
                          <NavigationLinks compact />
                          <div className="space-y-3">
                            <Button asChild className="w-full justify-start">
                              <NavLink to="/events/new" viewTransition>
                                <Plus />
                                予定を追加
                              </NavLink>
                            </Button>
                            <Button asChild className="w-full justify-start" variant="outline">
                              <NavLink to="/contracts/new" viewTransition>
                                <Plus />
                                契約を追加
                              </NavLink>
                            </Button>
                          </div>
                        </div>
                      </div>
                    </div>
                  </SheetContent>
                </Sheet>

                <div className="min-w-0 truncate text-xl font-semibold @sm/app-shell:text-2xl">
                  {formatRouteTitle(location.pathname)}
                </div>
              </div>

              <div className="hidden items-center gap-3 @md/app-shell:flex">
                <Badge variant="outline">{formatTimezoneLabel(timezone)}</Badge>
              </div>
            </div>
          </header>

          <main className="min-w-0 pb-8">
            <Outlet />
          </main>
        </div>
      </div>
    </div>
  );
}

function errorMessage(error: unknown): string {
  if (error instanceof ApiError && error.status === 404) {
    return "このページは存在しないか、すでに削除されています。";
  }
  if (error instanceof Error) {
    if (error.name === "TypeError" || error.name === "AbortError") {
      return "読み込みに失敗しました。通信状況を確認してください。";
    }
    return error.message;
  }
  return "ページを読み込めませんでした。";
}

function AppErrorBoundary() {
  const error = useRouteError();

  return (
    <div className="min-h-screen p-6">
      <div className="app-panel mx-auto max-w-2xl p-8">
        <div className="mb-4 flex items-center gap-3">
          <TriangleAlert className="size-5 text-destructive" />
          <div className="text-xl font-semibold">エラー</div>
        </div>
        <p className="mb-4 text-sm leading-6 text-muted-foreground">{errorMessage(error)}</p>
        <Link to="/calendar" className="text-sm text-primary hover:underline">
          カレンダーに戻る
        </Link>
      </div>
    </div>
  );
}

const router = createBrowserRouter([
  {
    path: "/",
    element: <AppShell />,
    errorElement: <AppErrorBoundary />,
    children: [
      {
        index: true,
        loader: () => redirect("/calendar"),
      },
      {
        path: "calendar",
        loader: calendarPageLoader,
        lazy: loadCalendarPage,
      },
      {
        path: "events/new",
        loader: eventPageLoader,
        lazy: loadEventFormPage,
      },
      {
        path: "events/:eventId",
        loader: eventPageLoader,
        lazy: loadEventFormPage,
      },
      {
        path: "contracts",
        loader: contractsPageLoader,
        lazy: loadContractListPage,
      },
      {
        path: "contracts/new",
        loader: contractPageLoader,
        lazy: loadContractFormPage,
      },
      {
        path: "contracts/:contractId",
        loader: contractPageLoader,
        lazy: loadContractFormPage,
      },
      {
        path: "contracts/:contractId/occurrences/:occurrenceId",
        loader: contractOccurrencePageLoader,
        lazy: loadContractOccurrencePage,
      },
      {
        path: "upcoming",
        loader: upcomingPageLoader,
        lazy: loadUpcomingPage,
      },
      {
        path: "pending-items",
        loader: pendingItemsPageLoader,
        lazy: loadPendingItemsPage,
      },
      {
        path: "settings/notifications",
        loader: notificationPageLoader,
        lazy: loadNotificationSettingsPage,
      },
    ],
  },
]);

export default function App() {
  return <RouterProvider router={router} />;
}
