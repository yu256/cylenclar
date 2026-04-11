import { useDeferredValue, useState } from "react";
import { Link, useLoaderData } from "react-router";
import { Layers3, Search } from "lucide-react";

import { formatContractStateLabel, type ContractOverview } from "../api/contracts-api";
import {
  buildOccurrenceDisplayGroups,
  formatOccurrenceDisplayGroupActionState,
  formatOccurrenceDisplayGroupLabel,
} from "../model/occurrence-display";
import { formatAmount, formatLocalDateTime } from "@/shared/lib/datetime";
import { formatTimezoneLabel } from "@/shared/lib/timezone";
import { normalizeSearchText } from "@/shared/lib/utils";
import { Badge } from "@/shared/ui/badge";
import { Button } from "@/shared/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/shared/ui/card";

function nextRiskCount(contracts: ContractOverview[]) {
  return contracts.filter((contract) =>
    contract.occurrences.some(
      (occurrence) =>
        occurrence.action_state === "pending" &&
        (occurrence.occurrence_kind === "cancellation_deadline" ||
          occurrence.occurrence_kind === "free_trial_end"),
    ),
  ).length;
}

function stateBadgeVariant(state: ContractOverview["contract"]["state"]) {
  switch (state) {
    case "active":
      return "default" as const;
    case "trial":
      return "secondary" as const;
    case "cancellation_scheduled":
      return "destructive" as const;
    case "paused":
      return "outline" as const;
    case "cancelled":
      return "outline" as const;
  }
}

export function ContractListPage() {
  const contracts = useLoaderData<ContractOverview[]>();
  const [query, setQuery] = useState("");
  const deferredQuery = useDeferredValue(query);

  const filteredContracts = contracts.filter((item) => {
    const normalized = normalizeSearchText(deferredQuery);
    if (!normalized) {
      return true;
    }

    return [
      item.contract.title,
      item.contract.notes ?? "",
      formatContractStateLabel(item.contract.state),
    ]
      .join(" ")
      .normalize("NFKC")
      .toLowerCase()
      .includes(normalized);
  });

  const activeCount = contracts.filter((item) => item.contract.state === "active").length;
  const trialCount = contracts.filter((item) => item.contract.state === "trial").length;
  const riskCount = nextRiskCount(contracts);

  return (
    <div className="space-y-6">
      <Card className="app-panel">
        <CardHeader className="px-6 py-5">
          <div className="flex flex-col gap-4 lg:flex-row lg:items-center lg:justify-between">
            <div className="flex flex-wrap items-center gap-3">
              <CardTitle className="text-2xl">契約</CardTitle>
              <div className="flex flex-wrap gap-2">
                <Badge>利用中 {activeCount}</Badge>
                <Badge variant="secondary">無料期間 {trialCount}</Badge>
                {riskCount > 0 ? <Badge variant="destructive">要確認 {riskCount}</Badge> : null}
              </div>
            </div>
            <div className="flex items-center gap-3">
              <div className="relative">
                <Search className="pointer-events-none absolute left-4 top-1/2 size-4 -translate-y-1/2 text-muted-foreground" />
                <input
                  value={query}
                  onChange={(event) => setQuery(event.target.value)}
                  placeholder="サービス名やメモで検索"
                  className="h-10 w-full rounded-full border border-border/70 bg-white/82 pl-11 pr-4 text-sm outline-none lg:w-64"
                />
              </div>
              <Button size="sm" asChild>
                <Link to="/contracts/new" viewTransition>
                  <Layers3 />
                  追加
                </Link>
              </Button>
            </div>
          </div>
        </CardHeader>
      </Card>

      {filteredContracts.length === 0 ? (
        <Card className="app-panel">
          <CardContent className="px-6 py-6 text-sm text-muted-foreground">
            条件に合う契約はありません。
          </CardContent>
        </Card>
      ) : (
        <div className="grid gap-4 xl:grid-cols-2">
          {filteredContracts.map((item) => {
            const nextOccurrences = buildOccurrenceDisplayGroups(item.occurrences, {
              getId: (occurrence) => occurrence.id,
              getContractId: (occurrence) => occurrence.contract_id,
              getOccurrenceKind: (occurrence) => occurrence.occurrence_kind,
              getOccursAtKey: (occurrence) => occurrence.occurs_local_at,
            }).slice(0, 2);

            return (
              <Link key={item.contract.id} to={`/contracts/${item.contract.id}`} viewTransition>
                <Card className="app-panel h-full border-transparent bg-white/80 transition hover:translate-y-[-2px] hover:bg-white">
                  <CardHeader className="gap-4 px-6 py-5">
                    <div className="flex items-start justify-between gap-3">
                      <div className="space-y-2">
                        <CardTitle className="text-2xl">{item.contract.title}</CardTitle>
                        <div className="flex flex-wrap items-center gap-2">
                          <Badge variant={stateBadgeVariant(item.contract.state)}>
                            {formatContractStateLabel(item.contract.state)}
                          </Badge>
                          {formatAmount(
                            item.contract.pricing_schedule?.[0]?.amount ?? null,
                            item.contract.pricing_schedule?.[0]?.currency ?? null,
                          ) ? (
                            <Badge variant="outline">
                              {formatAmount(
                                item.contract.pricing_schedule?.[0]?.amount ?? null,
                                item.contract.pricing_schedule?.[0]?.currency ?? null,
                              )}
                            </Badge>
                          ) : null}
                        </div>
                      </div>
                      <Badge variant="outline">{formatTimezoneLabel(item.terms.timezone_id)}</Badge>
                    </div>
                    {item.contract.notes ? (
                      <CardDescription className="line-clamp-2 text-sm leading-6">
                        {item.contract.notes}
                      </CardDescription>
                    ) : null}
                  </CardHeader>
                  <CardContent className="space-y-3 px-6 pb-6">
                    <div className="rounded-[24px] border border-border/70 bg-background/72 px-4 py-4">
                      <div className="mb-3 text-xs font-medium text-muted-foreground">
                        今後の予定日
                      </div>
                      <div className="space-y-3">
                        {nextOccurrences.map((group) => {
                          const occurrence = group.items[0];

                          return (
                            <div key={group.id} className="flex items-start justify-between gap-3">
                              <div>
                                <div className="text-sm font-medium">
                                  {formatOccurrenceDisplayGroupLabel(
                                    group,
                                    (current) => current.occurrence_kind,
                                  )}
                                </div>
                                <div className="text-xs text-muted-foreground">
                                  {formatLocalDateTime(
                                    occurrence.occurs_local_at,
                                    occurrence.timezone_id,
                                  )}
                                </div>
                              </div>
                              <Badge variant="outline">
                                {formatOccurrenceDisplayGroupActionState(
                                  group,
                                  (current) => current.action_state,
                                )}
                              </Badge>
                            </div>
                          );
                        })}
                        {nextOccurrences.length === 0 ? (
                          <div className="text-sm text-muted-foreground">
                            保存すると今後の予定日が表示されます。
                          </div>
                        ) : null}
                      </div>
                    </div>
                  </CardContent>
                </Card>
              </Link>
            );
          })}
        </div>
      )}
    </div>
  );
}
