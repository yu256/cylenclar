export {
  contractOccurrencePageLoader,
  contractPageLoader,
  contractsPageLoader,
  money,
  type OccurrenceKind,
  type Charge,
  type Collection,
} from "./api/contracts-api";
export {
  buildOccurrenceDisplayGroups,
  formatOccurrenceDisplayGroupLabel,
  formatOccurrenceTime,
  resolveOccurrenceDisplayGroupLink,
} from "./model/occurrence-display";
export async function loadContractFormPage() {
  const { ContractFormPage } = await import("./ui/ContractFormPage");
  return { Component: ContractFormPage };
}
export async function loadContractListPage() {
  const { ContractListPage } = await import("./ui/ContractListPage");
  return { Component: ContractListPage };
}
