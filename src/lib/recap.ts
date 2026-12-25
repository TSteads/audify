/** Words and numbers for the yearly look back. */
import type { Recap } from "./types";

export const wholeMinutes = (seconds: number) => Math.floor(seconds / 60);

/** 7384 → "2 hours and 3 minutes" */
export function inHours(seconds: number): string {
  const minutes = wholeMinutes(seconds);
  const part = (n: number, noun: string) => `${n.toLocaleString()} ${noun}${n === 1 ? "" : "s"}`;
  if (minutes < 60) return part(minutes, "minute");
  const [hours, rest] = [Math.floor(minutes / 60), minutes % 60];
  return rest ? `${part(hours, "hour")} and ${part(rest, "minute")}` : part(hours, "hour");
}

/** "2026-12-25" → "25 December" */
export function dayOf(date: string): string {
  const [year, month, day] = date.split("-").map(Number);
  return new Date(year, month - 1, day).toLocaleDateString(undefined, { day: "numeric", month: "long" });
}

export function monthName(index: number, style: "long" | "narrow" = "long"): string {
  return new Date(2026, index, 1).toLocaleDateString(undefined, { month: style });
}

/** 21 → "9 pm", or "21:00" where that is usual. */
export function hourOf(hour: number): string {
  return new Date(2026, 0, 1, hour).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
}

/** The place of the largest number, or -1 if there is nothing above zero. */
export function peak(values: number[]): number {
  const most = Math.max(...values);
  return most > 0 ? values.indexOf(most) : -1;
}

/** What the listening of the year was like. */
export function listeningStyle(recap: Recap): { name: string; text: string } {
  const between = (from: number, to: number) =>
    recap.hours.slice(from, to).reduce((sum, seconds) => sum + seconds, 0);
  const times = [
    { name: "Night Owl", seconds: between(0, 5) + between(22, 24), text: "Your music comes out when it is dark outside." },
    { name: "Early Bird", seconds: between(5, 11), text: "You start the day with music." },
    { name: "Day Dreamer", seconds: between(11, 17), text: "Music carries you through the day." },
    { name: "Evening Regular", seconds: between(17, 22), text: "When the day winds down, the music starts." },
  ];
  const time = times.reduce((best, now) => (now.seconds > best.seconds ? now : best));
  const each = recap.songs ? recap.plays / recap.songs : 0;
  const habit =
    each >= 4
      ? "You know what you love, and you play it again and again."
      : each >= 1.8
        ? "You mix old favourites with new finds."
        : "You rarely play the same song twice, there is too much to discover.";
  return { name: time.name, text: `${time.text} ${habit}` };
}
