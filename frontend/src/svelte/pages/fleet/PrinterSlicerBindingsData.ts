import {
  api,
  type Printer,
  type PrinterStatus,
  type SlicerCatalogProfile,
  type UnifiedPreset,
} from '../../../api/client';
import { nameRefersToPrinterModel } from '../../../utils/slicerPrinterMatch';
export const selectClass = 'rounded border border-bambu-dark-tertiary bg-bambu-dark px-2 py-1 text-white';
export const inputClass = `${selectClass} w-24`;
export const DEFAULT_NOZZLE_MM = 0.4;
export function errorMessage(error: unknown, fallback: string) {
  return error instanceof Error ? error.message : fallback;
}
export function isP1S(printer: Printer) {
  return printer.provider === 'bambu' && /p1s/i.test(`${printer.model ?? ''} ${printer.name}`);
}
export function profileMatchesModel(profile: SlicerCatalogProfile, model: string) {
  const metadata = profile.compatibility_metadata;
  const metadataModel = metadata.model ?? metadata.printer_model;
  return [profile.display_name, metadataModel].some(
    (value) => typeof value === 'string' && nameRefersToPrinterModel(value, model),
  );
}
export function reportedNozzle(status: PrinterStatus | undefined): number | null {
  const diameter = Number(status?.nozzles?.[0]?.nozzle_diameter);
  return Number.isFinite(diameter) && diameter > 0 ? diameter : null;
}
export function presetNozzle(name: string): number | null {
  const match = /(\d+(?:\.\d+)?)\s*nozzle/i.exec(name);
  return match ? Number(match[1]) : null;
}
export function standardPresetFor(presets: UnifiedPreset[], model: string, nozzle: number) {
  const matches = presets.filter((preset) => nameRefersToPrinterModel(preset.name, model));
  return (
    matches.find((preset) => presetNozzle(preset.name) === nozzle) ??
    matches.find((preset) => presetNozzle(preset.name) === DEFAULT_NOZZLE_MM) ??
    matches[0]
  );
}
export class MixedStandardBatchError extends Error {
  constructor() {
    super('This batch includes other profiles. Review the full batch in Profiles.');
  }
}
export class RejectedStandardRevisionError extends Error {
  constructor(presetName: string) {
    super(`${presetName} was rejected in an earlier catalog review, so it cannot be added from here`);
  }
}
export async function importStandardPreset(presetName: string) {
  await api.syncStandardCatalog();
  const match = (
    await api.listSlicerCatalogProfiles({
      includeInactive: true,
      search: presetName,
    })
  ).find(
    (profile) =>
      profile.source === 'standard' &&
      profile.profile_type === 'printer' &&
      profile.display_name === presetName &&
      !profile.tombstoned,
  );
  if (!match) throw new Error(`${presetName} is not in the standard library`);
  const pendingBatches = (await api.listSlicerCatalogReviews(match.account_id)).filter(
    (batch) =>
      batch.status === 'pending' &&
      batch.revisions.some((revision) => revision.profile_id === match.profile_id),
  );
  if (pendingBatches.some((batch) => batch.revisions.some((revision) => revision.profile_id !== match.profile_id))) {
    throw new MixedStandardBatchError();
  }
  for (const batch of pendingBatches) {
    await api.reviewSlicerCatalogBatch(batch.id, true);
  }
  const revisions = await api.listSlicerCatalogProfileRevisions(match.profile_id);
  const approved = revisions
    .filter((revision) => revision.review_state === 'approved')
    .sort((a, b) => b.id - a.id)[0];
  if (!approved) {
    if (revisions.some((revision) => revision.review_state === 'rejected')) {
      throw new RejectedStandardRevisionError(presetName);
    }
    throw new Error(`${presetName} has no approved revision`);
  }
  await api.activateSlicerCatalogRevision(match.profile_id, approved.id);
}
