import type { AppError, PlanSyncReport, ProviderConnection } from "./ipc";

export type PlanRefreshOutcome = {
  connection: ProviderConnection;
} & ({ report: PlanSyncReport; error?: never } | { error: AppError; report?: never });

/** The toast for a finished plan sync. It counts every workout the window now
 * holds, so a repeat sync that changes nothing still says what is there. */
export function planSyncSummary(providerName: string, report: PlanSyncReport): { level: "info" | "warn"; message: string } {
  if (report.issues.length) {
    return { level: "warn", message: `${providerName} synced with ${report.issues.length} workout issue(s)` };
  }
  const workouts = report.inserted + report.updated + report.unchanged;
  const counted = `${workouts} workout${workouts === 1 ? "" : "s"}`;
  const changes = [
    [report.inserted, "new"], [report.updated, "updated"], [report.removed, "removed"],
  ].filter(([count]) => count).map(([count, label]) => `${count} ${label}`);
  return { level: "info", message: changes.length
    ? `${providerName} synced ${counted}: ${changes.join(", ")}`
    : `${providerName} is up to date: ${counted}` };
}

/** Refresh each selected plan source independently. A failed or unauthenticated
 * source cannot suppress another source's refresh or invalidate cached plans. */
export async function refreshPlanConnections(
  connections: ProviderConnection[],
  refresh: (connectionId: string) => Promise<PlanSyncReport>,
): Promise<PlanRefreshOutcome[]> {
  const outcomes: PlanRefreshOutcome[] = [];
  for (const connection of connections) {
    if (!connection.provider.capabilities.includes("planning") || !connection.connection_id) continue;
    if (connection.state !== "connected") {
      outcomes.push({ connection, error: connection.error ?? {
        code: "provider_authentication", message: "Sign in again in Settings → Connections to sync plans.",
      } });
      continue;
    }
    try { outcomes.push({ connection, report: await refresh(connection.connection_id) }); }
    catch (failure) {
      const error = failure as AppError;
      outcomes.push({ connection, error: { code: error.code ?? "provider_sync", message: error.message ?? String(failure) } });
    }
  }
  return outcomes;
}
