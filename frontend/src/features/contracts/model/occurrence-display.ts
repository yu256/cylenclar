import {
  formatOccurrenceActionStateLabel,
  formatOccurrenceKindLabel,
  type OccurrenceActionState,
  type OccurrenceKind,
} from "../api/contracts-api";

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

function isBillingOrRenewal(
  occurrenceKind: OccurrenceKind | null,
): occurrenceKind is "billing" | "renewal" {
  return occurrenceKind === "billing" || occurrenceKind === "renewal";
}

function canMergeBillingAndRenewal<T>(current: T, next: T, options: GroupOptions<T>) {
  const currentContractId = options.getContractId(current);
  const nextContractId = options.getContractId(next);
  const currentKind = options.getOccurrenceKind(current);
  const nextKind = options.getOccurrenceKind(next);

  return (
    currentContractId &&
    currentContractId === nextContractId &&
    options.getOccursAtKey(current) === options.getOccursAtKey(next) &&
    isBillingOrRenewal(currentKind) &&
    isBillingOrRenewal(nextKind) &&
    currentKind !== nextKind
  );
}

export function buildOccurrenceDisplayGroups<T>(
  items: T[],
  options: GroupOptions<T>,
): Array<OccurrenceDisplayGroup<T>> {
  const groups: Array<OccurrenceDisplayGroup<T>> = [];
  let index = 0;

  while (index < items.length) {
    const current = items[index];
    const next = items[index + 1];

    if (next && canMergeBillingAndRenewal(current, next, options)) {
      groups.push({
        id: `${options.getId(current)}:${options.getId(next)}`,
        kind: "billing_renewal",
        items: [current, next],
      });
      index += 2;
      continue;
    }

    groups.push({
      id: options.getId(current),
      kind: "single",
      items: [current],
    });
    index += 1;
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

export function formatOccurrenceDisplayGroupActionState<T>(
  group: OccurrenceDisplayGroup<T>,
  getActionState: (item: T) => OccurrenceActionState,
) {
  if (group.kind === "single") {
    return formatOccurrenceActionStateLabel(getActionState(group.items[0]));
  }

  const actionStates = new Set(group.items.map(getActionState));
  if (actionStates.size === 1) {
    return formatOccurrenceActionStateLabel(getActionState(group.items[0]));
  }

  return actionStates.has("pending") ? "一部対応" : "支払い・更新済み";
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
