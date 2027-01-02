import { useState } from "react";
import { Link, useLoaderData } from "react-router";
import { Plus } from "lucide-react";
import type { contractsPageLoader } from "../api/contracts-api";
import { Forecast, useRefresh } from "./Forecast";
import { normalizeSearchText } from "@/shared/lib/utils";
import { Card } from "@/shared/ui/card";
import { Button } from "@/shared/ui/button";
import { Input } from "@/shared/ui/input";
export function ContractListPage() {
  const { items, issues, requestedAt } = useLoaderData<typeof contractsPageLoader>();
  const [query, setQuery] = useState("");
  const [unconfirmed, setUnconfirmed] = useState(false);
  useRefresh(requestedAt, items);
  const filtered = items.filter(
    (s) =>
      (!unconfirmed || s.next_charge.kind === "unconfirmed") &&
      normalizeSearchText(
        [
          s.title,
          s.notes ?? "",
          { active: "利用中", paused: "休止中", cancelled: "解約済み" }[s.state],
        ].join(" "),
      ).includes(normalizeSearchText(query)),
  );
  return (
    <div className="space-y-3">
      <Card className="app-panel gap-2 p-4">
        <div className="flex items-center justify-between">
          <h1 className="text-2xl font-semibold">
            契約 <span className="text-sm text-muted-foreground">{items.length}件</span>
          </h1>
          <Button asChild>
            <Link to="/contracts/new">
              <Plus />
              契約を登録
            </Link>
          </Button>
        </div>
        <Input
          aria-label="契約を検索"
          value={query}
          placeholder="サービス名やメモで検索"
          onChange={(e) => setQuery(e.target.value)}
        />
        <label className="text-sm">
          <input
            type="checkbox"
            checked={unconfirmed}
            onChange={(e) => setUnconfirmed(e.target.checked)}
          />{" "}
          請求未確認のみ
        </label>
      </Card>
      {issues.length > 0 && (
        <p role="alert">契約を{issues.length}件読み込めません。表示額は読み込めた分です。</p>
      )}
      <div className="grid gap-2 lg:grid-cols-2">
        {filtered.map((s) => (
          <Link key={s.id} to={"/contracts/" + s.id} className="min-w-0 rounded-3xl">
            <Card className="app-panel h-full gap-1 p-4 transition-colors hover:border-primary">
              <h2 className="text-base font-semibold break-words">{s.title}</h2>
              <Forecast s={s} />
            </Card>
          </Link>
        ))}
      </div>
      {filtered.length === 0 && !issues.length && (
        <p>
          {query || unconfirmed ? "一致する契約はありません。" : "サービス名だけでも登録できます。"}
        </p>
      )}
    </div>
  );
}
