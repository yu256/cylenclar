export { upcomingPageLoader, type UpcomingItem, type UpcomingPageData } from "./api/upcoming-api";

export async function loadUpcomingPage() {
  const { UpcomingPage } = await import("./ui/UpcomingPage");
  return { Component: UpcomingPage };
}
