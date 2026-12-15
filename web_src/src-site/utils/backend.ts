import { invoke } from '@tauri-apps/api/core';
import type { ChatResponse, Greeting } from '../types';

export function isTauri(): boolean {
  return '__TAURI_INTERNALS__' in window;
}

export async function sendChat(message: string, searchEnabled: boolean): Promise<ChatResponse> {
  return invoke<ChatResponse>('chat', { message, searchEnabled });
}

export async function searchWiki(query: string, searchEnabled: boolean): Promise<ChatResponse> {
  return invoke<ChatResponse>('wiki_search', { query, searchEnabled });
}

export async function searchWeb(query: string, searchEnabled: boolean): Promise<ChatResponse> {
  return invoke<ChatResponse>('web_search', { query, searchEnabled });
}

export async function getMemory(): Promise<string> {
  return invoke<string>('memory_report');
}

export async function getContext(): Promise<string> {
  return invoke<string>('context_report');
}

export async function forgetAll(): Promise<string> {
  return invoke<string>('forget_all');
}

export async function forgetOne(argument: string): Promise<string> {
  return invoke<string>('forget_one', { argument });
}

export async function getGreeting(): Promise<Greeting> {
  return invoke<Greeting>('greeting');
}

export async function openExternal(url: string): Promise<void> {
  await invoke('open_external', { url });
}
