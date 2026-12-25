import { useLayoutEffect, useRef } from "react";

import { Dialogs } from "./components/Dialogs";
import { CoverNotice } from "./components/CoverNotice";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { ContextMenu, DragGhost, FileDropOverlay, Toasts } from "./components/Overlays";
import { OnlinePlayer } from "./components/OnlinePlayer";
import { PanelDropMark, PanelEdge, useLayout, usePanelDrop } from "./components/Panels";
import { PlayerBar } from "./components/PlayerBar";
import { QueuePanel } from "./components/QueuePanel";
import { Sidebar } from "./components/Sidebar";
import { TopBar } from "./components/TopBar";
import { WrappedStory } from "./components/WrappedStory";
import { AlbumPage, ArtistPage, GenrePage, PlaylistPage } from "./pages/Collections";
import { FolderPage, FoldersPage, PlaylistsPage } from "./pages/Folders";
import { HomePage } from "./pages/Home";
import { BatchPage } from "./pages/import/Batch";
import { ImportFromPage } from "./pages/import/From";
import { ImportPage } from "./pages/import/Import";
import { OnlinePage } from "./pages/import/Online";
import { PlayerPage } from "./pages/import/Player";
import { ScanPage } from "./pages/import/Scan";
import { ServicePage } from "./pages/import/Service";
import { InstalledPage, LibraryPage, LikedPage, MissingPage, RecentPage } from "./pages/Library";
import { SearchPage } from "./pages/Search";
import { SettingsPage } from "./pages/Settings";
import { gridOf } from "./lib/layout";
import { rememberScroll, type Route, routeKey, useNav } from "./state/nav";
import { useSetting } from "./state/settings";

export type Scroller = React.RefObject<HTMLElement | null>;

function Page({ route, scroller }: { route: Route; scroller: Scroller }) {
  switch (route.page) {
    case "home":
      return <HomePage scroller={scroller} />;
    case "search":
      return <SearchPage query={route.query} scroller={scroller} />;
    case "library":
      return <LibraryPage tab={route.tab} scroller={scroller} />;
    case "recent":
      return <RecentPage scroller={scroller} />;
    case "liked":
      return <LikedPage scroller={scroller} />;
    case "installed":
      return <InstalledPage scroller={scroller} />;
    case "missing":
      return <MissingPage scroller={scroller} />;
    case "playlists":
      return <PlaylistsPage scroller={scroller} />;
    case "folders":
      return <FoldersPage scroller={scroller} />;
    case "folder":
      return <FolderPage id={route.id} scroller={scroller} />;
    case "artist":
      return <ArtistPage id={route.id} scroller={scroller} />;
    case "album":
      return <AlbumPage id={route.id} scroller={scroller} />;
    case "playlist":
      return <PlaylistPage id={route.id} scroller={scroller} />;
    case "genre":
      return <GenrePage name={route.name} scroller={scroller} />;
    case "import":
      return <ImportPage />;
    case "importScan":
      return <ScanPage />;
    case "importService":
      return <ServicePage service={route.service} via={route.via} />;
    case "importFrom":
      return <ImportFromPage via={route.via} />;
    case "importPlayer":
      return <PlayerPage player={route.player} />;
    case "importBatch":
      return <BatchPage id={route.id} scroller={scroller} />;
    case "online":
      return <OnlinePage tab={route.tab} scroller={scroller} />;
    case "settings":
      return <SettingsPage tab={route.tab} />;
  }
}

export function App() {
  const entry = useNav((s) => s.entries[s.index]);
  const { columns, playerBelow } = useLayout();
  const sidebarOpen = columns.includes("sidebar");
  const queueOpen = columns.includes("queue");
  const sizes = {
    "--sidebar-wanted": `${useSetting("sidebarWidth")}px`,
    "--queue-wanted": `${useSetting("queueWidth")}px`,
    "--player-wanted": `${useSetting("playerHeight")}px`,
  };
  const drop = usePanelDrop("content");
  const scroller = useRef<HTMLElement>(null);

  // Return to where the page was left. Its data may still be loading, so keep
  // trying for a moment, unless the user scrolls first.
  useLayoutEffect(() => {
    const element = scroller.current!;
    const target = entry.scroll;
    element.scrollTop = target;
    if (!target) return;
    const deadline = performance.now() + 600;
    let frame = requestAnimationFrame(function retry() {
      if (Math.abs(element.scrollTop - target) < 2 || performance.now() > deadline) return;
      element.scrollTop = target;
      frame = requestAnimationFrame(retry);
    });
    const stop = () => cancelAnimationFrame(frame);
    element.addEventListener("wheel", stop, { once: true, passive: true });
    return () => {
      stop();
      element.removeEventListener("wheel", stop);
    };
  }, [entry.key]);

  return (
    <div
      className="shell"
      data-queue={queueOpen || undefined}
      data-sidebar={sidebarOpen || undefined}
      data-first={columns[0]}
      data-player={playerBelow ?? "corner"}
      style={{
        ...gridOf(columns, playerBelow),
        // Without a size of its own, a panel has the usual one of the style sheet.
        ...Object.fromEntries(Object.entries(sizes).filter(([, size]) => size !== "0px")),
      }}
    >
      <TopBar />
      {sidebarOpen && <Sidebar />}
      {sidebarOpen && <PanelEdge panel="sidebar" columns={columns} />}
      <OnlinePlayer />
      <main
        ref={scroller}
        className="content panel"
        data-scroller
        onScroll={(event) => rememberScroll(entry.key, event.currentTarget.scrollTop)}
        {...drop}
      >
        <ErrorBoundary resetKey={String(entry.key)}>
          <div className="page" key={entry.route.page === "search" ? "search" : routeKey(entry.route)}>
            <Page route={entry.route} scroller={scroller} />
          </div>
        </ErrorBoundary>
      </main>
      {queueOpen && <PanelEdge panel="queue" columns={columns} />}
      {queueOpen && <QueuePanel />}
      <PanelDropMark />
      <PlayerBar />
      <WrappedStory />
      <Dialogs />
      <ContextMenu />
      <CoverNotice />
      <Toasts />
      <DragGhost />
      <FileDropOverlay />
    </div>
  );
}
