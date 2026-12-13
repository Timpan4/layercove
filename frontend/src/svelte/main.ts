import { mount } from 'svelte';
import '../index.css';
import { i18nReady } from '../i18n';
import App from './App.svelte';

const target = document.getElementById('root');
if (!target) throw new Error('LayerCove root element missing');
void i18nReady.then(
  () => mount(App, { target }),
  () => {
    const retry = document.createElement('button');
    retry.textContent = 'Could not load the interface. Retry';
    retry.onclick = () => location.reload();
    target.replaceChildren(retry);
  },
);
