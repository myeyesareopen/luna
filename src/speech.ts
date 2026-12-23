import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

export type Speech = {
  enabled: boolean;
  preview: boolean;
  phase: string;
  message: string;
  origin: { id: number; above: boolean; captionShift: number } | null;
};

export const controlSpeech = (action: string) => invoke('speech_action', { action });

export function watchSpeech(update: (value: Speech) => void) {
  let changed = false;
  const subscription = listen<Speech>('speech-state', ({ payload }) => {
    changed = true;
    update(payload);
  });
  void subscription.then(async () => {
    const current = await invoke<Speech>('speech_status');
    if (!changed) update(current);
  });
  return () => {
    void subscription.then((off) => off());
  };
}
