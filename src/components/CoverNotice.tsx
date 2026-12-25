/** Asks once whether pictures may come from the internet. Both answers are
 *  equally easy, and nothing is loaded before one is given. */
import { navigate } from "../state/nav";
import { updateSettings, useSetting } from "../state/settings";

export function CoverNotice() {
  const covers = useSetting("onlineCovers");
  if (covers !== "ask") return null;
  return (
    <section className="cover-notice" aria-labelledby="cover-notice-title">
      <h2 id="cover-notice-title">Your privacy</h2>
      <p>
        Audify itself uses no cookies and no tracking. Do you allow it to load the covers of songs you import from
        Spotify, SoundCloud and YouTube? Those services then see your internet address, and could
        set cookies of their own.
      </p>
      <div>
        <button
          type="button"
          className="button"
          onClick={() => updateSettings({ onlineCovers: "on" })}
        >
          Allow covers
        </button>
        <button
          type="button"
          className="button"
          onClick={() => updateSettings({ onlineCovers: "off" })}
        >
          Do not allow covers
        </button>
        <button
          type="button"
          className="text-link"
          onClick={() => navigate({ page: "settings", tab: "privacy" })}
        >
          Privacy policy
        </button>
      </div>
    </section>
  );
}
