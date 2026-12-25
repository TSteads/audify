import { Copy, ExternalLink, RefreshCw, Unplug } from "lucide-react";
import { type FormEvent, type ReactNode, useEffect, useState } from "react";

import { EmptyState, IconButton, Loading } from "../../components/controls";
import { api } from "../../lib/api";
import { count } from "../../lib/format";
import type { Account, RemoteList, Service } from "../../lib/types";
import { loadLists, review, useImports } from "../../state/imports";
import { attempt, errorText, openDialog, toast } from "../../state/ui";
import { FilterField } from "../Library";
import { Cover, open } from "./parts";

interface Guide {
  about: string;
  dashboard: string;
  dashboardUrl: string;
  steps: (copyAddress: ReactNode) => ReactNode[];
  revokeUrl: string;
  requirement: string;
}

const GUIDES: Record<Service, Guide> = {
  spotify: {
    about:
      "Audify reads your playlists, liked songs and followed artists, then finds the same songs among your own files. Spotify does not provide audio files, so songs you don’t own stay as links.",
    dashboard: "Spotify dashboard",
    dashboardUrl: "https://developer.spotify.com/dashboard",
    revokeUrl: "https://www.spotify.com/account/apps/",
    requirement:
      "Spotify only gives client IDs to people with Spotify Premium. It is free apart from that.",
    steps: (address) => [
      <>Open the Spotify dashboard and choose “Create app”. Any name will do.</>,
      <>As the redirect URI, enter {address}</>,
      <>Tick “Web API”, save, and copy the client ID from the app’s settings.</>,
    ],
  },
  soundcloud: {
    about:
      "Audify reads your playlists and likes, then finds the same songs among your own files. SoundCloud does not let apps save its audio. When a creator offers a download, Audify takes you to the track’s page to get it.",
    dashboard: "SoundCloud apps page",
    dashboardUrl: "https://soundcloud.com/you/apps",
    revokeUrl: "https://soundcloud.com/settings/connections",
    requirement: "SoundCloud only gives credentials to accounts with an Artist Pro subscription.",
    steps: (address) => [
      <>Open your SoundCloud apps page and register a new app.</>,
      <>As the redirect URI, enter {address}</>,
      <>Save, then copy the client ID and the client secret.</>,
    ],
  },
};

export function ServicePage({ service }: { service: Service }) {
  const account = useImports((s) => s.accounts.find((a) => a.service === service));
  const [editing, setEditing] = useState(false);
  if (!account) return <Loading />;
  if (account.connected) return <Connected account={account} />;
  const guide = GUIDES[service];
  const setUp = editing || !account.ready;
  return (
    <div className="settings">
      <header className="page-head">
        <h1>Connect {account.name}</h1>
        <p>{guide.about}</p>
      </header>
      {setUp ? (
        <SetUp account={account} onDone={() => setEditing(false)} />
      ) : (
        <Connect account={account} onEdit={() => setEditing(true)} />
      )}
    </div>
  );
}

function SetUp({ account, onDone }: { account: Account; onDone: () => void }) {
  const guide = GUIDES[account.service];
  const [id, setId] = useState(account.clientId);
  const [secret, setSecret] = useState("");
  const [error, setError] = useState<string | null>(null);
  const copy = (
    <span className="copy-address">
      <code>{account.redirectUri}</code>
      <IconButton
        icon={Copy}
        size={14}
        label="Copy the address"
        onClick={() => void attempt(navigator.clipboard.writeText(account.redirectUri), "Copied")}
      />
    </span>
  );
  const submit = (event: FormEvent) => {
    event.preventDefault();
    api.accountConfigure(account.service, id, secret || null).then(onDone, (problem) =>
      setError(errorText(problem)),
    );
  };
  return (
    <form className="setup" onSubmit={submit}>
      <p>
        {account.name} asks every copy of an open-source app to use its own key, called a client ID.
        You only do this once.
      </p>
      <ol>
        {guide.steps(copy).map((step, i) => (
          <li key={i}>
            <span>{step}</span>
          </li>
        ))}
      </ol>
      <button type="button" className="button" onClick={() => open(guide.dashboardUrl)}>
        Open the {guide.dashboard} <ExternalLink size={15} />
      </button>
      <div className="setup-fields">
        <label className="field">
          <span>Client ID</span>
          <input value={id} spellCheck={false} onChange={(event) => setId(event.target.value)} />
        </label>
        {account.needsSecret && (
          <label className="field">
            <span>Client secret</span>
            <input
              type="password"
              className="secret"
              value={secret}
              autoComplete="off"
              onChange={(event) => setSecret(event.target.value)}
            />
          </label>
        )}
      </div>
      {error && (
        <p className="dialog-error" role="alert">
          {error}
        </p>
      )}
      <button type="submit" className="button primary" disabled={!id.trim()}>
        Save and continue
      </button>
      <small>
        {guide.requirement} Your details are encrypted by Windows and only leave this PC to sign in
        at {account.name}.
      </small>
    </form>
  );
}

function Connect({ account, onEdit }: { account: Account; onEdit: () => void }) {
  const [error, setError] = useState<string | null>(null);
  const connect = () => {
    setError(null);
    api.accountConnect(account.service).then(
      () => toast(`${account.name} is connected`),
      (problem) => setError(errorText(problem)),
    );
  };
  return (
    <div className="setup">
      {account.connecting ? (
        <>
          <p role="status">
            Finish signing in to {account.name} in your browser. Audify continues by itself.
          </p>
          <Loading />
          <button type="button" className="button" onClick={() => void api.accountCancel()}>
            Cancel
          </button>
        </>
      ) : (
        <>
          <p>
            Your browser opens so you can sign in at {account.name} itself. Audify never sees your
            password, and can only read your collection, not change it.
          </p>
          {error && (
            <p className="dialog-error" role="alert">
              {error}
            </p>
          )}
          <div className="page-actions">
            <button type="button" className="button primary" onClick={connect}>
              Connect {account.name}
            </button>
            <button type="button" className="button" onClick={onEdit}>
              {account.builtIn ? "Use my own client ID" : "Change client ID"}
            </button>
          </div>
        </>
      )}
    </div>
  );
}

const SECTIONS: { title: string; kinds: RemoteList["kind"][] }[] = [
  { title: "Your collection", kinds: ["liked", "artists"] },
  { title: "Playlists", kinds: ["playlist"] },
  { title: "Liked playlists", kinds: ["likedPlaylist"] },
];

const keyOf = (list: RemoteList) => `${list.kind}:${list.id}`;

function Connected({ account }: { account: Account }) {
  const { service, name } = account;
  const guide = GUIDES[service];
  const lists = useImports((s) => s.lists[service]);
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState("");
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set());

  const load = () => {
    setError(null);
    loadLists(service).catch((problem) => setError(errorText(problem)));
  };
  useEffect(() => {
    if (!useImports.getState().lists[service]) load();
  }, [service]);

  const disconnect = () =>
    openDialog({
      type: "confirm",
      title: `Disconnect ${name}?`,
      text: `Audify forgets the sign-in and deletes the ${name} links, artists and import lists it saved. Your music files and playlists stay.`,
      confirm: "Disconnect",
      danger: true,
      run: async () => {
        const revoked = await api.accountDisconnect(service);
        useImports.setState((s) => ({ batches: s.batches.filter((b) => b.source !== service) }));
        toast(revoked ? `${name} is disconnected` : `Disconnected. You can also remove Audify’s access on the ${name} website.`, {
          action: revoked ? undefined : { label: "Open", run: () => open(guide.revokeUrl) },
        });
      },
    });

  const importChosen = async () => {
    const picked = lists!.filter((list) => chosen.has(keyOf(list)));
    setChosen(new Set());
    if (picked.length === 1) return void review(api.importReadList(service, picked[0]));
    for (const list of picked) if (!(await attempt(api.importReadList(service, list)))) return;
    toast(`Reading ${count(picked.length, "list")}. You find them on the Import page.`);
  };

  const wanted = filter.trim().toLowerCase();
  return (
    <>
      <header className="page-head split">
        <div className="account-head">
          <Cover url={account.imageUrl} name={account.user ?? name} kind="artist" />
          <div>
            <h1>{name}</h1>
            <p>
              Connected{account.user && ` as ${account.user}`}. Pick what to bring over.
            </p>
          </div>
        </div>
        <div className="page-actions">
          <IconButton icon={RefreshCw} label="Load again" onClick={load} />
          <button type="button" className="button" onClick={disconnect}>
            <Unplug size={16} /> Disconnect
          </button>
        </div>
      </header>
      {error ? (
        <EmptyState
          icon={Unplug}
          title={`${name} could not be read`}
          actions={
            <button type="button" className="button primary" onClick={load}>
              Try again
            </button>
          }
        >
          {error}
        </EmptyState>
      ) : !lists ? (
        <Loading />
      ) : (
        <>
          <div className="toolbar sticky">
            <button
              type="button"
              className="button primary"
              disabled={chosen.size === 0}
              onClick={() => void importChosen()}
            >
              Import {chosen.size > 0 ? count(chosen.size, "list") : "selected"}
            </button>
            <span className="spacer" />
            <FilterField value={filter} onChange={setFilter} />
          </div>
          {SECTIONS.map(({ title, kinds }) => {
            const shown = lists.filter(
              (l) => kinds.includes(l.kind) && l.name.toLowerCase().includes(wanted),
            );
            if (shown.length === 0) return null;
            return (
              <section key={title} className="remote-lists">
                <h2 className="section-title">{title}</h2>
                <div>
                  {shown.map((list) => (
                    <label key={keyOf(list)} className="remote-list">
                      <input
                        type="checkbox"
                        checked={chosen.has(keyOf(list))}
                        onChange={() => {
                          const next = new Set(chosen);
                          if (!next.delete(keyOf(list))) next.add(keyOf(list));
                          setChosen(next);
                        }}
                      />
                      <Cover
                        url={list.artworkUrl}
                        name={list.name}
                        kind={list.kind === "liked" ? "liked" : list.kind === "artists" ? "artist" : "playlist"}
                      />
                      <span>
                        <strong>{list.name}</strong>
                        <small>
                          {[
                            list.count !== null &&
                              count(list.count, list.kind === "artists" ? "artist" : "song"),
                            list.owner,
                          ]
                            .filter(Boolean)
                            .join(" · ")}
                        </small>
                      </span>
                      {list.url && (
                        <IconButton
                          icon={ExternalLink}
                          size={15}
                          label={`Open on ${name}`}
                          onClick={(event) => {
                            event.preventDefault();
                            open(list.url!);
                          }}
                        />
                      )}
                    </label>
                  ))}
                </div>
              </section>
            );
          })}
        </>
      )}
    </>
  );
}
