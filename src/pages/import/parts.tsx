/** Pieces the import pages share. */
import { openUrl } from "@tauri-apps/plugin-opener";
import { ExternalLink } from "lucide-react";
import { useState } from "react";

import { Artwork } from "../../components/Artwork";
import { SERVICES } from "../../state/imports";
import { useSetting } from "../../state/settings";
import { attempt } from "../../state/ui";

/** A cover from the library, else from the web, else a placeholder. */
export function Cover({
  id,
  url,
  name,
  kind = "song",
}: {
  id?: string | null;
  url?: string | null;
  name: string;
  kind?: "song" | "playlist" | "artist" | "liked";
}) {
  const [failed, setFailed] = useState<string | null>(null);
  const online = useSetting("onlineCovers") === "on";
  if (!id && url && online && failed !== url) {
    return (
      <div className={`artwork ${kind === "artist" ? "round" : ""}`}>
        <img
          src={url}
          alt=""
          loading="lazy"
          decoding="async"
          draggable={false}
          referrerPolicy="no-referrer"
          onError={() => setFailed(url)}
        />
      </div>
    );
  }
  return <Artwork id={id} name={name} kind={kind} round={kind === "artist"} />;
}

export function open(url: string): void {
  void attempt(openUrl(url));
}

/** Opens the page a song came from, which also says where it is from. */
export function SourceLink({ url, service }: { url: string; service: string | null }) {
  if (!/^https?:/.test(url)) return null;
  const name = SERVICES[service ?? "web"] ?? "the web";
  return (
    <button
      type="button"
      className="source-link"
      title={`Open on ${name}`}
      onClick={() => open(url)}
    >
      {service === "web" ? "Website" : name}
      <ExternalLink size={12} aria-hidden />
    </button>
  );
}
