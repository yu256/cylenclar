export {
  contractOccurrencePageLoader,
  contractPageLoader,
  formatContractStateLabel,
  formatOccurrenceActionStateLabel,
  formatOccurrenceKindLabel,
  contractsPageLoader,
  contractStateOptions,
  deleteContract,
  recurrenceUnitOptions,
  saveContract,
  type ContractOccurrence,
  type ContractOccurrenceDetail,
  type ContractOverview,
  type ContractPayload,
  type ContractState,
  type OccurrenceActionState,
  type OccurrenceKind,
  type RecurrenceRule,
  type RecurrenceUnit,
  updateOccurrenceActionState,
} from "./api/contracts-api";
export { ContractFormPage } from "./ui/ContractFormPage";
export { ContractListPage } from "./ui/ContractListPage";
export { ContractOccurrencePage } from "./ui/ContractOccurrencePage";
export {
  buildOccurrenceDisplayGroups,
  formatOccurrenceDisplayGroupActionState,
  formatOccurrenceDisplayGroupLabel,
  resolveOccurrenceDisplayGroupLink,
  type OccurrenceDisplayGroup,
} from "./model/occurrence-display";

export async function loadContractFormPage() {
  const { ContractFormPage } = await import("./ui/ContractFormPage");
  return { Component: ContractFormPage };
}

export async function loadContractListPage() {
  const { ContractListPage } = await import("./ui/ContractListPage");
  return { Component: ContractListPage };
}

export async function loadContractOccurrencePage() {
  const { ContractOccurrencePage } = await import("./ui/ContractOccurrencePage");
  return { Component: ContractOccurrencePage };
}
