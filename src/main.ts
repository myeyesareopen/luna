import { mount } from 'svelte';
import App from './App.svelte';
import SpeechStage from './SpeechStage.svelte';
import { getCurrentWindow } from '@tauri-apps/api/window';
import './style.css';
mount(getCurrentWindow().label === 'speech' ? SpeechStage : App, {
  target: document.getElementById('app')!,
});
