import type { LoaderFunctionArgs } from "react-router";

import { requestJson } from "@/shared/lib/http";

export type NotificationPreferences = {
  owner_id: string;
  ordinary_event_enabled: boolean;
  contract_enabled: boolean;
  updated_at: string;
};

export type PushSubscriptionRecord = {
  id: string;
  endpoint: string;
  created_at: string;
  updated_at: string;
};

export type NotificationPageData = {
  vapidPublicKey: string | null;
  preferences: NotificationPreferences;
  subscriptions: PushSubscriptionRecord[];
};

export async function notificationPageLoader({
  request,
}: LoaderFunctionArgs): Promise<NotificationPageData> {
  const [settings, subscriptions] = await Promise.all([
    requestJson<NotificationPreferences & { vapid_public_key: string | null }>(
      "/notification-preferences",
      {
        signal: request.signal,
      },
    ),
    requestJson<PushSubscriptionRecord[]>("/push-subscriptions", {
      signal: request.signal,
    }),
  ]);

  const { vapid_public_key: vapidPublicKey, ...preferences } = settings;
  return { preferences, subscriptions, vapidPublicKey };
}

export async function saveNotificationPreferences(
  preferences: Pick<NotificationPreferences, "ordinary_event_enabled" | "contract_enabled">,
) {
  return requestJson<NotificationPreferences>("/notification-preferences", {
    method: "PUT",
    body: JSON.stringify(preferences),
  });
}

export async function createPushSubscription(payload: {
  endpoint: string;
  p256dh: string;
  auth: string;
}) {
  return requestJson<PushSubscriptionRecord>("/push-subscriptions", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export async function deletePushSubscription(subscriptionId: string) {
  return requestJson<{ ok: boolean }>(`/push-subscriptions/${subscriptionId}`, {
    method: "DELETE",
  });
}

export async function listPushSubscriptions() {
  return requestJson<PushSubscriptionRecord[]>("/push-subscriptions");
}
