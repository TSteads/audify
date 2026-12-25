import { Sparkles } from "lucide-react";
import { useState } from "react";

import { EmptyState, Loading, Switch } from "../../components/controls";
import { Bars, TopList, TopSongButtons } from "../../components/WrappedStory";
import { api } from "../../lib/api";
import { hourOf, inHours, monthName, peak } from "../../lib/recap";
import { useQuery } from "../../state/library";
import { updateSettings, useSetting } from "../../state/settings";
import { openWrapped } from "../../state/wrapped";
import { PageError } from "../Library";
import { Group, Row } from "./parts";

const thisYear = () => new Date().getFullYear();

export function Wrapped() {
  const [chosen, setChosen] = useState<number | null>(null);
  const hiddenHome = useSetting("hiddenHome");
  const years = useQuery("recap-years", api.recapYears, ["history", "tracks"]);
  const year = chosen ?? years.data?.[0] ?? thisYear();
  const { data: recap, error } = useQuery(`recap:${year}`, () => api.recap(year), ["history", "tracks"]);

  if (error ?? years.error) return <PageError message={(error ?? years.error)!} />;
  if (!recap || !years.data) return <Loading />;
  const hour = peak(recap.hours);
  const shown = !hiddenHome.includes("wrapped");
  return (
    <>
      <p className="settings-summary">
        What you listen to is counted on this PC all year. Your Wrapped opens by itself in December
        and stays at the top of Home until the end of January. You can look at it here any time.
      </p>
      <Group title={recap.year === thisYear() ? `${recap.year} so far` : String(recap.year)}>
        {recap.plays === 0 ? (
          <EmptyState icon={Sparkles} title="Nothing counted yet">
            Play some music, and your year starts to fill up here.
          </EmptyState>
        ) : (
          <div className="recap">
            <div className="recap-head">
              <button type="button" className="button primary" onClick={() => void openWrapped(year)}>
                <Sparkles size={16} /> Open my {recap.year} Wrapped
              </button>
              {years.data.length > 1 && (
                <select
                  className="select"
                  aria-label="Year"
                  value={year}
                  onChange={(event) => setChosen(Number(event.target.value))}
                >
                  {years.data.map((y) => (
                    <option key={y}>{y}</option>
                  ))}
                </select>
              )}
            </div>
            <dl className="recap-numbers">
              <Fact name="Listened" value={inHours(recap.seconds)} />
              <Fact name="Songs" value={recap.songs.toLocaleString()} />
              <Fact name="Artists" value={recap.artists.toLocaleString()} />
              <Fact name="Days with music" value={recap.days.toLocaleString()} />
              {hour >= 0 && <Fact name="Most listened around" value={hourOf(hour)} />}
            </dl>
            <h3>Most played songs</h3>
            <TopList items={recap.topSongs} kind="song" />
            <TopSongButtons recap={recap} />
            {recap.topArtists.length > 0 && (
              <>
                <h3>Most played artists</h3>
                <TopList items={recap.topArtists} kind="artist" />
              </>
            )}
            <h3>Listening time by month</h3>
            <Bars
              values={recap.months}
              labels={recap.months.map((_, i) => monthName(i, "narrow"))}
              names={recap.months.map((_, i) => monthName(i))}
            />
          </div>
        )}
      </Group>
      <Group title="Showing it">
        <Row
          title="Show my Wrapped on Home"
          text="In December and January, above everything else. It also opens by itself once."
        >
          <Switch
            checked={shown}
            label="Show my Wrapped on Home"
            onChange={(on) =>
              updateSettings({
                hiddenHome: on ? hiddenHome.filter((id) => id !== "wrapped") : [...hiddenHome, "wrapped"],
              })
            }
          />
        </Row>
      </Group>
    </>
  );
}

function Fact({ name, value }: { name: string; value: string }) {
  return (
    <div>
      <dt>{name}</dt>
      <dd>{value}</dd>
    </div>
  );
}
