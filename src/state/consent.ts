/** What the user agreed to before an account is connected. Kept on this PC. */
import type { Service } from "../lib/types";

const KEY = "audify.consent";

interface Consent {
  /** When the user agreed that Audify reads this account. */
  services: Partial<Record<Service, string>>;
  /** The user is old enough, or a parent agreed. */
  age: boolean;
}

export function consent(): Consent {
  try {
    const saved = JSON.parse(localStorage.getItem(KEY) ?? "null") as Consent | null;
    if (saved?.services) return saved;
  } catch {
    // A damaged entry only means asking again.
  }
  return { services: {}, age: false };
}

export function hasConsent(service: Service): boolean {
  const { services, age } = consent();
  return age && Boolean(services[service]);
}

export function giveConsent(service: Service): void {
  const now = consent();
  now.services[service] = new Date().toISOString();
  localStorage.setItem(KEY, JSON.stringify({ ...now, age: true }));
}

/** Disconnecting an account takes the agreement back. */
export function withdrawConsent(service: Service): void {
  const now = consent();
  delete now.services[service];
  localStorage.setItem(KEY, JSON.stringify(now));
}
