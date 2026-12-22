import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ComponentProps, type ReactElement } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import Preferences from '../Preferences';
import { watchVoiceWorkspace } from './voice-preview';

type Props = ComponentProps<typeof Preferences>;
const channelName = 'orbiter-settings';

// Main owns workspace writes and updater resources. The Settings picker sends
// its selected File by structured clone for validation there. Never send
// chat contents, DOM events or password fields across the window boundary.
export function SettingsHost({ panel, onClose, onVoice, notice }: {
  panel: ReactElement<Props>; onClose: () => void; onVoice: Parameters<typeof watchVoiceWorkspace>[0]; notice: string;
}) {
  const items = useMemo(()=>panel.props.items.map(({type,provider})=>({type,provider})),[panel.props.items]);
  const latest = useRef({ panel, onClose, onVoice, notice, items });
  latest.current = { panel, onClose, onVoice, notice, items };
  const publish = useRef(() => {});
  useEffect(() => {
    const channel = new BroadcastChannel(channelName);
    let previous = '';
    publish.current = () => {
      const { panel, notice, items } = latest.current;
      const state = JSON.stringify({ props: { ...panel.props, items }, notice });
      if (state === previous) return;
      previous = state;
      const actions = Object.keys(panel.props).filter(k => k.startsWith('on'));
      channel.postMessage({ state, actions });
    };
    channel.onmessage = async ({ data }) => {
      if (data.ready) { previous = ''; publish.current(); return; }
      if (data.closed) { latest.current.onClose(); return; }
      if (data.voice) { latest.current.onVoice(data.voice, data.models); return; }
      const action = latest.current.panel.props[data.name as keyof Props];
      if (!data.name?.startsWith('on') || typeof action !== 'function') return;
      try {
        const result = await Reflect.apply(action, undefined, data.args);
        if (data.id) channel.postMessage({ id: data.id, result });
      } catch (error) {
        if (data.id) channel.postMessage({ id: data.id, error: String(error) });
      }
    };
    publish.current();
    return () => channel.close();
  }, []);
  useEffect(() => publish.current());
  return null;
}

export function showSettings() {
  return invoke('show_settings');
}

function SettingsNotice({ message }: { message: string }) {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const toast = ref.current!;
    // Float at the opposite edge from the focused control, including as the
    // settings pane scrolls. Showing a notice never changes the scroll height.
    const position = () => {
      const focus = document.activeElement?.getBoundingClientRect();
      toast.classList.toggle('at-top', !!focus && document.activeElement !== document.body &&
        focus.bottom > window.innerHeight - toast.offsetHeight - 16);
    };
    position();
    document.addEventListener('focusin', position);
    document.addEventListener('scroll', position, true);
    window.addEventListener('resize', position);
    return () => {
      document.removeEventListener('focusin', position);
      document.removeEventListener('scroll', position, true);
      window.removeEventListener('resize', position);
    };
  }, [message]);
  return <div ref={ref} className="toast" role="status">{message}</div>;
}

export function DesktopSettings() {
  const [view, setView] = useState<{props: Props; notice: string}>();
  const [session, reset] = useState(0);
  useEffect(() => {
    const channel = new BroadcastChannel(channelName);
    let seq = 0;
    const pending = new Map<number, {resolve: (value:unknown)=>void; reject: (error:Error)=>void}>();
    channel.onmessage = ({data}) => {
      if (data.id) {
        const request = pending.get(data.id);
        pending.delete(data.id);
        if (data.error) request?.reject(Error(data.error));
        else request?.resolve(data.result);
        return;
      }
      if (!data.state) return;
      const next = JSON.parse(data.state);
      for (const name of data.actions) next.props[name] = (...values: unknown[]) => {
        const args = values.filter(value => !(value && typeof value === 'object' && 'nativeEvent' in value));
        if (name !== 'onResync' && name !== 'onRefresh') return channel.postMessage({name,args});
        return new Promise((resolve,reject) => {
          pending.set(++seq,{resolve,reject});
          channel.postMessage({name,args,id:seq});
        });
      };
      setView(next);
    };
    channel.postMessage({ready:true});
    const stop = watchVoiceWorkspace((voice,models) => channel.postMessage({voice,models}));
    const hidden = listen('settings-hidden', () => {
      setView(v=>v && {...v,props:{...v.props,focus:null}});
      reset(n=>n+1);
      channel.postMessage({closed:true});
    });
    return () => { stop(); channel.close(); void hidden.then(f=>f()); };
  }, []);
  return <div className="desktop-settings">{view && <Preferences key={session} {...view.props}/>}
    {view?.notice && <SettingsNotice message={view.notice}/>}</div>;
}
