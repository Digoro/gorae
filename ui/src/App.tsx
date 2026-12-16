import { Sidebar } from "./components/Sidebar";
import { ContainersPage } from "./pages/ContainersPage";
import { DetailPage } from "./pages/DetailPage";
import { ImagesPage } from "./pages/ImagesPage";
import { VolumesPage } from "./pages/VolumesPage";
import { SettingsPage } from "./pages/SettingsPage";
import { SetupPage } from "./pages/SetupPage";
import { StoreProvider, useStore } from "./store";

function Routes() {
  const { route } = useStore();
  switch (route.name) {
    case "containers": return <ContainersPage />;
    case "images": return <ImagesPage />;
    case "volumes": return <VolumesPage />;
    case "settings": return <SettingsPage />;
    case "detail": return <DetailPage key={route.id} id={route.id} />;
  }
}

function Shell() {
  const { setup } = useStore();
  if (setup === null) return null; // 첫 실행 판정 중(수백 ms)
  if (setup) return <div className="h-full overflow-y-auto"><SetupPage /></div>;
  return (
    <div className="flex h-full min-w-[900px]">
      <Sidebar />
      <div className="flex min-w-0 flex-1 flex-col overflow-y-auto">
        <Routes />
      </div>
    </div>
  );
}

export function App() {
  return (
    <StoreProvider>
      <Shell />
    </StoreProvider>
  );
}