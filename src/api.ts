import { invoke } from '@tauri-apps/api/core';
import { settings } from './settings';

export interface GameSummary {
  slug: string;
  title: string;
  igdbId: number | null;
  cover: string | null;
  rating: string | null;
  reportCount: number;
  anticheat: string | null;
}

export interface SearchResult {
  total: number;
  page: number;
  perPage: number;
  pages: number;
  games: GameSummary[];
}

export interface GameDetail extends GameSummary {
  launchers: { type: string; appId: string }[];
}

export interface Report {
  id: string;
  rating: string;
  launcher: string | null;
  runner: string | null;
  notes: string | null;
  distro: string | null;
  [key: string]: unknown;
}

export interface LibraryGame {
  id: string;
  title: string;
  installed: boolean;
  cover: string | null;
  nonsteam: boolean;
}

export interface LauncherInfo {
  kind: 'steam' | 'lutris' | 'heroic' | 'bottles';
  name: string;
  root: string | null;
  flatpak: boolean;
  games: LibraryGame[];
  error: string | null;
}

export const scanLaunchers = () => invoke<LauncherInfo[]>('scan_launchers');

const get = <T>(path: string): Promise<T> => invoke<T>('api_get', { base: settings.get().apiUrl, path });

export const api = {
  searchGames: (q: string, page = 1, perPage = 24) =>
    get<SearchResult>(`/games?q=${encodeURIComponent(q)}&page=${page}&perPage=${perPage}`),
  game: (slug: string) => get<GameDetail>(`/games/${encodeURIComponent(slug)}`),
  lookup: (launcher: string, id: string) =>
    get<{ games: GameSummary[] }>(`/lookup?launcher=${encodeURIComponent(launcher)}&id=${encodeURIComponent(id)}`),
  reports: (slug: string) => get<{ reports: Report[] }>(`/games/${encodeURIComponent(slug)}/reports`),
};
