import { useMemo, useState } from "react";
import { BellRing, Laptop, Trash2 } from "lucide-react";
import { useLoaderData } from "react-router";

import {
  createPushSubscription,
  deletePushSubscription,
  listPushSubscriptions,
  saveNotificationPreferences,
  type NotificationPageData,
} from "../api/notifications-api";
import { ensureAppServiceWorkerRegistration } from "@/features/pwa";
import { Alert, AlertDescription, AlertTitle } from "@/shared/ui/alert";
import { Badge } from "@/shared/ui/badge";
import { Button } from "@/shared/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/shared/ui/card";
import { Switch } from "@/shared/ui/switch";

function decodeBase64Url(value: string) {
  const padding = "=".repeat((4 - (value.length % 4)) % 4);
  const base64 = (value + padding).replaceAll("-", "+").replaceAll("_", "/");
  const binary = atob(base64);
  const bytes = new Uint8Array(binary.length);

  for (let index = 0; index < binary.length; index += 1) {
    bytes[index] = binary.charCodeAt(index);
  }

  return bytes;
}

async function registerCurrentDevice(vapidPublicKey: string | null) {
  if (!("serviceWorker" in navigator) || !("PushManager" in window)) {
    throw new Error("このブラウザはプッシュ通知に対応していません。");
  }

  if (!vapidPublicKey) {
    throw new Error("通知用の公開鍵が設定されていません。");
  }

  const permission = await Notification.requestPermission();
  if (permission !== "granted") {
    throw new Error("通知の許可が得られませんでした。");
  }

  const registration = await ensureAppServiceWorkerRegistration();
  if (!registration) {
    throw new Error("このブラウザでは Service Worker を登録できません。");
  }

  const readyRegistration = await navigator.serviceWorker.ready;
  const activeRegistration = readyRegistration ?? registration;

  const existing = await activeRegistration.pushManager.getSubscription();
  const subscription =
    existing ??
    (await activeRegistration.pushManager.subscribe({
      userVisibleOnly: true,
      applicationServerKey: decodeBase64Url(vapidPublicKey) as BufferSource,
    }));

  const json = subscription.toJSON();
  if (!json.keys?.p256dh || !json.keys.auth) {
    throw new Error("プッシュ通知の登録情報を取得できませんでした。");
  }

  return {
    endpoint: subscription.endpoint,
    p256dh: json.keys.p256dh,
    auth: json.keys.auth,
  };
}

function shortenEndpoint(endpoint: string) {
  if (endpoint.length <= 56) {
    return endpoint;
  }

  return `${endpoint.slice(0, 36)}…${endpoint.slice(-16)}`;
}

function NotificationEditor({ initialData }: { initialData: NotificationPageData }) {
  const [preferences, setPreferences] = useState(initialData.preferences);
  const [subscriptions, setSubscriptions] = useState(initialData.subscriptions);
  const [isSaving, setIsSaving] = useState(false);
  const [isRegistering, setIsRegistering] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const pushSupport = useMemo(() => "serviceWorker" in navigator && "PushManager" in window, []);

  async function handlePreferencesSave() {
    setIsSaving(true);
    setError(null);
    setMessage(null);

    try {
      const nextPreferences = await saveNotificationPreferences({
        ordinary_event_enabled: preferences.ordinary_event_enabled,
        contract_enabled: preferences.contract_enabled,
      });
      setPreferences(nextPreferences);
      setMessage("通知設定を保存しました。");
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "通知設定を保存できませんでした。");
    } finally {
      setIsSaving(false);
    }
  }

  async function handleDeviceRegistration() {
    setIsRegistering(true);
    setError(null);
    setMessage(null);

    try {
      const payload = await registerCurrentDevice(initialData.vapidPublicKey);
      await createPushSubscription(payload);
      const nextSubscriptions = await listPushSubscriptions();
      setSubscriptions(nextSubscriptions);
      setMessage("このブラウザを通知先として登録しました。");
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "このブラウザを登録できませんでした。");
    } finally {
      setIsRegistering(false);
    }
  }

  async function handleSubscriptionDelete(subscriptionId: string) {
    setError(null);
    setMessage(null);

    try {
      await deletePushSubscription(subscriptionId);
      setSubscriptions((current) => current.filter((item) => item.id !== subscriptionId));
      setMessage("通知先を削除しました。");
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "通知先を削除できませんでした。");
    }
  }

  return (
    <div className="space-y-6">
      {error ? (
        <Alert
          variant="destructive"
          className="app-panel border-destructive/20 bg-destructive/5 px-5 py-4"
        >
          <AlertTitle>処理に失敗しました</AlertTitle>
          <AlertDescription>{error}</AlertDescription>
        </Alert>
      ) : null}
      {message ? (
        <Alert className="app-panel border-emerald-200 bg-emerald-50/80 px-5 py-4">
          <AlertTitle>保存しました</AlertTitle>
          <AlertDescription>{message}</AlertDescription>
        </Alert>
      ) : null}

      {!pushSupport ? (
        <Alert className="app-panel border-amber-200 bg-amber-50/80 px-5 py-4">
          <AlertTitle>プッシュ通知は利用できません</AlertTitle>
          <AlertDescription>
            このブラウザではプッシュ通知を登録できません。通知設定の保存自体は利用できます。
          </AlertDescription>
        </Alert>
      ) : null}

      <div className="grid gap-6 xl:grid-cols-[minmax(0,1fr)_22rem]">
        <div className="space-y-6">
          <Card className="app-panel">
            <CardHeader className="px-6 py-5">
              <div className="flex items-center gap-3">
                <BellRing className="size-5 text-primary" />
                <CardTitle className="text-2xl">通知設定</CardTitle>
              </div>
            </CardHeader>
            <CardContent className="space-y-4 px-6 pb-6">
              <div className="rounded-[24px] border border-border/70 bg-background/72 px-4 py-4">
                <div className="flex items-start justify-between gap-4">
                  <div className="space-y-1">
                    <div className="text-sm font-semibold">予定の通知</div>
                    <div className="text-xs leading-5 text-muted-foreground">
                      予定ごとに設定した時刻にお知らせします。
                    </div>
                  </div>
                  <Switch
                    checked={preferences.ordinary_event_enabled}
                    onCheckedChange={(checked) =>
                      setPreferences((current) => ({
                        ...current,
                        ordinary_event_enabled: checked,
                      }))
                    }
                  />
                </div>
              </div>

              <div className="rounded-[24px] border border-border/70 bg-background/72 px-4 py-4">
                <div className="flex items-start justify-between gap-4">
                  <div className="space-y-1">
                    <div className="text-sm font-semibold">契約の通知</div>
                    <div className="text-xs leading-5 text-muted-foreground">
                      初回請求は6時間前、定期・単発請求と精算は2日前、解約期限は3日前にお知らせします。定期請求だけを止めるには契約詳細で変更してください。再開前に通知時刻を迎えた定期請求は届きません。
                    </div>
                  </div>
                  <Switch
                    checked={preferences.contract_enabled}
                    onCheckedChange={(checked) =>
                      setPreferences((current) => ({
                        ...current,
                        contract_enabled: checked,
                      }))
                    }
                  />
                </div>
              </div>

              <Button onClick={() => void handlePreferencesSave()} disabled={isSaving}>
                {isSaving ? "保存中..." : "設定を保存"}
              </Button>
            </CardContent>
          </Card>
        </div>

        <div className="space-y-6 xl:sticky xl:top-6 xl:h-fit">
          <Card className="app-panel">
            <CardHeader className="px-6 py-5">
              <div className="flex items-center gap-3">
                <Laptop className="size-5 text-primary" />
                <CardTitle className="text-xl">このブラウザ</CardTitle>
              </div>
              <CardDescription>このブラウザを通知先として登録します。</CardDescription>
            </CardHeader>
            <CardContent className="space-y-4 px-6 pb-6">
              <Button
                onClick={() => void handleDeviceRegistration()}
                disabled={!pushSupport || isRegistering}
              >
                {isRegistering ? "登録中..." : "ブラウザを登録"}
              </Button>
              <div className="space-y-3">
                {subscriptions.length === 0 ? (
                  <Card className="app-panel-quiet border-dashed shadow-none">
                    <CardContent className="px-4 py-4 text-sm text-muted-foreground">
                      まだこのブラウザは登録されていません。
                    </CardContent>
                  </Card>
                ) : (
                  subscriptions.map((subscription) => (
                    <Card
                      key={subscription.id}
                      className="app-panel-quiet border-transparent bg-white/72"
                    >
                      <CardContent className="space-y-3 px-4 py-4">
                        <div className="flex items-start justify-between gap-3">
                          <div className="min-w-0">
                            <div className="text-sm font-medium">
                              {shortenEndpoint(subscription.endpoint)}
                            </div>
                          </div>
                          <Badge>有効</Badge>
                        </div>
                        <Button
                          size="sm"
                          variant="destructive"
                          onClick={() => void handleSubscriptionDelete(subscription.id)}
                        >
                          <Trash2 />
                          削除
                        </Button>
                      </CardContent>
                    </Card>
                  ))
                )}
              </div>
            </CardContent>
          </Card>
        </div>
      </div>
    </div>
  );
}

export function NotificationSettingsPage() {
  const initialData = useLoaderData<NotificationPageData>();

  return (
    <NotificationEditor
      key={`${initialData.preferences.updated_at}:${initialData.subscriptions.length}`}
      initialData={initialData}
    />
  );
}
