import { ChevronDown, Copy, Download, ExternalLink, RefreshCw, Unplug } from "lucide-react";
import { type FormEvent, type ReactNode, useEffect, useState } from "react";

import { EmptyState, IconButton, Loading } from "../../components/controls";
import { api } from "../../lib/api";
import { count } from "../../lib/format";
import type { Account, RemoteList, Service } from "../../lib/types";
import { giveConsent, hasConsent, withdrawConsent } from "../../state/consent";
import { importEverything, importLists, loadLists, signIn, useImports } from "../../state/imports";
import { navigate } from "../../state/nav";
import { attempt, errorText, openDialog, toast, toastError } from "../../state/ui";
import { CopySongs } from "./Copying";
import { Cover, open } from "./parts";
import { type Choice, Picker, Progress } from "./Picker";
import { UploadMedia } from "./Upload";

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
      "Audify reads your playlists, liked songs and followed artists, and puts them in the same order here. Your own files are used where you have them. Other songs play in Spotify’s player, which usually only gives other apps a preview.",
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
      "Audify brings over your playlists and likes in the same order. Your own files are used where you have them, and all other songs play in SoundCloud’s player inside Audify.",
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
  youtube: {
    about:
      "Audify brings over your playlists and liked music in the same order. Your own files are used where you have them, and all other songs play in YouTube’s player inside Audify.",
    dashboard: "Google Cloud console",
    dashboardUrl: "https://console.cloud.google.com/auth/clients",
    revokeUrl: "https://myaccount.google.com/connections",
    requirement: "Creating a client ID is free, and any Google account can do it.",
    steps: () => [
      <>Open the Google Cloud console and create a project. Any name will do.</>,
      <>Under “APIs &amp; Services”, turn on “YouTube Data API v3”.</>,
      <>Set up the consent screen, and add your own Google account as a test user.</>,
      <>Create a client of the type “Desktop app”, and copy its client ID and secret.</>,
    ],
  },
};

export function ServicePage({ service, via = "browser" }: { service: Service; via?: "browser" | "app" }) {
  const account = useImports((s) => s.accounts.find((a) => a.service === service));
  const [editing, setEditing] = useState(false);
  const [started, setStarted] = useState<number[] | null>(null);
  if (!account) return <Loading />;
  const { name, ready, connected } = account;
  if (started) {
    return (
      <>
        <header className="page-head">
          <h1>{name}</h1>
        </header>
        <Progress ids={started} onMore={() => setStarted(null)} />
      </>
    );
  }
  if (connected) return <Connected account={account} onStarted={setStarted} />;

  const signingIn = (
    <>
      {ready && !editing ? (
        <Connect account={account} onEdit={() => setEditing(true)} onStarted={setStarted} />
      ) : (
        <SetUp account={account} onDone={() => setEditing(false)} />
      )}
    </>
  );
  const copying = <CopySongs service={service} onStarted={setStarted} />;
  return (
    <div className="service-page">
      <header className="page-head">
        <h1>
          Import from {via === "app" ? `the ${name} app` : name}
        </h1>
        <p>{GUIDES[service].about}</p>
      </header>
      {/* The easiest way comes first. Spotify has no public lists. */}
      {service !== "spotify" && <UploadMedia only={service} />}
      {ready ? signingIn : service === "spotify" && copying}
      {!ready && (
        <OtherWay title={`Sign in to ${name}, with a one-time set-up`} open={editing}>
          {signingIn}
        </OtherWay>
      )}
      {(ready || service !== "spotify") && (
        <OtherWay title={`Copy songs from ${name} by hand`}>{copying}</OtherWay>
      )}
      {via === "app" && (
        <p className="toolbar-note">
          Songs downloaded inside the {name} app are locked to it, so no other player can use them.
        </p>
      )}
    </div>
  );
}

function OtherWay({ title, open, children }: { title: string; open?: boolean; children: ReactNode }) {
  return (
    <details className="other-way" open={open || undefined}>
      <summary>
        <ChevronDown size={18} aria-hidden />
        {title}
      </summary>
      {children}
    </details>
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
      <h2>Sign in with your own key</h2>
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
        at {account.name}. Playlists then load with one click, any time.
      </small>
    </form>
  );
}

function Connect({
  account,
  onEdit,
  onStarted,
}: {
  account: Account;
  onEdit: () => void;
  onStarted: (ids: number[]) => void;
}) {
  const { service, name } = account;
  const error = useImports((s) => s.signInError);
  const [known] = useState(() => hasConsent(service));
  const [reading, setReading] = useState(known);
  const [age, setAge] = useState(known);
  const [everything, setEverything] = useState(true);

  // Goes on in the background if the user leaves this page.
  const connect = async () => {
    giveConsent(service);
    if (!(await signIn(account)) || !everything) return;
    try {
      const started = await importEverything(service);
      if (started.length > 0) onStarted(started);
    } catch (problem) {
      toastError(problem);
    }
  };

  if (account.connecting) {
    return (
      <div className="setup">
        <p role="status">
          Finish signing in to {name} in your browser. Audify comes back by itself.
        </p>
        <Loading />
        <button type="button" className="button" onClick={() => void api.accountCancel()}>
          Cancel
        </button>
      </div>
    );
  }
  return (
    <form
      className="setup"
      onSubmit={(event) => {
        event.preventDefault();
        void connect();
      }}
    >
      <p>
        Your browser opens so you can sign in at {name} itself. Audify never sees your password, and
        can only read your collection, not change it.
      </p>
      {!known && (
        <div className="consents">
          <label className="check">
            <input
              type="checkbox"
              checked={reading}
              onChange={(event) => setReading(event.target.checked)}
            />
            Audify may read my {name} playlists and likes, and keep them on this PC
          </label>
          <label className="check">
            <input type="checkbox" checked={age} onChange={(event) => setAge(event.target.checked)} />
            I am 13 or older, or a parent or guardian agrees
          </label>
          <button
            type="button"
            className="text-link"
            onClick={() => navigate({ page: "settings", tab: "privacy" })}
          >
            Privacy policy
          </button>
        </div>
      )}
      <label className="check">
        <input
          type="checkbox"
          checked={everything}
          onChange={(event) => setEverything(event.target.checked)}
        />
        Then import all my playlists and likes
      </label>
      {error && (
        <p className="dialog-error" role="alert">
          {error}
        </p>
      )}
      <div className="page-actions">
        <button type="submit" className="button primary" disabled={!reading || !age}>
          Sign in to {name}
        </button>
        <button type="button" className="button" onClick={onEdit}>
          {account.builtIn ? "Use my own client ID" : "Change client ID"}
        </button>
      </div>
    </form>
  );
}

const keyOf = (list: RemoteList) => `${list.kind}:${list.id}`;

function choiceOf(list: RemoteList): Choice {
  const songs = list.count !== null && count(list.count, list.kind === "artists" ? "artist" : "song");
  return {
    key: keyOf(list),
    kind: list.kind === "album" ? "playlist" : list.kind,
    name: list.name,
    detail: [songs, list.owner].filter(Boolean).join(" · "),
    artworkUrl: list.artworkUrl,
    url: list.url,
    blocked: list.count === 0 ? "Empty" : undefined,
  };
}

function Connected({
  account,
  onStarted,
}: {
  account: Account;
  onStarted: (ids: number[]) => void;
}) {
  const { service, name } = account;
  const guide = GUIDES[service];
  const lists = useImports((s) => s.lists[service]);
  const [error, setError] = useState<string | null>(null);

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
        withdrawConsent(service);
        useImports.setState((s) => ({ batches: s.batches.filter((b) => b.source !== service) }));
        toast(revoked ? `${name} is disconnected` : `Disconnected. You can also remove Audify’s access on the ${name} website.`, {
          action: revoked ? undefined : { label: "Open", run: () => open(guide.revokeUrl) },
        });
      },
    });

  const importChosen = async (keys: string[]) => {
    const started = await importLists(service, lists!.filter((l) => keys.includes(keyOf(l))));
    if (started.length > 0) onStarted(started);
  };

  const downloads: Choice = {
    key: "downloads",
    kind: "downloads",
    name: "Downloaded songs",
    detail: "",
    blocked: `Locked to the ${name} app, so no other player can use them`,
  };
  return (
    <>
      <header className="page-head split">
        <div className="account-head">
          <Cover url={account.imageUrl} name={account.user ?? name} kind="artist" />
          <div>
            <h1>{name}</h1>
            <p>Signed in{account.user && ` as ${account.user}`}. Tick what to bring over.</p>
          </div>
        </div>
        <div className="page-actions">
          <IconButton icon={RefreshCw} label="Load again" onClick={load} />
          <button
            type="button"
            className="button"
            disabled={!lists || lists.every((l) => l.count === 0)}
            onClick={() => void importChosen(lists!.filter((l) => l.count !== 0).map(keyOf))}
          >
            <Download size={16} aria-hidden /> Import everything
          </button>
          <button type="button" className="button" onClick={disconnect}>
            <Unplug size={16} aria-hidden /> Disconnect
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
        <Picker
          choices={[...lists.map(choiceOf), ...(service === "youtube" ? [] : [downloads])]}
          site={name}
          onImport={importChosen}
        />
      )}
    </>
  );
}
