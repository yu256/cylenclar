import { useState } from "react";
import { Link, useLoaderData, useParams } from "react-router";
import { CheckCheck, Clock3, ReceiptText } from "lucide-react";

import {
  formatOccurrenceKindLabel,
  type ContractOccurrenceDetail,
  type OccurrenceActionState,
  updateOccurrenceActionState,
} from "../api/contracts-api";
import { formatAmount, formatLocalDateTime } from "@/shared/lib/datetime";
import { formatNotificationMinutesLabel } from "@/shared/lib/notification";
import { Alert, AlertDescription, AlertTitle } from "@/shared/ui/alert";
import { Badge } from "@/shared/ui/badge";
import { Button } from "@/shared/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/shared/ui/card";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/shared/ui/select";

function actionStateOptions(kind: ContractOccurrenceDetail["occurrence"]["occurrence_kind"]) {
  switch (kind) {
    case "billing":
    case "first_charge":
      return [
        { value: "pending", label: "未対応" },
        { value: "paid", label: "支払い済み" },
      ] satisfies Array<{ value: OccurrenceActionState; label: string }>;
    case "renewal":
      return [
        { value: "pending", label: "未対応" },
        { value: "renewed", label: "更新済み" },
      ] satisfies Array<{ value: OccurrenceActionState; label: string }>;
    case "cancellation_deadline":
    case "cancellation_scheduled":
    case "service_end":
      return [
        { value: "pending", label: "未対応" },
        { value: "cancellation_done", label: "解約完了" },
      ] satisfies Array<{ value: OccurrenceActionState; label: string }>;
    case "free_trial_end":
      return [
        { value: "pending", label: "未対応" },
        { value: "completed", label: "完了" },
      ] satisfies Array<{ value: OccurrenceActionState; label: string }>;
  }
}

function OccurrenceEditor({ initialDetail }: { initialDetail: ContractOccurrenceDetail }) {
  const params = useParams();
  const [detail, setDetail] = useState(initialDetail);
  const [actionState, setActionState] = useState(detail.occurrence.action_state);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function handleSave() {
    setError(null);
    setMessage(null);

    try {
      const nextDetail = await updateOccurrenceActionState(
        detail.contract.id,
        detail.occurrence.id,
        actionState,
      );
      setDetail(nextDetail);
      setActionState(nextDetail.occurrence.action_state);
      setMessage("対応状況を更新しました。");
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "対応状況を更新できませんでした。");
    }
  }

  const options = actionStateOptions(detail.occurrence.occurrence_kind);

  return (
    <div className="mx-auto max-w-4xl space-y-6">
      {error ? (
        <Alert
          variant="destructive"
          className="app-panel border-destructive/20 bg-destructive/5 px-5 py-4"
        >
          <AlertTitle>更新に失敗しました</AlertTitle>
          <AlertDescription>{error}</AlertDescription>
        </Alert>
      ) : null}
      {message ? (
        <Alert className="app-panel border-emerald-200 bg-emerald-50/80 px-5 py-4">
          <AlertTitle>保存しました</AlertTitle>
          <AlertDescription>{message}</AlertDescription>
        </Alert>
      ) : null}

      <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_20rem]">
        <Card className="app-panel">
          <CardHeader className="px-6 py-5">
            <CardTitle className="text-2xl">
              {detail.contract.title}:{" "}
              {formatOccurrenceKindLabel(detail.occurrence.occurrence_kind)}
            </CardTitle>
          </CardHeader>
          <CardContent className="grid gap-4 px-6 pb-6 md:grid-cols-2">
            <Card className="app-panel-quiet border-transparent bg-white/72">
              <CardContent className="space-y-2 px-5 py-5">
                <div className="flex items-center gap-3">
                  <Clock3 className="size-5 text-primary" />
                  <div className="text-sm font-semibold">日時</div>
                </div>
                <div className="text-sm text-muted-foreground">
                  {formatLocalDateTime(
                    detail.occurrence.occurs_local_at,
                    detail.occurrence.timezone_id,
                  )}
                </div>
              </CardContent>
            </Card>
            <Card className="app-panel-quiet border-transparent bg-white/72">
              <CardContent className="space-y-2 px-5 py-5">
                <div className="flex items-center gap-3">
                  <ReceiptText className="size-5 text-emerald-600" />
                  <div className="text-sm font-semibold">金額</div>
                </div>
                <div className="text-sm text-muted-foreground">
                  {formatAmount(
                    detail.occurrence.amount_snapshot,
                    detail.occurrence.currency_snapshot,
                  ) ?? "金額未設定"}
                </div>
              </CardContent>
            </Card>
            <div className="space-y-2">
              <div className="text-xs font-semibold uppercase tracking-[0.22em] text-muted-foreground">
                通知
              </div>
              <Badge variant="outline">
                {formatNotificationMinutesLabel(detail.occurrence.notification_minutes_before)}
              </Badge>
            </div>
            <div className="space-y-2">
              <div className="text-xs font-semibold uppercase tracking-[0.22em] text-muted-foreground">
                条件バージョン
              </div>
              <Badge variant="outline">{detail.occurrence.terms_version ?? "-"}</Badge>
            </div>
          </CardContent>
        </Card>

        <Card className="app-panel">
          <CardHeader className="px-6 py-5">
            <div className="flex items-center gap-3">
              <CheckCheck className="size-5 text-primary" />
              <CardTitle className="text-xl">対応状況</CardTitle>
            </div>
          </CardHeader>
          <CardContent className="space-y-4 px-6 pb-6">
            <Select
              value={actionState}
              onValueChange={(value) => setActionState(value as OccurrenceActionState)}
            >
              <SelectTrigger>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {options.map((option) => (
                  <SelectItem key={option.value} value={option.value}>
                    {option.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            <div className="flex gap-2">
              <Button
                onClick={() => void handleSave()}
                disabled={actionState === detail.occurrence.action_state}
              >
                状況を保存
              </Button>
              <Button asChild variant="outline">
                <Link to={`/contracts/${params.contractId}`} viewTransition>
                  契約に戻る
                </Link>
              </Button>
            </div>
          </CardContent>
        </Card>
      </div>
    </div>
  );
}

export function ContractOccurrencePage() {
  const detail = useLoaderData<ContractOccurrenceDetail>();
  return <OccurrenceEditor key={detail.occurrence.id} initialDetail={detail} />;
}
