export {
  batchUpdateActionStates,
  pendingItemsPageLoader,
  type BatchActionStateInput,
  type BatchActionStateResult,
  type PendingItem,
  type PendingItemsDayRange,
  type PendingItemsPageData,
  type PendingItemsStatus,
} from "./api/pending-items-api";

export async function loadPendingItemsPage() {
  const { PendingItemsPage } = await import("./ui/PendingItemsPage");
  return { Component: PendingItemsPage };
}
