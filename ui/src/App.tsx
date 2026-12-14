import { Sidebar } from "./components/Sidebar";
import { ContainersPage } from "./pages/ContainersPage";
import { DetailPage } from "./pages/DetailPage";
import { ImagesPage } from "./pages/ImagesPage";
import { SettingsPage } from "./pages/SettingsPage";
import { StoreProvider, useStore } from "./store";

function Routes() {
  const { route } = useStore();
  switch (route.name) {
    case "containers": return <ContainersPage />;
    case "images": return <ImagesPage />;
    case "settings": return <SettingsPage />;
    case "detail": return <DetailPage key={route.id} id={route.id} />;
  }
}

export function App() {
  return (
    <StoreProvider>
      <div className="flex h-full min-w-[900px]">
        <Sidebar />
        <div className="flex min-w-0 flex-1 flex-col overflow-y-auto">
          <Routes />
        </div>
      </div>
    </StoreProvider>
  );
}