import { startTransition, useState } from "react";
import { Link, useLoaderData, useNavigate, useParams, useSearchParams } from "react-router";
import { Layers3, RefreshCcw, Trash2, X } from "lucide-react";

import {
  billingAnchorOptions,
  billingCadenceOptions,
  contractStateOptions,
  recurrenceUnitOptions,
  deleteContract,
  formatContractStateLabel,
  formatOccurrenceActionStateLabel,
  formatOccurrenceKindLabel,
  saveContract,
  type ContractBillingAnchorKind,
  type ContractOverview,
  type ContractState,
  type RecurrenceUnit,
} from "../api/contracts-api";
import { buildContractPayload, createContractFormState } from "../model/contract-form";
import type {
  AutomationMode,
  BillingCadenceValue,
  CancellationDeadlineMode,
} from "../model/contract-form";
import { formatAmount, formatLocalDateTime } from "@/shared/lib/datetime";
import { detectUserTimezone, formatTimezoneLabel, listTimezones } from "@/shared/lib/timezone";
import { Alert, AlertDescription, AlertTitle } from "@/shared/ui/alert";
import { Badge } from "@/shared/ui/badge";
import { Button } from "@/shared/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/shared/ui/card";
import { CurrencyCombobox } from "@/shared/ui/currency-combobox";
import { Input } from "@/shared/ui/input";
import { Label } from "@/shared/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/shared/ui/select";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/shared/ui/tabs";
import { Textarea } from "@/shared/ui/textarea";

const timezoneOptions = listTimezones();

function hasValidBillingCycleCount(value: string) {
  const count = Number.parseInt(value, 10);
  return Number.isInteger(count) && count > 0;
}

function ContractEditor({
  contractId,
  initialOverview,
  defaultDate,
}: {
  contractId: string | null;
  initialOverview: ContractOverview | null;
  defaultDate: string | null;
}) {
  const navigate = useNavigate();
  const isCreateMode = !contractId;
  const [overview, setOverview] = useState(initialOverview);
  const [formState, setFormState] = useState(() =>
    createContractFormState(initialOverview, detectUserTimezone(), defaultDate),
  );
  const [isSaving, setIsSaving] = useState(false);
  const [isDeleting, setIsDeleting] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function handleSave() {
    setIsSaving(true);
    setError(null);
    setMessage(null);

    try {
      const saved = await saveContract(contractId, buildContractPayload(formState));
      setOverview(saved);
      setMessage("契約を保存しました。");

      if (isCreateMode) {
        startTransition(() => {
          void navigate(`/contracts/${saved.contract.id}`, {
            replace: true,
            viewTransition: true,
          });
        });
      }
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "契約を保存できませんでした。");
    } finally {
      setIsSaving(false);
    }
  }

  async function handleDelete() {
    if (!contractId || !window.confirm("この契約を削除しますか？")) {
      return;
    }

    setIsDeleting(true);
    setError(null);
    setMessage(null);

    try {
      await deleteContract(contractId);
      startTransition(() => {
        void navigate("/contracts", { viewTransition: true });
      });
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "契約を削除できませんでした。");
    } finally {
      setIsDeleting(false);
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
            <CardTitle className="text-2xl">{isCreateMode ? "契約を追加" : "契約を編集"}</CardTitle>
          </CardHeader>
          <CardContent className="px-6 pb-6">
            <Tabs defaultValue="overview">
              <TabsList>
                <TabsTrigger value="overview">基本情報</TabsTrigger>
                <TabsTrigger value="lifecycle">日付</TabsTrigger>
                <TabsTrigger value="automation">繰り返し</TabsTrigger>
              </TabsList>

              <TabsContent value="overview" className="grid gap-5 pt-4 md:grid-cols-2">
                <div className="space-y-2 md:col-span-2">
                  <Label htmlFor="title">サービス名</Label>
                  <Input
                    id="title"
                    value={formState.title}
                    onChange={(event) =>
                      setFormState((current) => ({ ...current, title: event.target.value }))
                    }
                    placeholder="動画配信サービス"
                  />
                </div>
                <div className="space-y-2">
                  <Label>状態</Label>
                  <Select
                    value={formState.state}
                    onValueChange={(value) =>
                      setFormState((current) => ({
                        ...current,
                        state: value as ContractState,
                      }))
                    }
                  >
                    <SelectTrigger>
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      {contractStateOptions.map((option) => (
                        <SelectItem key={option.value} value={option.value}>
                          {option.label}
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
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
                <div className="space-y-3 md:col-span-2">
                  <Label>料金フェーズ</Label>
                  {formState.pricing_phases.map((phase, index) => {
                    const cyclesInvalid =
                      phase.duration_type === "limited" && !hasValidBillingCycleCount(phase.cycles);

                    return (
                      <div key={index} className="flex items-end gap-2">
                        <div className="w-28 space-y-1">
                          <Label className="text-xs">金額</Label>
                          <Input
                            inputMode="decimal"
                            value={phase.amount}
                            onChange={(event) =>
                              setFormState((current) => {
                                const phases = [...current.pricing_phases];
                                phases[index] = { ...phases[index], amount: event.target.value };
                                return { ...current, pricing_phases: phases };
                              })
                            }
                            placeholder="1200"
                          />
                        </div>
                        <div className="w-24 space-y-1">
                          <Label className="text-xs">通貨</Label>
                          <CurrencyCombobox
                            value={phase.currency}
                            onValueChange={(val) =>
                              setFormState((current) => {
                                const phases = [...current.pricing_phases];
                                phases[index] = { ...phases[index], currency: val };
                                return { ...current, pricing_phases: phases };
                              })
                            }
                          />
                        </div>
                        <div className="w-28 space-y-1">
                          <Label className="text-xs">期間</Label>
                          <Select
                            value={phase.duration_type}
                            onValueChange={(val: "limited" | "ongoing") =>
                              setFormState((current) => {
                                const phases = [...current.pricing_phases];
                                phases[index] = { ...phases[index], duration_type: val };
                                return { ...current, pricing_phases: phases };
                              })
                            }
                          >
                            <SelectTrigger>
                              <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                              <SelectItem value="limited">限定</SelectItem>
                              <SelectItem value="ongoing">以降ずっと</SelectItem>
                            </SelectContent>
                          </Select>
                        </div>
                        {phase.duration_type === "limited" && (
                          <div className="w-24 space-y-1">
                            <Label className="text-xs">回数</Label>
                            <Input
                              type="number"
                              inputMode="numeric"
                              min={1}
                              step={1}
                              value={phase.cycles}
                              aria-invalid={cyclesInvalid}
                              onChange={(event) =>
                                setFormState((current) => {
                                  const phases = [...current.pricing_phases];
                                  phases[index] = { ...phases[index], cycles: event.target.value };
                                  return { ...current, pricing_phases: phases };
                                })
                              }
                            />
                            <p
                              className={
                                cyclesInvalid
                                  ? "text-[11px] text-destructive"
                                  : "text-[11px] text-muted-foreground"
                              }
                            >
                              1以上の整数
                            </p>
                          </div>
                        )}
                        {formState.pricing_phases.length > 1 && (
                          <Button
                            type="button"
                            variant="ghost"
                            size="icon"
                            onClick={() =>
                              setFormState((current) => ({
                                ...current,
                                pricing_phases: current.pricing_phases.filter(
                                  (_, i) => i !== index,
                                ),
                              }))
                            }
                          >
                            <X className="size-4" />
                          </Button>
                        )}
                      </div>
                    );
                  })}
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    onClick={() =>
                      setFormState((current) => ({
                        ...current,
                        pricing_phases: [
                          ...current.pricing_phases,
                          { amount: "", currency: "JPY", duration_type: "ongoing", cycles: "" },
                        ],
                      }))
                    }
                  >
                    フェーズを追加
                  </Button>
                </div>
                <div className="space-y-2 md:col-span-2">
                  <Label htmlFor="notes">メモ</Label>
                  <Textarea
                    id="notes"
                    rows={5}
                    value={formState.notes}
                    onChange={(event) =>
                      setFormState((current) => ({ ...current, notes: event.target.value }))
                    }
                    placeholder="契約内容や解約条件のメモ"
                  />
                </div>
              </TabsContent>

              <TabsContent value="lifecycle" className="grid gap-5 pt-4 md:grid-cols-2">
                <div className="space-y-2">
                  <Label htmlFor="service_start_at">利用開始日</Label>
                  <Input
                    id="service_start_at"
                    type="date"
                    value={formState.service_start_at}
                    onChange={(event) =>
                      setFormState((current) => ({
                        ...current,
                        service_start_at: event.target.value,
                      }))
                    }
                  />
                </div>
                <div className="space-y-2">
                  <Label htmlFor="free_trial_end_at">無料期間の終了日</Label>
                  <div className="flex gap-2">
                    <Input
                      id="free_trial_end_at"
                      type="date"
                      value={formState.free_trial_end_at}
                      onChange={(event) =>
                        setFormState((current) => {
                          const next = { ...current, free_trial_end_at: event.target.value };
                          if (
                            !current.free_trial_end_at &&
                            event.target.value &&
                            current.cancellation_deadline_mode === "absolute" &&
                            !current.cancellation_deadline_at
                          ) {
                            next.cancellation_deadline_mode = "trial_end";
                            next.cancellation_deadline_hours_before = "6";
                          }
                          return next;
                        })
                      }
                    />
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon"
                      disabled={!formState.free_trial_end_at}
                      onClick={() =>
                        setFormState((current) => ({ ...current, free_trial_end_at: "" }))
                      }
                    >
                      <X className="h-4 w-4" />
                    </Button>
                  </div>
                </div>
                <div className="space-y-2">
                  <Label htmlFor="first_charge_at">初回請求日</Label>
                  <div className="flex gap-2">
                    <Input
                      id="first_charge_at"
                      type="date"
                      value={formState.first_charge_at}
                      onChange={(event) =>
                        setFormState((current) => ({
                          ...current,
                          first_charge_at: event.target.value,
                        }))
                      }
                    />
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon"
                      disabled={!formState.first_charge_at}
                      onClick={() =>
                        setFormState((current) => ({ ...current, first_charge_at: "" }))
                      }
                    >
                      <X className="h-4 w-4" />
                    </Button>
                  </div>
                </div>
                <div className="space-y-2 md:col-span-2">
                  <Label>解約期限</Label>
                  <div className="grid gap-3 md:grid-cols-2">
                    <Select
                      value={formState.cancellation_deadline_mode}
                      onValueChange={(value) =>
                        setFormState((current) => ({
                          ...current,
                          cancellation_deadline_mode: value as CancellationDeadlineMode,
                        }))
                      }
                    >
                      <SelectTrigger>
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent>
                        <SelectItem value="absolute">日時を指定</SelectItem>
                        <SelectItem value="trial_end">無料期間終了前</SelectItem>
                        <SelectItem value="renewal">更新日からのオフセット</SelectItem>
                      </SelectContent>
                    </Select>
                    {formState.cancellation_deadline_mode === "absolute" ? (
                      <div className="flex gap-2">
                        <Input
                          id="cancellation_deadline_at"
                          type="datetime-local"
                          value={formState.cancellation_deadline_at}
                          onChange={(event) =>
                            setFormState((current) => ({
                              ...current,
                              cancellation_deadline_at: event.target.value,
                            }))
                          }
                        />
                        <Button
                          type="button"
                          variant="ghost"
                          size="icon"
                          disabled={!formState.cancellation_deadline_at}
                          onClick={() =>
                            setFormState((current) => ({
                              ...current,
                              cancellation_deadline_at: "",
                            }))
                          }
                        >
                          <X className="h-4 w-4" />
                        </Button>
                      </div>
                    ) : formState.cancellation_deadline_mode === "trial_end" ? (
                      <div className="flex items-center gap-2">
                        <span className="shrink-0 text-sm text-muted-foreground">
                          無料期間終了の
                        </span>
                        <Input
                          id="cancellation_deadline_hours_before"
                          type="number"
                          min="0"
                          placeholder="6"
                          className="w-24"
                          value={formState.cancellation_deadline_hours_before}
                          onChange={(event) =>
                            setFormState((current) => ({
                              ...current,
                              cancellation_deadline_hours_before: event.target.value,
                            }))
                          }
                        />
                        <span className="shrink-0 text-sm text-muted-foreground">時間前</span>
                      </div>
                    ) : (
                      <div className="space-y-2">
                        <div className="flex items-center gap-2">
                          <span className="shrink-0 text-sm text-muted-foreground">更新日の</span>
                          <Input
                            id="cancellation_deadline_hours_before"
                            type="number"
                            min="0"
                            placeholder="24"
                            className="w-24"
                            value={formState.cancellation_deadline_hours_before}
                            onChange={(event) =>
                              setFormState((current) => ({
                                ...current,
                                cancellation_deadline_hours_before: event.target.value,
                              }))
                            }
                          />
                          <span className="shrink-0 text-sm text-muted-foreground">時間前</span>
                        </div>
                        <div className="flex items-center gap-2">
                          <span className="shrink-0 text-sm text-muted-foreground">対象月</span>
                          <Select
                            value={
                              formState.cancellation_deadline_target_month != null
                                ? String(formState.cancellation_deadline_target_month)
                                : "all"
                            }
                            onValueChange={(value) =>
                              setFormState((current) => ({
                                ...current,
                                cancellation_deadline_target_month:
                                  value === "all" ? null : Number(value),
                              }))
                            }
                          >
                            <SelectTrigger className="w-32">
                              <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                              <SelectItem value="all">毎回</SelectItem>
                              <SelectItem value="1">1月</SelectItem>
                              <SelectItem value="2">2月</SelectItem>
                              <SelectItem value="3">3月</SelectItem>
                              <SelectItem value="4">4月</SelectItem>
                              <SelectItem value="5">5月</SelectItem>
                              <SelectItem value="6">6月</SelectItem>
                              <SelectItem value="7">7月</SelectItem>
                              <SelectItem value="8">8月</SelectItem>
                              <SelectItem value="9">9月</SelectItem>
                              <SelectItem value="10">10月</SelectItem>
                              <SelectItem value="11">11月</SelectItem>
                              <SelectItem value="12">12月</SelectItem>
                            </SelectContent>
                          </Select>
                        </div>
                      </div>
                    )}
                  </div>
                </div>
                <div className="space-y-2">
                  <Label htmlFor="cancellation_scheduled_at">解約予定日</Label>
                  <div className="flex gap-2">
                    <Input
                      id="cancellation_scheduled_at"
                      type="date"
                      value={formState.cancellation_scheduled_at}
                      onChange={(event) =>
                        setFormState((current) => ({
                          ...current,
                          cancellation_scheduled_at: event.target.value,
                        }))
                      }
                    />
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon"
                      disabled={!formState.cancellation_scheduled_at}
                      onClick={() =>
                        setFormState((current) => ({
                          ...current,
                          cancellation_scheduled_at: "",
                        }))
                      }
                    >
                      <X className="h-4 w-4" />
                    </Button>
                  </div>
                </div>
                <div className="space-y-2">
                  <Label htmlFor="service_end_at">利用終了日</Label>
                  <div className="flex gap-2">
                    <Input
                      id="service_end_at"
                      type="date"
                      value={formState.service_end_at}
                      onChange={(event) =>
                        setFormState((current) => ({
                          ...current,
                          service_end_at: event.target.value,
                        }))
                      }
                    />
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon"
                      disabled={!formState.service_end_at}
                      onClick={() =>
                        setFormState((current) => ({ ...current, service_end_at: "" }))
                      }
                    >
                      <X className="h-4 w-4" />
                    </Button>
                  </div>
                </div>
              </TabsContent>

              <TabsContent value="automation" className="grid gap-5 pt-4 md:grid-cols-2">
                <div className="space-y-4 rounded-[24px] border border-border/70 bg-background/70 p-4 md:col-span-2">
                  <div className="text-sm font-semibold">スケジュール設定</div>
                  <div className="grid gap-4 md:grid-cols-3">
                    <div className="space-y-2">
                      <Label>入力モード</Label>
                      <Select
                        value={formState.automation_mode}
                        onValueChange={(value) =>
                          setFormState((current) => ({
                            ...current,
                            automation_mode: value as AutomationMode,
                          }))
                        }
                      >
                        <SelectTrigger>
                          <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                          <SelectItem value="auto">自動計算</SelectItem>
                          <SelectItem value="manual">手動設定</SelectItem>
                        </SelectContent>
                      </Select>
                    </div>

                    {formState.automation_mode === "auto" ? (
                      <>
                        <div className="space-y-2">
                          <Label>課金周期</Label>
                          <Select
                            value={formState.billing_cadence}
                            onValueChange={(value) =>
                              setFormState((current) => ({
                                ...current,
                                billing_cadence: value as BillingCadenceValue,
                              }))
                            }
                          >
                            <SelectTrigger>
                              <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                              {billingCadenceOptions.map((option) => (
                                <SelectItem key={option.value} value={option.value}>
                                  {option.label}
                                </SelectItem>
                              ))}
                            </SelectContent>
                          </Select>
                        </div>

                        <div className="space-y-2">
                          <Label>請求日の基準</Label>
                          <Select
                            value={
                              formState.billing_cadence === "yearly"
                                ? "charge_day"
                                : formState.billing_anchor_kind
                            }
                            onValueChange={(value) =>
                              setFormState((current) => ({
                                ...current,
                                billing_anchor_kind: value as ContractBillingAnchorKind,
                              }))
                            }
                            disabled={formState.billing_cadence !== "monthly"}
                          >
                            <SelectTrigger>
                              <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                              {billingAnchorOptions.map((option) => (
                                <SelectItem
                                  key={option.value}
                                  value={option.value}
                                  disabled={
                                    formState.billing_cadence !== "monthly" &&
                                    option.value !== "charge_day"
                                  }
                                >
                                  {option.label}
                                </SelectItem>
                              ))}
                            </SelectContent>
                          </Select>
                        </div>
                      </>
                    ) : null}
                  </div>
                </div>

                {formState.automation_mode === "manual" ? (
                  <>
                    <div className="space-y-3 rounded-[24px] border border-border/70 bg-background/70 p-4">
                      <div className="text-sm font-semibold">請求の繰り返し</div>
                      <div className="grid grid-cols-[8rem_1fr] gap-3">
                        <Input
                          value={formState.billing_every}
                          onChange={(event) =>
                            setFormState((current) => ({
                              ...current,
                              billing_every: event.target.value,
                            }))
                          }
                          placeholder="1"
                        />
                        <Select
                          value={formState.billing_unit}
                          onValueChange={(value) =>
                            setFormState((current) => ({
                              ...current,
                              billing_unit: value as RecurrenceUnit,
                            }))
                          }
                        >
                          <SelectTrigger>
                            <SelectValue />
                          </SelectTrigger>
                          <SelectContent>
                            {recurrenceUnitOptions.map((option) => (
                              <SelectItem key={option.value} value={option.value}>
                                {option.label}
                              </SelectItem>
                            ))}
                          </SelectContent>
                        </Select>
                      </div>
                    </div>

                    <div className="space-y-3 rounded-[24px] border border-border/70 bg-background/70 p-4">
                      <div className="text-sm font-semibold">更新の繰り返し</div>
                      <div className="grid grid-cols-[8rem_1fr] gap-3">
                        <Input
                          value={formState.renewal_every}
                          onChange={(event) =>
                            setFormState((current) => ({
                              ...current,
                              renewal_every: event.target.value,
                            }))
                          }
                          placeholder="12"
                        />
                        <Select
                          value={formState.renewal_unit}
                          onValueChange={(value) =>
                            setFormState((current) => ({
                              ...current,
                              renewal_unit: value as RecurrenceUnit,
                            }))
                          }
                        >
                          <SelectTrigger>
                            <SelectValue />
                          </SelectTrigger>
                          <SelectContent>
                            {recurrenceUnitOptions.map((option) => (
                              <SelectItem key={option.value} value={option.value}>
                                {option.label}
                              </SelectItem>
                            ))}
                          </SelectContent>
                        </Select>
                      </div>
                    </div>
                  </>
                ) : null}
              </TabsContent>
            </Tabs>

            <div className="mt-6 flex flex-wrap gap-3">
              <Button onClick={() => void handleSave()} disabled={isSaving}>
                {isSaving ? "保存中..." : "契約を保存"}
              </Button>
              <Button asChild variant="outline">
                <Link to="/contracts" viewTransition>
                  契約一覧に戻る
                </Link>
              </Button>
              {!isCreateMode ? (
                <Button
                  variant="destructive"
                  onClick={() => void handleDelete()}
                  disabled={isDeleting}
                >
                  <Trash2 />
                  {isDeleting ? "削除中..." : "契約を削除"}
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
              <Layers3 className="size-5 text-primary" />
              <CardTitle className="text-xl">現在の入力内容</CardTitle>
            </div>
          </CardHeader>
          <CardContent className="space-y-4 px-6 pb-6">
            <div className="space-y-1">
              <div className="text-sm font-semibold">
                {formState.title || "タイトル未入力の契約"}
              </div>
              <div className="text-sm text-muted-foreground">
                {formatAmount(
                  formState.pricing_phases[0]?.amount || null,
                  formState.pricing_phases[0]?.currency || null,
                ) ?? "金額未設定"}
              </div>
            </div>
            <div className="flex flex-wrap gap-2">
              <Badge>{formatContractStateLabel(formState.state)}</Badge>
              <Badge variant="outline">{formatTimezoneLabel(formState.timezone_id)}</Badge>
            </div>
          </CardContent>
        </Card>

        <Card className="app-panel">
          <CardHeader className="px-6 py-5">
            <div className="flex items-center gap-3">
              <RefreshCcw className="size-5 text-emerald-600" />
              <CardTitle className="text-xl">今後の予定日</CardTitle>
            </div>
          </CardHeader>
          <CardContent className="space-y-3 px-6 pb-6">
            {overview?.occurrences.length ? (
              overview.occurrences.slice(0, 6).map((occurrence) => (
                <Link
                  key={occurrence.id}
                  to={`/contracts/${overview.contract.id}/occurrences/${occurrence.id}`}
                  viewTransition
                >
                  <Card className="app-panel-quiet border-transparent bg-white/72 transition hover:bg-white">
                    <CardContent className="space-y-2 px-4 py-4">
                      <div className="flex items-center justify-between gap-3">
                        <div className="text-sm font-medium">
                          {formatOccurrenceKindLabel(occurrence.occurrence_kind)}
                        </div>
                        <Badge variant="outline">
                          {formatOccurrenceActionStateLabel(occurrence.action_state)}
                        </Badge>
                      </div>
                      <div className="text-xs text-muted-foreground">
                        {formatLocalDateTime(occurrence.occurs_local_at, occurrence.timezone_id)}
                      </div>
                    </CardContent>
                  </Card>
                </Link>
              ))
            ) : (
              <Card className="app-panel-quiet border-dashed shadow-none">
                <CardContent className="px-4 py-4 text-sm text-muted-foreground">
                  保存すると今後の予定日が自動で作成されます。
                </CardContent>
              </Card>
            )}
          </CardContent>
        </Card>
      </div>
    </div>
  );
}

export function ContractFormPage() {
  const initialOverview = useLoaderData<ContractOverview | null>();
  const params = useParams();
  const [searchParams] = useSearchParams();

  return (
    <ContractEditor
      key={params.contractId ?? "new"}
      contractId={params.contractId ?? null}
      initialOverview={initialOverview}
      defaultDate={searchParams.get("date")}
    />
  );
}
