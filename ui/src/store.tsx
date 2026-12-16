import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, on } from "./api";
import { errorText } from "./format";
import type { ContainerRow, Engine, ImageList, Overview, Route, VolumeRow } from "./types";

export type Theme = "dark" | "light";

interface Store {
  engine: Engine;
  containers: ContainerRow[];
  images: ImageList;
  volumes: VolumeRow[];
  overview: Overview | null;
  /** 목록을 처음 읽는 중(엔진이 실행 중인데 아직 못 받음) */
  loading: boolean;
  listError: string | null;
  route: Route;
  go: (r: Route) => void;
  query: string;
  setQuery: (q: string) => void;
  theme: Theme;
  setTheme: (t: Theme) => void;
  /** 컨테이너·이미지가 바뀔 때마다 올라가는 숫자. 상세 화면이 다시 읽는 신호로 쓴다 */
  revision: number;
  startEngine: () => Promise<void>;
  stopEngine: () => Promise<void>;
  restartEngine: () => Promise<void>;
  engineBusy: boolean;
  /** 첫 실행(배포판 없음)이라 위치 선택이 필요한지. null이면 확인 중 */
  setup: boolean | null;
  finishSetup: () => void;
}

const EMPTY_IMAGES: ImageList = { rows: [], total_size: 0, total_label: "0 B" };
const INITIAL_ENGINE: Engine = { kind: "stopped", progress: "", error: null, port: 2375 };

const Ctx = createContext<Store | null>(null);

export function useStore(): Store {
  const s = useContext(Ctx);
  if (!s) throw new Error("StoreProvider 밖에서 useStore를 불렀습니다");
  return s;
}

export function StoreProvider({ children }: { children: ReactNode }) {
  const [engine, setEngine] = useState<Engine>(INITIAL_ENGINE);
  const [containers, setContainers] = useState<ContainerRow[]>([]);
  const [images, setImages] = useState<ImageList>(EMPTY_IMAGES);
  const [volumes, setVolumes] = useState<VolumeRow[]>([]);
  const [overview, setOverview] = useState<Overview | null>(null);
  const [loading, setLoading] = useState(false);
  const [listError, setListError] = useState<string | null>(null);
  const [route, setRoute] = useState<Route>({ name: "containers" });
  const [query, setQuery] = useState("");
  const [theme, setThemeState] = useState<Theme>("dark");
  const [revision, setRevision] = useState(0);
  const [restarting, setRestarting] = useState(false);
  const [setup, setSetup] = useState<boolean | null>(null);
  const running = engine.kind === "running";
  const runningRef = useRef(running);
  runningRef.current = running;

  // 테마
  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);
  const setTheme = useCallback((t: Theme) => {
    setThemeState(t);
    api.setTheme(t).catch(() => {});
  }, []);

  // 목록 다시 읽기. 실행 중일 때만 호출한다.
  const refresh = useCallback(async () => {
    if (!runningRef.current) return;
    try {
      const [c, i, v, o] = await Promise.all([api.listContainers(), api.listImages(), api.listVolumes(), api.getOverview()]);
      if (!runningRef.current) return;
      setContainers(c);
      setImages(i);
      setVolumes(v);
      setOverview(o);
      setListError(null);
    } catch (e) {
      setListError(errorText(e));
    } finally {
      setLoading(false);
    }
  }, []);

  // 시작할 때 한 번: 현재 상태와 설정, 이벤트 구독
  useEffect(() => {
    let alive = true;
    const unlisten: Array<() => void> = [];
    (async () => {
      const [e, s, needSetup] = await Promise.all([api.getEngine(), api.getSettings(), api.getSetup()]);
      if (!alive) return;
      setEngine(e);
      setThemeState(s.theme);
      setSetup(needSetup);
      unlisten.push(await on<Engine>("engine-state", (p) => setEngine(p)));
      unlisten.push(await on<void>("docker-changed", () => {
        setRevision((n) => n + 1);
        void refresh();
      }));
    })().catch(() => {});
    return () => {
      alive = false;
      unlisten.forEach((u) => u());
    };
  }, [refresh]);

  // 엔진 상태가 바뀌면: 실행 중이면 목록을 읽고, 아니면 비운다.
  useEffect(() => {
    if (running) {
      setLoading(true);
      void refresh();
    } else {
      setContainers([]);
      setImages(EMPTY_IMAGES);
      setVolumes([]);
      setOverview(null);
      setLoading(false);
      setListError(null);
    }
  }, [running, refresh]);

  const go = useCallback((r: Route) => {
    setRoute(r);
    setQuery("");
  }, []);

  const startEngine = useCallback(async () => {
    await api.engineStart().catch(() => {}); // 실패는 engine-state(error)로 화면에 나온다
  }, []);
  const stopEngine = useCallback(async () => {
    await api.engineStop().catch(() => {});
  }, []);
  const restartEngine = useCallback(async () => {
    setRestarting(true);
    try {
      await api.engineStop().catch(() => {});
      await api.engineStart().catch(() => {});
    } finally {
      setRestarting(false);
    }
  }, []);

  const finishSetup = useCallback(() => setSetup(false), []);

  const engineBusy = restarting || engine.kind === "starting" || engine.kind === "stopping" || engine.kind === "maintenance";

  const value = useMemo<Store>(
    () => ({
      engine, containers, images, volumes, overview, loading, listError, route, go, query, setQuery, theme, setTheme,
      revision, startEngine, stopEngine, restartEngine, engineBusy, setup, finishSetup,
    }),
    [engine, containers, images, volumes, overview, loading, listError, route, go, query, theme, setTheme, revision,
     startEngine, stopEngine, restartEngine, engineBusy, setup, finishSetup],
  );
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}