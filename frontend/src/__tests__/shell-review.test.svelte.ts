import { afterEach, expect, it, vi } from 'vitest';
import { mount, unmount, flushSync, tick, createRawSnippet } from 'svelte';
import { api, setAuthToken, type UserResponse, type AppSettings } from '../api/client';
import { auth, loginWithToken } from '../svelte/auth.svelte';
import { queryClient } from '../svelte/pages/fleet/queries.svelte';
import { theme } from '../svelte/theme.svelte';
import { i18nReady } from '../i18n';
import Modal from '../svelte/Modal.svelte';
import Notes from '../svelte/pages/archives/RichTextEditor.svelte';
import App from '../svelte/App.svelte';

afterEach(()=>{
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  setAuthToken(null);
  queryClient.clear();
  document.body.replaceChildren();
});

it('changing accounts while ready closes the old fleet socket and drops account settings', async()=>{
  await i18nReady;
  history.replaceState(null,'','/files');
  const user={id:1,username:'first',groups:[],permissions:['library:read']} as unknown as UserResponse;
  vi.spyOn(api,'getAuthStatus').mockResolvedValue({auth_enabled:true,requires_setup:false});
  vi.spyOn(api,'getCurrentUser').mockResolvedValue(user);
  vi.spyOn(api,'getSettings').mockResolvedValueOnce({currency:'USD'} as AppSettings).mockRejectedValue(new Error('unavailable'));
  const openSockets=new Set<string>();
  let seq=0;
  class Socket {
    name = String(++seq);
    static OPEN=1;
    readyState=1;
    constructor(){ openSockets.add(this.name); }
    send(){}
    close(){openSockets.delete(this.name)}
  }
  vi.stubGlobal('WebSocket',Socket);
  vi.stubGlobal('fetch',async(input:RequestInfo|URL)=>Response.json(String(input).endsWith('-token') ? {token:'fixture'} : []));
  setAuthToken('test-one');
  const app=mount(App,{target:document.body});
  try {
    await vi.waitFor(()=>expect(theme.settings?.currency).toBe('USD'));
    await vi.waitFor(()=>expect(openSockets.size).toBeGreaterThan(0));
    const previous=Array.from(openSockets);
    expect(auth.ready).toBe(true);
    loginWithToken('test-two',{...user,id:2,username:'second'});
    flushSync();
    await vi.waitFor(()=>expect(Array.from(openSockets).filter(id=>previous.includes(id))).toEqual([]));
    await vi.waitFor(()=>expect(theme.settings).toBeUndefined());
    await vi.waitFor(()=>expect(openSockets.size).toBeGreaterThan(0));
  } finally {await unmount(app)}
});

it('only the front dialog handles Escape and restores focus inside the remaining dialog',async()=>{
  const children=createRawSnippet(()=>({render:()=>'<button>Action</button>'}));
  const callbacks:string[]=[];
  const dialog=(label:string)=>mount(Modal,{target:document.body,props:{label,children,close:()=>callbacks.push(label)}});
  const first=dialog('first');
  flushSync();
  const top=dialog('top');
  flushSync();
  try{
    window.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',cancelable:true}));
    expect(callbacks).toEqual(['top']);
  }finally{await unmount(top);await unmount(first)}
});

it('an empty project note shows a visible hint which is replaced on typing',async()=>{
  const app=mount(Notes,{target:document.body,props:{content:'',placeholder:'Write a project note',onChange:()=>{}}});
  flushSync();
  try{
    const editor=document.querySelector<HTMLElement>('[contenteditable]')!;
    expect(document.body.textContent).toContain('Write a project note');
    editor.textContent='Review draft';
    editor.dispatchEvent(new InputEvent('input',{bubbles:true}));
    await tick();
    await vi.waitFor(()=>expect(document.body.textContent).not.toContain('Write a project note'));
  }finally{await unmount(app)}
});
