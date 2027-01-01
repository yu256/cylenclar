import { formatOccurrenceKindLabel, type OccurrenceKind } from "../api/contracts-api";

export type OccurrenceDisplayGroup<T> = {
  id: string;
  kind: "single" | "billing_renewal";
  items: T[];
};

type GroupOptions<T> = {
  getId: (item: T) => string;
  getContractId: (item: T) => string | null | undefined;
  getOccurrenceKind: (item: T) => OccurrenceKind | null;
  getOccursAtKey: (item: T) => string;
};

export function buildOccurrenceDisplayGroups<T>(
  items: T[],
  options: GroupOptions<T>,
): OccurrenceDisplayGroup<T>[] {
  const groups: OccurrenceDisplayGroup<T>[] = [];
  const byDay = new Map<string, OccurrenceDisplayGroup<T>>();
  for (const item of items) {
    const contract = options.getContractId(item);
    const kind = options.getOccurrenceKind(item);
    const group: OccurrenceDisplayGroup<T> = {
      id: options.getId(item),
      kind: "single",
      items: [item],
    };
    if (contract && (kind === "renewal" || kind === "billing" || kind === "first_charge")) {
      const key = contract + "/" + options.getOccursAtKey(item);
      const pair = byDay.get(key);
      if (
        pair &&
        (options.getOccurrenceKind(pair.items[0]) === "renewal") !== (kind === "renewal")
      ) {
        pair.kind = "billing_renewal";
        if (kind === "renewal") pair.items.push(item);
        else pair.items.unshift(item);
        byDay.delete(key);
        continue;
      }
      byDay.set(key, group);
    }
    groups.push(group);
  }
  return groups;
}

export function formatOccurrenceDisplayGroupLabel<T>(
  group: OccurrenceDisplayGroup<T>,
  getOccurrenceKind: (item: T) => OccurrenceKind | null,
) {
  if (group.kind === "billing_renewal") {
    return "請求・更新";
  }

  const occurrenceKind = getOccurrenceKind(group.items[0]);
  return occurrenceKind ? formatOccurrenceKindLabel(occurrenceKind) : "";
}

export function resolveOccurrenceDisplayGroupLink<T>(
  group: OccurrenceDisplayGroup<T>,
  options: {
    getContractId: (item: T) => string | null | undefined;
    getDeepLink: (item: T) => string;
  },
) {
  const firstItem = group.items[0];
  if (group.kind !== "billing_renewal") {
    return options.getDeepLink(firstItem);
  }

  const contractId = options.getContractId(firstItem);
  return contractId ? `/contracts/${contractId}` : options.getDeepLink(firstItem);
}
