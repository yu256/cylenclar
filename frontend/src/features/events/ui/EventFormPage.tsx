import { startTransition, useState } from "react";
import { Link, useLoaderData, useNavigate, useParams, useSearchParams } from "react-router";
import { CalendarClock, CheckCircle2, Clock4, Trash2 } from "lucide-react";

import {
  deleteEvent,
  eventKindOptions,
  formatEventActionStateLabel,
  formatEventKindLabel,
  formatNotificationMinutesLabel,
  isPresetValue,
  notificationMinutesPresets,
  saveEvent,
  type EventActionState,
  type EventRecord,
  updateEventActionState,
} from "../api/events-api";
import { createEventFormState, type EventFormState } from "../model/event-form";
import {
  formatIsoTimestamp,
  formatLocalDateTime,
  optionalApiLocalDateTime,
  toDateKey,
} from "@/shared/lib/datetime";
import { formatTimezoneLabel, listTimezones } from "@/shared/lib/timezone";
import { Alert, AlertDescription, AlertTitle } from "@/shared/ui/alert";
import { Badge } from "@/shared/ui/badge";
import { Button } from "@/shared/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/shared/ui/card";
import { Input } from "@/shared/ui/input";
import { Label } from "@/shared/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/shared/ui/select";
import { Switch } from "@/shared/ui/switch";
import { Textarea } from "@/shared/ui/textarea";

const timezoneOptions = listTimezones();

function minutesToSelectValue(minutes: number | null): string {
  return minutes == null ? "null" : String(minutes);
}

function selectValueToMinutes(value: string): number | null {
  return value === "null" ? null : Number(value);
}

function applyAllDayValue(value: string, enabled: boolean) {
  if (!value) {
    const today = new Date();
    return `${toDateKey(today)}T${enabled ? "00:00" : "09:00"}`;
  }

  const [datePart, timePart = "00:00"] = value.split("T");
  return `${datePart}T${enabled ? "00:00" : timePart}`;
}

function EventEditor({
  eventId,
  initialEvent,
  defaultDate,
}: {
  eventId: string | null;
  initialEvent: EventRecord | null;
  defaultDate: string | null;
}) {
  const navigate = useNavigate();
  const isCreateMode = !eventId;
  const [eventRecord, setEventRecord] = useState(initialEvent);
  const [formState, setFormState] = useState(() => createEventFormState(initialEvent, defaultDate));
  const [actionState, setActionState] = useState<EventActionState>(
    initialEvent?.action_state ?? "pending",
  );
  const [isAllDay, setIsAllDay] = useState(
    () => initialEvent?.local_at.endsWith("T00:00:00") ?? false,
  );
  const [isSaving, setIsSaving] = useState(false);
  const [isDeleting, setIsDeleting] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const previewLabel = formState.local_at
    ? formatLocalDateTime(
        optionalApiLocalDateTime(formState.local_at) ?? formState.local_at,
        formState.timezone_id,
      )
    : "日時を選択してください";

  async function handleSave() {
    setIsSaving(true);
    setError(null);
    setMessage(null);

    try {
      const localAt = optionalApiLocalDateTime(formState.local_at);
      if (!localAt) {
        throw new Error("日時を選択してください。");
      }

      const savedEvent = await saveEvent(eventId, {
        title: formState.title.trim(),
        description: formState.description.trim() || undefined,
        event_kind: formState.event_kind,
        local_at: localAt,
        timezone_id: formState.timezone_id,
        notification_minutes_before: selectValueToMinutes(formState.notification_minutes_before),
      });

      setEventRecord(savedEvent);
      setActionState(savedEvent.action_state);
      setMessage("予定を保存しました。");

      if (isCreateMode) {
        startTransition(() => {
          void navigate(`/events/${savedEvent.id}`, {
            replace: true,
            viewTransition: true,
          });
        });
      }
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "予定を保存できませんでした。");
    } finally {
      setIsSaving(false);
    }
  }

  async function handleDelete() {
    if (!eventId || !window.confirm("この予定を削除しますか？")) {
      return;
    }

    setIsDeleting(true);
    setError(null);
    setMessage(null);

    try {
      await deleteEvent(eventId);
      startTransition(() => {
        void navigate("/calendar", { viewTransition: true });
      });
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "予定を削除できませんでした。");
    } finally {
      setIsDeleting(false);
    }
  }

  async function handleActionStateSave() {
    if (!eventId) {
      return;
    }

    setError(null);
    setMessage(null);

    try {
      const updated = await updateEventActionState(eventId, actionState);
      setEventRecord(updated);
      setActionState(updated.action_state);
      setMessage("対応状況を更新しました。");
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "対応状況を更新できませんでした。");
    }
  }

  return (
    <div className="grid gap-6 xl:grid-cols-[minmax(0,1fr)_22rem]">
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

        <Card className="app-panel">
          <CardHeader className="px-6 py-5">
            <CardTitle className="text-2xl">{isCreateMode ? "予定を追加" : "予定を編集"}</CardTitle>
          </CardHeader>
          <CardContent className="grid gap-5 px-6 pb-6 md:grid-cols-2">
            <div className="space-y-2 md:col-span-2">
              <Label htmlFor="title">タイトル</Label>
              <Input
                id="title"
                value={formState.title}
                onChange={(event) =>
                  setFormState((current) => ({ ...current, title: event.target.value }))
                }
                placeholder="確定申告の期限"
              />
            </div>

            <div className="space-y-2">
              <Label>種類</Label>
              <Select
                value={formState.event_kind}
                onValueChange={(value) =>
                  setFormState((current) => ({
                    ...current,
                    event_kind: value as EventFormState["event_kind"],
                  }))
                }
              >
                <SelectTrigger>
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {eventKindOptions.map((option) => (
                    <SelectItem key={option.value} value={option.value}>
                      {option.label}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>

            <div className="space-y-2">
              <Label>通知タイミング</Label>
              <Select
                value={
                  isPresetValue(selectValueToMinutes(formState.notification_minutes_before))
                    ? formState.notification_minutes_before
                    : "custom"
                }
                onValueChange={(value) => {
                  if (value === "custom") {
                    setFormState((current) => ({
                      ...current,
                      notification_minutes_before: "15",
                    }));
                  } else {
                    setFormState((current) => ({
                      ...current,
                      notification_minutes_before: value,
                    }));
                  }
                }}
              >
                <SelectTrigger>
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {notificationMinutesPresets.map((option) => (
                    <SelectItem
                      key={String(option.value)}
                      value={minutesToSelectValue(option.value)}
                    >
                      {option.label}
                    </SelectItem>
                  ))}
                  <SelectItem value="custom">カスタム</SelectItem>
                </SelectContent>
              </Select>
              {!isPresetValue(selectValueToMinutes(formState.notification_minutes_before)) ? (
                <div className="flex items-center gap-2">
                  <Input
                    type="number"
                    min={1}
                    max={43200}
                    className="w-24"
                    value={formState.notification_minutes_before}
                    onChange={(event) =>
                      setFormState((current) => ({
                        ...current,
                        notification_minutes_before: event.target.value,
                      }))
                    }
                  />
                  <span className="text-sm text-muted-foreground">分前</span>
                </div>
              ) : null}
            </div>

            <div className="space-y-2">
              <Label htmlFor="local_at">日時</Label>
              <Input
                id="local_at"
                type="datetime-local"
                value={formState.local_at}
                onChange={(event) =>
                  setFormState((current) => ({ ...current, local_at: event.target.value }))
                }
              />
            </div>

            <div className="space-y-2">
              <Label>時間帯</Label>
              <Select
                value={formState.timezone_id}
                onValueChange={(value) =>
                  setFormState((current) => ({ ...current, timezone_id: value }))
                }
              >
                <SelectTrigger>
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {timezoneOptions.map((timezone) => (
                    <SelectItem key={timezone} value={timezone}>
                      {formatTimezoneLabel(timezone)}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>

            <div className="flex items-center justify-between rounded-[24px] border border-border/70 bg-background/70 px-4 py-4 md:col-span-2">
              <div className="space-y-1">
                <div className="text-sm font-medium">終日予定として扱う</div>
                <div className="text-xs leading-5 text-muted-foreground">
                  終日予定は選択した時間帯の `00:00:00` として保存します。
                </div>
              </div>
              <Switch
                checked={isAllDay}
                onCheckedChange={(checked) => {
                  setIsAllDay(checked);
                  setFormState((current) => ({
                    ...current,
                    local_at: applyAllDayValue(current.local_at, checked),
                  }));
                }}
              />
            </div>

            <div className="space-y-2 md:col-span-2">
              <Label htmlFor="description">メモ</Label>
              <Textarea
                id="description"
                rows={5}
                value={formState.description}
                onChange={(event) =>
                  setFormState((current) => ({
                    ...current,
                    description: event.target.value,
                  }))
                }
                placeholder="補足があれば入力"
              />
            </div>

            <div className="flex flex-wrap gap-3 md:col-span-2">
              <Button onClick={() => void handleSave()} disabled={isSaving}>
                {isSaving ? "保存中..." : "予定を保存"}
              </Button>
              <Button asChild variant="outline">
                <Link to="/calendar" viewTransition>
                  カレンダーに戻る
                </Link>
              </Button>
              {!isCreateMode ? (
                <Button
                  variant="destructive"
                  onClick={() => void handleDelete()}
                  disabled={isDeleting}
                >
                  <Trash2 />
                  {isDeleting ? "削除中..." : "予定を削除"}
                </Button>
              ) : null}
            </div>
          </CardContent>
        </Card>
      </div>

      <div className="space-y-6 xl:sticky xl:top-6 xl:h-fit">
        <Card className="app-panel">
          <CardHeader className="px-6 py-5">
            <div className="flex items-center gap-3">
              <CalendarClock className="size-5 text-primary" />
              <CardTitle className="text-xl">現在の入力内容</CardTitle>
            </div>
          </CardHeader>
          <CardContent className="space-y-4 px-6 pb-6">
            <div className="space-y-2">
              <div className="text-sm font-semibold">
                {formState.title || "タイトル未入力の予定"}
              </div>
              <div className="text-sm text-muted-foreground">{previewLabel}</div>
            </div>
            <div className="flex flex-wrap gap-2">
              <Badge>{formatEventKindLabel(formState.event_kind)}</Badge>
              <Badge variant="outline">
                {formatNotificationMinutesLabel(
                  selectValueToMinutes(formState.notification_minutes_before),
                )}
              </Badge>
            </div>
          </CardContent>
        </Card>

        {eventRecord ? (
          <Card className="app-panel">
            <CardHeader className="px-6 py-5">
              <div className="flex items-center gap-3">
                <CheckCircle2 className="size-5 text-emerald-600" />
                <CardTitle className="text-xl">対応状況</CardTitle>
              </div>
            </CardHeader>
            <CardContent className="space-y-4 px-6 pb-6">
              <Select
                value={actionState}
                onValueChange={(value) => setActionState(value as EventActionState)}
              >
                <SelectTrigger>
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="pending">未対応</SelectItem>
                  <SelectItem value="completed">完了</SelectItem>
                </SelectContent>
              </Select>
              <Button variant="outline" onClick={() => void handleActionStateSave()}>
                <Clock4 />
                状況を保存
              </Button>
              <Badge variant="outline">{formatEventActionStateLabel(actionState)}</Badge>
              <div className="text-xs text-muted-foreground">
                最終更新: {formatIsoTimestamp(eventRecord.updated_at)}
              </div>
            </CardContent>
          </Card>
        ) : null}
      </div>
    </div>
  );
}

export function EventFormPage() {
  const initialEvent = useLoaderData<EventRecord | null>();
  const params = useParams();
  const [searchParams] = useSearchParams();

  return (
    <EventEditor
      key={params.eventId ?? "new"}
      eventId={params.eventId ?? null}
      initialEvent={initialEvent}
      defaultDate={searchParams.get("date")}
    />
  );
}
