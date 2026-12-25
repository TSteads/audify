/** Tabs that limit a list to one music service. */
import { api } from "../lib/api";
import { SERVICES } from "../state/imports";
import { useQuery } from "../state/library";
import { getSettings, updateSettings, useSetting } from "../state/settings";

type Counts = Record<string, number>;

/** The user's own music, as opposed to that of a service. */
export const OWN = "files";
const ORDER = [...Object.keys(SERVICES), OWN];

export function serviceLabel(service: string, own = "My files"): string {
  if (service === OWN) return own;
  return service === "web" ? "Websites" : (SERVICES[service] ?? service);
}

/** What the user picked in a place, as long as there is anything of it. */
export function usePicked(place: string, available: Counts | undefined): string | null {
  const picked = useSetting("serviceTabs")[place];
  if (!picked || (available && !available[picked])) return null;
  return picked;
}

/** What the user picked for lists of songs, and the tabs to pick with. */
export function useSongService(place: string | undefined) {
  const { data } = useQuery("stats", api.stats, ["tracks"]);
  const service = usePicked(place ?? "", data?.services);
  const tabs = (counts?: Counts) =>
    place && data ? (
      <ServiceTabs place={place} available={data.services} counts={counts} picked={service} />
    ) : null;
  return { service: place ? service : null, tabs };
}

/** Nothing while everything comes from the same place. */
export function ServiceTabs({
  place,
  available,
  counts,
  picked,
  own,
  small,
}: {
  place: string;
  available: Counts;
  /** Numbers to show, if they are known. */
  counts?: Counts;
  picked: string | null;
  own?: string;
  small?: boolean;
}) {
  const services = ORDER.filter((service) => available[service]);
  if (services.length < 2) return null;
  const pick = (service: string | null) => {
    const { [place]: _, ...others } = getSettings().serviceTabs;
    updateSettings({ serviceTabs: service ? { ...others, [place]: service } : others });
  };
  const all = counts && Object.values(counts).reduce((sum, n) => sum + n, 0);
  const tab = (service: string | null, label: string, number?: number) => (
    <button key={label} type="button" aria-pressed={picked === service} onClick={() => pick(service)}>
      {label} {number !== undefined && <span>{number.toLocaleString()}</span>}
    </button>
  );
  return (
    <div className="chips service-tabs" data-small={small || undefined} role="group" aria-label="Music service">
      {tab(null, "All", all)}
      {services.map((service) =>
        tab(service, serviceLabel(service, own), counts && (counts[service] ?? 0)),
      )}
    </div>
  );
}
