import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  ContainerDetail, ContainerRow, Engine, ImageList, LogEvent, Overview, Settings, StatsEvent,
} from "./types";

export const api = {
  getEngine: () => invoke<Engine>("get_engine"),
  engineStart: () => invoke<void>("engine_start"),
  engineStop: () => invoke<void>("engine_stop"),
  getOverview: () => invoke<Overview>("get_overview"),
  listContainers: () => invoke<ContainerRow[]>("list_containers"),
  listImages: () => invoke<ImageList>("list_images"),
  inspect: (id: string) => invoke<ContainerDetail>("inspect_container", { id }),
  containerAction: (id: string, action: "start" | "stop" | "restart") =>
    invoke<void>("container_action", { id, action }),
  getSettings: () => invoke<Settings>("get_settings"),
  setTheme: (theme: "dark" | "light") => invoke<void>("set_theme", { theme }),
  streamClose: (stream: number) => invoke<void>("stream_close", { stream }),
};

/** 로그 스트림을 연다. 반환 함수를 부르면 닫는다. */
export async function openLogs(id: string, tail: number, onEvent: (e: LogEvent) => void): Promise<() => void> {
  const ch = new Channel<LogEvent>();
  ch.onmessage = onEvent;
  const stream = await invoke<number>("logs_open", { id, tail, onEvent: ch });
  return () => void api.streamClose(stream);
}

export async function openStats(id: string, onEvent: (e: StatsEvent) => void): Promise<() => void> {
  const ch = new Channel<StatsEvent>();
  ch.onmessage = onEvent;
  const stream = await invoke<number>("stats_open", { id, onEvent: ch });
  return () => void api.streamClose(stream);
}

export function on<T>(event: string, handler: (payload: T) => void): Promise<UnlistenFn> {
  return listen<T>(event, (e) => handler(e.payload));
}