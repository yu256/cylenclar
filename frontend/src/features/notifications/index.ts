export {
  createPushSubscription,
  deletePushSubscription,
  listPushSubscriptions,
  notificationPageLoader,
  saveNotificationPreferences,
  type NotificationPageData,
  type NotificationPreferences,
  type PushSubscriptionRecord,
} from "./api/notifications-api";

export async function loadNotificationSettingsPage() {
  const { NotificationSettingsPage } = await import("./ui/NotificationSettingsPage");
  return { Component: NotificationSettingsPage };
}
