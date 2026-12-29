import { SettingsHost, showSettings } from './settings/Desktop';
import { useVoiceDrawer } from './VoiceDrawer';
import { drawerHeight, findSpellings, NO_SAVED_CHATS, nothingNamed, voiceFrame } from './voice-routing.mjs';
import { lazy, Suspense, useEffect, useMemo, useLayoutEffect, useRef, useState, type CSSProperties, type FormEvent, type KeyboardEvent as ReactKeyboardEvent, type MouseEvent as ReactMouseEvent } from 'react';
import { Search, Plus, Folder, ArrowUpRight, Pin, Trash2, X, Settings as SettingsIcon, Command, ChevronRight, MessageSquare, ShieldCheck, ChevronsLeft, ChevronsRight, Minimize2, PanelLeft, PanelRight, Terminal, ArrowLeft, Bot, Clock, ArrowDownAZ } from 'lucide-react';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { availableMonitors, currentMonitor, cursorPosition, getCurrentWindow, LogicalPosition, LogicalSize, PhysicalPosition, primaryMonitor } from '@tauri-apps/api/window';
import { listen } from '@tauri-apps/api/event';
import { accountLabel, accountsOf, appSettings, chatSort, filterApps, inAccount, isBot, launchApps, providers, searchItems, validateChatUrl } from './providers.mjs';
import { canonicalKey, chatsOfShelf, filingMember, shelfByKey, virtualShelves } from './virtual-projects.mjs';
import { decidePrime } from '../browser-extension/prime.js';
import { contextItems, previewContext, releaseContext, toggleContext } from '../browser-extension/index-context.js';
import { chosenRows, findRequest, retyped, spokenFind, type Spoken } from './voice-find.mjs';
import { handOffPrime } from './prime-handoff.mjs';
import ProviderMark from './provider-mark';
import RobotGlyph from './ui/robot-glyph';
import { RAIL_TABS } from './ui/rail';
import { footprint, monitorFootprint, keptClosed, restoreAt } from './footprint.mjs';
import { nextHome, screenKey } from './settings-frame.mjs';
import { RESIZE_GRIPS, resizeDirection } from './resize-grips.mjs';
import { PAIR_BADGE_LABEL, PAIR_BADGE_SECTION, pairBadgeTarget, pairBadgeVisible } from './pair-badge.mjs';
import { frameHeightAfterResize, nativeFrameHeight, panelMounted, shellHeight } from './native-frame.mjs';
import { anchorOf, pillPlace, place, placePill, placeTarget, positionFits, restorePhysical, restorePosition } from './placement.mjs';
import { dismissEscape, escapeStep, filterWantsFocus, findShortcut, focusFilter, searchScopeShortcut } from './focus.mjs';
import { allSearchOpen } from './summon-state.mjs';
import { emptyDetail, listAdd } from './list-offer.mjs';
import { menuActions, menuBox, menuPosition, nextMenuIndex, rowMenu, tabNeighbor } from './row-menu.mjs';
import { countIndex, itemsAfterResync, newlyFiled, writeClipboard } from './preference-groups.mjs';
import { exportIndex, parseBackup, restoreItems, restoreNotice } from './export.mjs';
import { firstRunCue } from './first-run.mjs';
import './first-run.css';
import './settings/routines.css';
import { defaultBrowserOptions, keptDefaultBrowser, launchStatus, openFailure, openingBrowser, openingStatus, withProviderBrowser } from './default-browser.mjs';
import { sourceMap, spokenBrowser } from './source-browser.mjs';
import BrowserMark from './browser-mark';
import { loadData, saveData, openDestination, emptyData, sanitizeData, watchWorkspace, type Data } from './storage';
import { expandPrompt, fillPrompt, findRoutine, readPreviewBook } from './routines.mjs';
import { parseCommand, routeCommand } from './voice-routing.mjs';
import Preferences from './Preferences';
import { consentOf, useVoice, VoiceBars, VoiceRig } from './VoiceChrome';
import { voiceBarLine } from './live-events';
import { watchVoiceWorkspace } from './settings/voice-preview';
import { APP_CHECK_MS, APP_VERSION, UPDATE_INTERVAL_MS, UpdateFeedError, UpdateTimeoutError, explicitUpdateFailure, extensionOffer, fetchUpdateManifest, isMissingUpdaterPlatform, isUpdateTimeout, releaseChannel, timeoutMessage, updateEndpoint, updateFailure, withTimeout } from './updates.mjs';
import type { DockSide, Item } from './types';

// Loaded only when the robot is on, so Three.js is never fetched or parsed when it is off.
const Robot = lazy(() => import('./Robot'));
const native = isTauri();
const mac = /Mac/i.test(navigator.platform || navigator.userAgent);
type View = 'new' | 'find' | 'projects' | 'settings';
const TAB_ICONS: Record<string, typeof Plus> = { new: Plus, find: Search, projects: Folder };
const blank = { title: '', provider: 'claude', url: '', folder: '', note: '', projectId: '' };
const RESIZE_DIRECTIONS = ['East', 'North', 'NorthEast', 'NorthWest', 'South', 'SouthEast', 'SouthWest', 'West'] as const;
type ResizeEdge = (typeof RESIZE_DIRECTIONS)[number];
function startResize(direction: string) {
  const edge = resizeDirection(direction);
  if (edge && (RESIZE_DIRECTIONS as readonly string[]).includes(edge)) void getCurrentWindow().startResizeDragging(edge as ResizeEdge);
}
// Long enough to tell a double-click from a click; only a collapsed robot waits this long.
const DOUBLE_CLICK_MS = 220;
// Half the robot button's width: the drawn robot stays inside the work area while the transparent
// window padding around it may overhang an edge so the robot can sit flush against it.
const ROBOT_REACH = 0.5;
// The native window's vertical padding (.native in styles.css), between its edge and the robot's stage.
const WINDOW_PAD = 8;
/** Two entries are the same when they share an id, or the same link as the same kind of entry. */
const same = (a: Item, b: Item) => a.id === b.id || (!!b.url && a.type === b.type && a.url === b.url);
/** "3 chats and 2 projects", for a notice that may carry either. */
const describeItems = (items: Item[]) => {
  const chats = items.filter(item => item.type === 'chat').length;
  const parts = [
    chats && `${chats} chat${chats === 1 ? '' : 's'}`,
    items.length - chats && `${items.length - chats} project${items.length - chats === 1 ? '' : 's'}`,
  ].filter(Boolean);
  return parts.join(' and ') || 'nothing';
};
type ServiceInfo = { port: number; pairing_seconds: number; paired: { origin: string; label: string; kind?: string; paired_at: number; last_seen: number }[] };
type IndexStatus = { chats: number; projects: number; last_import: number | null };

export default function App() {
  const [data,setData]=useState<Data>(emptyData);
  const voice=useVoice({consent:consentOf(data.settings),onConsent:next=>setData(current=>current.settings.microphoneConsent===next?current:{...current,settings:{...current.settings,microphoneConsent:next}})});
  const [ready,setReady]=useState(false);
  const [view,setView]=useState<View>('new');
  const [query,setQuery]=useState('');
  const [launchPrompt,setLaunchPrompt]=useState('');
  const [filter,setFilter]=useState('all');
  const [account,setAccount]=useState('all');
  const voiceProvider=useRef<string|null>(null);
  const [scope,setScope]=useState<'all'|'chat'|'project'|'bot'>('all');
  // Only the opt-in floating robot has a closed state. Otherwise the window is the rail, docked to a
  // screen edge by src-tauri/src/dock.rs: it is open or hidden, and nothing here sizes or places it.
  const {dockSide,edgeSliver}=data.settings;
  const [caps,setCaps]=useState<{os:string;session?:string;docks?:boolean;layered?:boolean;shortcut_label:string;tray:boolean;shortcut:boolean;move_shortcut?:boolean;move_shortcut_label?:string}|null>(null);
  const floating=data.settings.floatingRobot&&!caps?.layered;
  const [open,setExpanded]=useState(false);
  // Changing the look while the window is up: the robot starts closed. Settled before anything is
  // drawn, so the window is sized for it once.
  const [look,setLook]=useState<boolean|null>(null);
  if(ready&&look!==floating){setLook(floating);if(look!==null)setExpanded(false);}
  const expanded=!floating||open;
  // Escape closes the panel first and leaves the pill up; the next press sets `pillHidden`.
  const [pillHeld,setPillHeld]=useState(false);
  const [pillHidden,setPillHidden]=useState(false);
  const [settle,setSettle]=useState(0);
  const expandedRef=useRef(expanded);expandedRef.current=expanded;
  const floatingRef=useRef(floating);floatingRef.current=floating;
  const [placement,setPlacement]=useState({above:false,shift:0,pill:0});
  const placed=useRef({above:false,shift:0}),clickTimer=useRef<number|undefined>(undefined),home=useRef<{x:number;y:number;shift:number;above:boolean;opened:{x:number;y:number}}|null>(null),lastSet=useRef<{x:number;y:number}|null>(null),lastSize=useRef<{w:number;h:number}|null>(null),holdPlace=useRef(false),holdTimer=useRef<number|undefined>(undefined),placeStamp=useRef(0),sizePass=useRef(0);
  const [modal,setModal]=useState<'chat'|'project'|null>(null);
  const [draft,setDraft]=useState(blank);
  const [error,setError]=useState('');
  const [notice,setNotice]=useState('');
  const [updateOffer,setUpdateOffer]=useState('');
  const [availableUpdate,setAvailableUpdate]=useState('');
  const [extensionNotice,setExtensionNotice]=useState('');
  const [updateError,setUpdateError]=useState('');
  const [updating,setUpdating]=useState(false);
  const declinedUpdate=useRef('');
  const declinedExtension=useRef('');
  const [project,setProject]=useState<Item|null>(null);
  const [shelf,setShelf]=useState<string|null>(null);
  const [shelfMode,setShelfMode]=useState<'tool'|'virtual'>('virtual');
  const [shelfProvider,setShelfProvider]=useState('all');
  const [remove,setRemove]=useState<string|null>(null);
  const [menu,setMenu]=useState<{x:number;y:number;id:string;openIn?:boolean;rows:number}|null>(null);
  const [primePick,setPrimePick]=useState<{item?:Item;provider?:{id:string;url:string}}|null>(null);
  const [savedPrompts,setSavedPrompts]=useState<{id:string;name:string;text:string}[]>([]);
  const routineWait=useRef<(()=>void)|null>(null);
  const routineRunning=useRef(false);
  const driveOpen=useRef(false);
  const [contextIds,setContextIds]=useState<string[]>([]);
  const [pendingContext,setPendingContext]=useState<null|{preview:ReturnType<typeof previewContext>;prompt:string;items:ReturnType<typeof contextItems>;place:(prompt:string)=>Promise<void>}>(null);
  const menuOpener=useRef<HTMLElement|null>(null);
  const menuPopup=useRef<HTMLDivElement>(null);
  const [loadingError,setLoadingError]=useState(false);
  const [busy,setBusy]=useState(false);
  const [fallback,setFallback]=useState('');
  const drag=useRef<{x:number;y:number;moved:boolean}|null>(null);
  const [service,setService]=useState<ServiceInfo|null>(null);
  const [installedBrowsers,setInstalledBrowsers]=useState<string[]>([]);
  const [installedKnown,setInstalledKnown]=useState(false);
  const [sources,setSources]=useState<Record<string,{name:string;profile:string;label:string}>>({});
  const sourcesTold=useRef(false);
  const installSeq=useRef(0);
  const installKnownRef=useRef(false);
  const installTold=useRef(false);
  const [index,setIndex]=useState<IndexStatus|null>(null);
  const [indexError,setIndexError]=useState('');
  const [version,setVersion]=useState(APP_VERSION);
  const [checking,setChecking]=useState(false);
  const [checkedAt,setCheckedAt]=useState(0);
  const [checkNote,setCheckNote]=useState('');
  const [pairing,setPairing]=useState(0);
  const [serviceKnown,setServiceKnown]=useState(!native);
  const [settingsFocus,setSettingsFocus]=useState<{section:string;nonce:number}|null>(null);
  const pairNonce=useRef(0);
  // Window sizes and layout come from src/footprint.mjs, chosen per monitor by the sizing pass.
  const [layout,setLayout]=useState<'normal'|'compact'|'tiny'>('normal');
  // 100vh can stay at the collapsed height after setSize, which leaves the open panel as a sliver.
  const [nativeHeight,setNativeHeight]=useState<number|null>(null);
  const askedHeight=useRef<number|null>(null);
  const [frameHeights,setFrameHeights]=useState({collapsed:0,open:0,settings:0});
  // Set at launch, and again whenever the rail takes the window: the floating robot has yet to be put
  // back where it was left. Until it is, wherever the window stands is not a place to remember.
  const restoring=useRef(true);
  // The robot stage the window is drawn with, as the last sizing pass applied it. After a move to
  // another screen it is not that screen's, and the robot has to be read with the one on screen.
  const drawnStage=useRef<number|null>(null);
  const searchRef=useRef<HTMLTextAreaElement>(null);
  const [spoken,setSpoken]=useState<Spoken|null>(null);
  const editQuery=(next:string)=>{setQuery(next);setSpoken(retyped);};
  const [rankedIds,setRankedIds]=useState<string[]|null>(null);
  const persistQueue=useRef(Promise.resolve());
  const persistFailed=useRef(false);
  /** Entries deleted here since the last successful save; everything else in storage is kept. */
  const removedIds=useRef<string[]>([]);
  const dataRef=useRef(data); dataRef.current=data;
  const onVoice=useRef({open:async(_id:string,_url:string,_prompt:string,_browser:string)=>{},newChat:async(_provider:string,_prompt:string)=>{}});
  const runRoutine=useRef<(name:string)=>Promise<void>>(async()=>{});
  const capsRef=useRef(caps); capsRef.current=caps;
  const hostOs=()=>capsRef.current?.os??(mac?'macos':/Win/i.test(navigator.platform||'')?'windows':'linux');
  const readyRef=useRef(ready); readyRef.current=ready;
  // Web chat only for now. The Claude Code and Codex launcher stays in the native code and in
  // saved projects; showing it again is tracked in issue #5.
  const shown=launchApps(data.settings);
  const filters=filterApps(data.settings, data.items);
  // #31: accounts show only where a provider has two or more to tell apart. A choice that the list no longer offers is not applied, so no filter is ever in force without its chip.
  const accounts=useMemo(()=>filter==='all'?[]:accountsOf(data.items,filter),[data.items,filter]);
  const splitProviders=useMemo(()=>new Set(providers.filter(p=>accountsOf(data.items,p.id).length).map(p=>p.id)),[data.items]);
  const accountInUse=accounts.some(entry=>entry.id===account)?account:'all';
  const accountOf=(item:Item)=>splitProviders.has(item.provider)?accountLabel(item.accountId??''):undefined;
  useEffect(()=>{setAccount('all');},[filter]);
  const chosen=appSettings(data.settings).defaultApp;
  useEffect(()=>{
    if(!modal&&!remove)return;
    const previous=document.activeElement as HTMLElement|null;
    const trap=(event:KeyboardEvent)=>{
      if(event.key!=='Tab')return;
      const dialog=document.querySelector<HTMLElement>('[role="dialog"]');
      const controls=dialog?.querySelectorAll<HTMLElement>('button:not([disabled]),input:not([disabled]),select:not([disabled]),[tabindex="0"]');
      if(!controls?.length)return;
      const first=controls[0],last=controls[controls.length-1];
      if(event.shiftKey&&document.activeElement===first){event.preventDefault();last.focus();}
      else if(!event.shiftKey&&document.activeElement===last){event.preventDefault();first.focus();}
    };
    document.addEventListener('keydown',trap);
    return()=>{document.removeEventListener('keydown',trap);previous?.focus();};
  },[modal,remove]);
  const closeRowMenu=(restore:boolean)=>{
    const opener=menuOpener.current;
    menuOpener.current=null;
    setMenu(null);
    if(restore)opener?.focus();
  };
  const closeMenuRef=useRef(closeRowMenu);closeMenuRef.current=closeRowMenu;
  useEffect(()=>{
    if(!menu)return;
    const close=()=>closeMenuRef.current(false);
    const onKey=(event:KeyboardEvent)=>{if(event.key==='Escape'){event.preventDefault();event.stopPropagation();closeMenuRef.current(true);}};
    const place=()=>setMenu(current=>{
      if(!current)return current;
      const box=menuBox(current.rows,window.innerHeight);
      const at=menuPosition(current.x,current.y,window.innerWidth,window.innerHeight,box.width,box.height);
      if(at.x===current.x&&at.y===current.y)return current;
      return {...current,...at};
    });
    window.addEventListener('mousedown',close);
    window.addEventListener('keydown',onKey,true);
    window.addEventListener('resize',place);
    return()=>{window.removeEventListener('mousedown',close);window.removeEventListener('keydown',onKey,true);window.removeEventListener('resize',place);};
  },[menu]);
  useEffect(()=>{
    if(!menu)return;
    const root=menuPopup.current;
    const target=menu.openIn
      ?root?.querySelector<HTMLButtonElement>('[data-choice]')
      :root?.querySelector<HTMLButtonElement>('[role="menuitem"]:not(:disabled)');
    target?.focus({preventScroll:true});
    target?.scrollIntoView({block:'nearest'});
  },[menu?.id,menu?.openIn]);
  useEffect(()=>{loadData().then(value=>{setData(value);setReady(true);}).catch(()=>{setLoadingError(true);setNotice('Could not read saved data. Reload to try again; saving is paused.');});},[]);
  useEffect(()=>watchVoiceWorkspace((voice,models)=>setData(current=>{
    if(JSON.stringify(current.settings.voice)===JSON.stringify(voice)&&JSON.stringify(current.settings.models)===JSON.stringify(models))return current;
    return {...current,settings:{...current.settings,voice,models}};
  })),[]);
  useEffect(()=>{
    if(!ready)return;
    return watchWorkspace(change=>{
      if(!change.settings)return;
      setData(current=>sanitizeData({items:current.items,settings:{...current.settings,...change.settings}}));
    });
  },[ready]);
  useEffect(()=>{
    if(!ready) return;
    // The freshest state is saved, not the one captured when this effect was queued, so a save
    // that lands after the service wrote still carries everything this window knows about.
    persistQueue.current=persistQueue.current.catch(()=>{}).then(async()=>{
      const removed=removedIds.current;
      removedIds.current=[];
      try{await saveData(dataRef.current,removed);persistFailed.current=false;}
      catch(failure){persistFailed.current=true;removedIds.current=[...removed,...removedIds.current];throw failure;}
    }).catch(()=>setNotice('Your change could not be saved. Export a backup before closing.'));
  },[data,ready]);
  useEffect(()=>{
    if(!notice) return;
    const timer=setTimeout(()=>{setNotice('');setFallback('');},fallback?12000:6000); return()=>clearTimeout(timer);
  },[notice,fallback]);
  useEffect(()=>{if(native)void invoke<typeof caps>('capabilities').then(setCaps).catch(()=>{});},[]);
  const uiRef=useRef({modal:null as 'chat'|'project'|null,remove:null as string|null,project:null as Item|string|null,query:'',expanded:false,view:'new' as View,pillHeld:false,pillHidden:false});
  uiRef.current={modal,remove,project:project||shelf,query,expanded,view,pillHeld,pillHidden};
  // Set while the window is up only because the microphone came on.
  const cameForVoice=useRef(false);
  const showFound=(words:string,provider:string,target:typeof scope,prompt='',ids:string[]=[],browser='')=>{
    cameForVoice.current=false;
    voiceProvider.current=provider;
    setSpoken(spokenFind({provider,scope:target,prompt,ids,browser}));
    setQuery(words);setFilter(provider);setScope(target);
    setProject(null);setShelf(null);setView(target==='project'?'projects':'find');setExpanded(true);
  };
  const drawer=useVoiceDrawer({query,filter,preferred:data.settings.defaultApp},()=>setExpanded(true),(target,words,provider,onlyAName,strict)=>{
    if(!data.items.length)setNotice(NO_SAVED_CHATS);
    const tries=findSpellings(words,target,strict);
    const match=tries.find(next=>searchItems(data.items,next.query,provider,next.scope).length);
    if(!match&&onlyAName&&data.items.length)setNotice(nothingNamed(words));
    const found=match??tries[0];
    showFound(found.query,provider,found.scope);
  },message=>{setExpanded(true);setNotice(message);});
  driveOpen.current=drawer.mode==='Drive';
  const capturing=['arming','listening','transcribing'].includes(voice.view.phase);
  // Live words stay in this row even when Guide is open; 32 px was only the drawer label.
  const rowHeight=capturing||drawer.clarify?52:drawer.mode?32:0;
  const extraHeight=drawerHeight(floating,!!drawer.mode);
  const capturingRef=useRef(false);
  capturingRef.current=capturing;
  const transientHeight=useRef(0);
  transientHeight.current=extraHeight;
  // Every Stop also stops Drive, whose last word is which steps already ran. The drawer stays for it.
  const hideWindow=(away:'collapse'|'hide'|'back')=>{if(native)void invoke('hide_window',{away}).catch(error=>setNotice(`Could not hide Orbiter: ${error instanceof Error?error.message:String(error)}`));};
  /** Puts the panel away: down to the robot when it floats, down to the edge handle when it is docked. */
  const collapse=()=>{if(floatingRef.current)setExpanded(false);else hideWindow('collapse');};
  voice.onStop.current=()=>{
    if(drawer.busy)return;
    if(drawer.mode)setExpanded(false);
    drawer.close();
  };
  // The summon opens Find, which an open drawer would sit on. Drive at work keeps its drawer: the
  // approval it waits for, and what it has done, are only shown there.
  const onSummon=useRef(()=>{});
  onSummon.current=()=>{if(drawer.mode&&!drawer.busy)drawer.close();};
  const leaveDrawer=()=>{setExpanded(false);drawer.close();voice.stop();};
  voice.onExpand.current=()=>drawer.show('Guide');
  useEffect(()=>{
    if(!expanded&&drawer.mode)leaveDrawer();
  },[expanded,drawer.mode]);
  const seenEscape=useRef(-1);
  const onEscapeRef=useRef<(event:KeyboardEvent)=>void>(()=>{});
  onEscapeRef.current=(event)=>{
    // The search field and the window listener both call this. The second one must not take the next level.
    if(!dismissEscape(event)||seenEscape.current===event.timeStamp)return;
    seenEscape.current=event.timeStamp;
    if(drawer.mode)return;
    const ui=uiRef.current;
    const companion=document.querySelector('.companion');
    const step=escapeStep({
      modal:!!ui.modal,remove:!!ui.remove,project:!!ui.project,
      searchOpen:ui.expanded&&!ui.project&&(ui.view==='find'||ui.view==='projects'),
      query:ui.query,panelOpen:ui.expanded,held:ui.pillHeld,hidden:ui.pillHidden,
      native:!!companion?.closest('.app.native'),
      hovered:!!companion?.matches(':hover'),
      focused:!!companion?.querySelector('.pill')?.matches(':focus-within'),
    });
    if(step.action==='none')return;
    event.preventDefault();
    event.stopPropagation();
    setPillHeld(step.state.held);
    setPillHidden(step.state.hidden);
    if(step.action==='close-modal')setModal(null);
    else if(step.action==='close-remove')setRemove(null);
    else if(step.action==='close-project'){setProject(null);setShelf(null);}
    else if(step.action==='clear-search')editQuery('');
    else if(step.action==='hide-search')collapse();
    else if(step.action==='hide-pill'){
      const active=document.activeElement;
      if(active instanceof HTMLElement&&active.closest('.pill'))companion?.querySelector<HTMLElement>('.robot-button')?.focus({preventScroll:true});
    }
  };
  useEffect(()=>{
    // Bubble, not capture: the row menu's capture listener closes the menu and stops this.
    // A press inside the search field bubbles here and takes the same steps.
    const key=(e:KeyboardEvent)=>{
      const ui=uiRef.current;
      const scopeKey=searchScopeShortcut(e,!!(ui.modal||ui.remove));
      if(scopeKey){e.preventDefault();setScope(scopeKey);setExpanded(true);setProject(null);setShelf(null);setView(scopeKey==='project'?'projects':'find');setTimeout(()=>focusFilter(searchRef.current),30);return;}
      if(findShortcut(e,!!(ui.modal||ui.remove))){e.preventDefault();setScope('all');setExpanded(true);setView('find');setTimeout(()=>focusFilter(searchRef.current),30);return;}
      if(e.key==='Escape')onEscapeRef.current(e);
    };
    window.addEventListener('keydown',key);
    return()=>window.removeEventListener('keydown',key);
  },[]);
  // Opening drops the hold, so a click that closes the panel hides the pill. Escape sets the hold itself.
  useEffect(()=>{
    if(!expanded)return;
    setPillHeld(false);
    setPillHidden(false);
  },[expanded]);
  const resizing=useRef(false);
  const [desktopOpen,setDesktopOpen]=useState(false);
  const openDesktop=()=>{
    setDesktopOpen(true);
    void showSettings().catch(()=>{setDesktopOpen(false);setNotice('Could not open Settings.');});
  };
  useEffect(()=>{
    if(!native||!ready||dataRef.current.items.length||localStorage.getItem('orbiter.wizard.seen'))return;
    localStorage.setItem('orbiter.wizard.seen','true');
    openDesktop();
  },[native,ready]);
  useEffect(()=>{
    const shortcut=(event:KeyboardEvent)=>{
      if(event.defaultPrevented||event.isComposing||event.repeat||event.key!==','||
        !(event.ctrlKey||event.metaKey)||event.altKey||event.shiftKey||
        document.querySelector('[role="dialog"]:not(.voice-consent), [role="menu"]'))return;
      event.preventDefault();
      if(native)openDesktop();
      else {setView('settings');setExpanded(true);setProject(null);setShelf(null);setFilter('all');}
    };
    window.addEventListener('keydown',shortcut);
    return()=>window.removeEventListener('keydown',shortcut);
  },[native]);
  const settingsOpen=expanded&&view==='settings';
  // Paint the open height in the same turn as the expand. The sizing pass is async, and a
  // collapsed shell height leaves the new panel as a sliver until that pass finishes.
  useLayoutEffect(()=>{
    if(!native)return;
    const heights=frameHeights;
    const base=!expanded?heights.collapsed:settingsOpen?(heights.settings||heights.open):heights.open;
    const target=base && base+extraHeight;
    if(!target)return;
    askedHeight.current=target;
    setNativeHeight(target);
  },[expanded,settingsOpen,frameHeights,extraHeight]);
  // Hidden, a window reports the size it was last drawn at, not the one it was last given.
  const sizeNow=async(scale:number)=>{
    const w=getCurrentWindow(),given=lastSize.current;
    if(given&&(!await w.isVisible()||await w.isMinimized()))return {width:given.w,height:given.h};
    const {width,height}=(await w.outerSize()).toLogical(scale);
    return {width,height};
  };
  // Launch and a return to the floating robot use a remembered place. A later show only moves the
  // window when that place is no longer on a monitor — hide and show already keeps a position the
  // window manager still has. Says whether it moved, for the caller to size it for that screen.
  const drawnNow=(size:{width:number;height:number})=>({width:size.width,height:size.height,stage:drawnStage.current??footprint({workWidth:0,workHeight:0}).stage,...placed.current});
  const comeBack=async(saved:{x?:number;y?:number}|null,stale=()=>false)=>{
    const w=getCurrentWindow();
    const found=await availableMonitors();
    const list=found.map(monitor=>{
      const scale=monitor.scaleFactor||1;
      const area=monitor.workArea;
      const fit=monitorFootprint(monitor,!!dataRef.current.settings.robot);
      return {fit,shape:fit.collapsed,left:area.position.x/scale,top:area.position.y/scale,right:(area.position.x+area.size.width)/scale,bottom:(area.position.y+area.size.height)/scale,scale};
    });
    if(!list.length)return false;
    const scale=await w.scaleFactor();
    const size=await sizeNow(scale);
    const {windowPhysicalX,windowPhysicalY}=dataRef.current.settings;
    const os=hostOs();
    if(os==='windows'&&Number.isFinite(windowPhysicalX)&&Number.isFinite(windowPhysicalY)){
      const physical=found.map(monitor=>({
        scale:monitor.scaleFactor||1,
        bounds:{x:monitor.position.x,y:monitor.position.y,width:monitor.size.width,height:monitor.size.height},
        work:{x:monitor.workArea.position.x,y:monitor.workArea.position.y,width:monitor.workArea.size.width,height:monitor.workArea.size.height},
      }));
      const corner={x:windowPhysicalX as number,y:windowPhysicalY as number};
      for(const [index,host] of physical.entries()){
        const {fit,shape}=list[index];
        const back=restorePhysical({saved:corner,monitors:[host],...shape});
        if(!back)continue;
        const saved={x:back.x/host.scale,y:back.y/host.scale};
        const to=restoreAt({saved,fit,current:drawnNow(size),pad:WINDOW_PAD,top:list[index].top});
        const at=await w.outerPosition();
        if(Math.abs(at.x-to.x*host.scale)<2&&Math.abs(at.y-to.y*host.scale)<2||stale())return false;
        holdPlace.current=true;
        window.clearTimeout(holdTimer.current);
        holdTimer.current=window.setTimeout(()=>{holdPlace.current=false;},700);
        lastSet.current=to;
        await w.setPosition(new PhysicalPosition(Math.round(to.x*host.scale),Math.round(to.y*host.scale)));
        return true;
      }
    }
    let pointer: {x:number;y:number}|null=null;
    try{
      const cursor=await cursorPosition();
      const host=list.find(area=>cursor.x/area.scale>=area.left&&cursor.x/area.scale<area.right&&cursor.y/area.scale>=area.top&&cursor.y/area.scale<area.bottom)||list[0];
      pointer={x:cursor.x/host.scale,y:cursor.y/host.scale};
    }catch{pointer=null;}
    const host=saved&&list.find(area=>positionFits([area],saved.x,saved.y,area.shape.width,area.shape.height));
    const shape=host?.shape??size;
    const next=restorePosition({saved:host?saved:null,monitors:list,pointer,width:shape.width,height:shape.height});
    if(!next)return false;
    const to=!host||next.centred?next:restoreAt({saved:next,fit:host.fit,current:drawnNow(size),pad:WINDOW_PAD,top:host.top});
    const at=(await w.outerPosition()).toLogical(scale);
    if(Math.abs(at.x-to.x)<2&&Math.abs(at.y-to.y)<2||stale())return false;
    await w.setPosition(new LogicalPosition(to.x,to.y));
    lastSet.current={x:to.x,y:to.y};
    return true;
  };
  const savedNow=()=>{
    const {windowX,windowY}=dataRef.current.settings;
    return Number.isFinite(windowX)&&Number.isFinite(windowY)?{x:windowX,y:windowY}:null;
  };
  // Whatever overtakes this on the way, a newer pass or the rail, leaves it to be done again.
  const standWhereLeft=async(stale:()=>boolean)=>{
    let moved=false;
    try{moved=await comeBack(savedNow(),stale);}catch{setNotice('Could not place the companion.');}
    if(stale())return;
    restoring.current=false;
    // The move listener skips moves made here, so size for the screen it landed on explicitly.
    if(moved)setSettle(n=>n+1);
    // The window starts hidden and waits to be called. Only the floating robot is asked to be there.
    void invoke('reveal_pill').catch(error=>setNotice(`Could not show Orbiter: ${String(error)}`));
  };
  useEffect(()=>{
    // The saved settings say which of the two windows this is, so nothing is sized before them.
    if(!native||!(ready||loadingError))return;
    if(!floating){
      // Ends a pass still running for the robot, and forgets where the robot was.
      sizePass.current+=1;
      home.current=lastSet.current=lastSize.current=drawnStage.current=null;
      placed.current={above:false,shift:0};
      setPlacement({above:false,shift:0,pill:0});
      setLayout('compact');
      restoring.current=true;
      return;
    }
    // A newer pass invalidates this one. Strict mode runs the effect twice; the first must not
    // setSize after the second has already chosen a frame.

    const pass=++sizePass.current;
    void (async()=>{
      const w=getCurrentWindow();
      const stamp=placeStamp.current;
      const stale=()=>sizePass.current!==pass||placeStamp.current!==stamp;
      try{
        // A window opened taller than the screen is maximised by KWin and others, and a maximised
        // window ignores every setSize after it. Start collapsed (tauri.conf.json), and undo it anyway.
        if(await w.isMaximized())await w.unmaximize();
        if(stale())return;
        const m=await currentMonitor()??await primaryMonitor();
        const s=m?.scaleFactor??1;
        const area=m?{width:m.workArea.size.width/s,height:m.workArea.size.height/s}:null;
        const fit=monitorFootprint(m,!!data.settings.robot);
        setLayout(fit.layout);
        const before=await sizeNow(s);
        // A window that is not on screen reports where it was last drawn, not where it was last put.
        const shown=await w.isVisible()&&!await w.isMinimized();
        const p=!shown&&lastSet.current?lastSet.current:(await w.outerPosition()).toLogical(s);
        if(stale())return;
        setFrameHeights(current=>{
          const next={collapsed:fit.collapsed.height,open:fit.open.height,settings:fit.open.height};
          return current.collapsed===next.collapsed&&current.open===next.open&&current.settings===next.settings?current:next;
        });
        const chosen=!expanded?fit.collapsed:fit.open;
        const {width,height}=voiceFrame(chosen,extraHeight,area?.height);
        if(!m||!area){if(!stale()){const frameHeight=nativeFrameHeight(height,null);askedHeight.current=frameHeight;setNativeHeight(frameHeight);await w.setSize(new LogicalSize(width,height));}return;}
        const a=m.workArea,left=a.position.x/s,top=a.position.y/s;
        const stageHeight=fit.stage;
        const reach=(document.querySelector<HTMLElement>('.robot-button')?.offsetWidth||width)*ROBOT_REACH;
        const bounds={left,top,right:left+area.width,bottom:top+area.height};
        // Anchored on the robot rather than the window, so opening and closing never moves it: the
        // panel opens below or above, and the robot slides sideways instead of off a screen edge.
        const drawn=drawnStage.current??stageHeight;
        const anchor=anchorOf({x:p.x,y:p.y,width:before.width,height:before.height,stage:drawn,pad:WINDOW_PAD,...placed.current});
        drawnStage.current=stageHeight;
        // Closing returns to exactly where the robot was put, unless the window was dragged while open.
        const back=!extraHeight&&!expanded&&home.current&&Math.abs(p.x-home.current.opened.x)<2&&Math.abs(p.y-home.current.opened.y)<2?home.current:null;
        const next=back?{x:back.x,y:back.y,above:back.above,shift:back.shift,height}:place({anchor,pad:WINDOW_PAD,width,height,minHeight:height,stage:stageHeight,expanded,preferAbove:true,area:bounds,reach});
        // What the window already is, judged by what it was last asked for rather than by what it
        // reports: GTK counts the invisible resize border in `outerSize` and not in `setSize`, so a
        // window given the size it already has reports a different one, is resized again, and is
        // nudged by the difference — which fires onMoved, which schedules the next pass, for ever.
        // A pass with nothing to change must therefore touch neither the size nor the position.
        const sized=!!lastSize.current&&lastSize.current.w===width&&lastSize.current.h===next.height;
        const positioned=Math.abs(p.x-next.x)<2&&Math.abs(p.y-next.y)<2;
        const settled=sized&&positioned&&next.above===placed.current.above&&next.shift===placed.current.shift;
        const moved=!!home.current&&(Math.abs(p.x-home.current.opened.x)>=2||Math.abs(p.y-home.current.opened.y)>=2);
        const kept=moved?keptClosed({window:{x:p.x,y:p.y,width:before.width,height:before.height},drawn,shift:placed.current.shift,above:placed.current.above,fit,area:bounds,pad:WINDOW_PAD,reach}):null;
        home.current=nextHome({expanded,home:home.current,here:{x:p.x,y:p.y,shift:placed.current.shift,above:placed.current.above},opened:{x:next.x,y:next.y},kept});
        const limit=Math.max(0,width/2-fit.pillHalf);
        placed.current={above:next.above,shift:next.shift};
        setPlacement({...placed.current,pill:Math.max(-limit,Math.min(next.shift,limit))});
        lastSet.current={x:next.x,y:next.y};lastSize.current={w:width,h:next.height};
        // Apply the asked height before the window finishes growing, so the panel is not laid out
        // against the collapsed viewport.
        if(!stale()){const frameHeight=nativeFrameHeight(next.height,null);askedHeight.current=frameHeight;setNativeHeight(frameHeight);}
        if(settled||stale())return;
        if(sized){if(!positioned)await w.setPosition(new LogicalPosition(next.x,next.y));}
        // The window manager keeps a window inside the screen by the size it last saw, so a window that
        // is still tall when moved low gets pushed back up: shrink, wait for the size to land, then move.
        // A shortcut during that wait has already moved the pill; this pass must not put it back.
        else if(next.height<before.height){
          await w.setSize(new LogicalSize(width,next.height));
          for(let i=0;i<15&&!stale()&&Math.abs((await w.outerSize()).toLogical(s).height-next.height)>1;i++)await new Promise(r=>setTimeout(r,16));
          if(stale())return;
          await w.setPosition(new LogicalPosition(next.x,next.y));
        }
        else{await w.setPosition(new LogicalPosition(next.x,next.y));if(stale())return;await w.setSize(new LogicalSize(width,next.height));}
        // Remember the collapsed robot, which is the place a later launch should come back to.
        // On Windows the logical value is not enough: restore multiplies it by whichever screen
        // the window starts on, so the physical corner is remembered beside it.
        if(!extraHeight&&!expanded&&readyRef.current&&!restoring.current&&!stale()){
          const physical=hostOs()==='windows'?{windowPhysicalX:Math.round(next.x*s),windowPhysicalY:Math.round(next.y*s)}:null;
          setData(d=>{
            const same=d.settings.windowX===next.x&&d.settings.windowY===next.y&&(!physical||(d.settings.windowPhysicalX===physical.windowPhysicalX&&d.settings.windowPhysicalY===physical.windowPhysicalY));
            return same?d:{...d,settings:{...d.settings,windowX:next.x,windowY:next.y,...physical}};
          });
        }
      }catch{setNotice('Could not resize the companion.');}
      // The remembered top-left is that of the closed window, whose width is per monitor, so it only
      // means the same robot once the window has been sized.
      finally{if(restoring.current&&readyRef.current&&!stale())await standWhereLeft(stale);}
    })();
  },[expanded,floating,data.settings.robot,settle,settingsOpen,extraHeight,ready,loadingError]);
  useEffect(()=>{
    if(!native)return;
    // A grip drag changes the window without a sizing pass. The shell follows the inner height,
    // unless that height is still the collapsed viewport after an open was asked for.
    let timer: number;
    const sync=()=>{
      if(resizing.current){
        const wasOpen=expandedRef.current;
        clearTimeout(timer);
        timer=window.setTimeout(async()=>{
          resizing.current=false;
          if(wasOpen!==expandedRef.current)return;
          const m=await currentMonitor();
          if(!m||wasOpen!==expandedRef.current)return;
          const {width,height}=(await getCurrentWindow().innerSize()).toLogical(m.scaleFactor);
          if(wasOpen!==expandedRef.current)return;
          localStorage.setItem(screenKey(m,wasOpen?'open':'collapsed'),JSON.stringify({width,height:height-transientHeight.current}));
          lastSize.current={w:width,h:height};
          // The stage follows the new size now, in place, so the rows are there without a reopen.
          if(wasOpen){const fit=monitorFootprint(m,!!dataRef.current.settings.robot);setLayout(fit.layout);drawnStage.current=fit.stage;}
        },180);
      }
      const next=frameHeightAfterResize({asked:askedHeight.current,inner:window.innerHeight,expanded:expandedRef.current});
      if(next)setNativeHeight(next);
    };
    sync();
    window.addEventListener('resize',sync);
    return()=>{clearTimeout(timer);window.removeEventListener('resize',sync);};
  },[]);
  useEffect(()=>{
    if(!native)return;
    // After the user drags a closed robot, re-check whether its pill still fits below it. Moves this
    // component made itself are ignored, so placing the window never feeds back into another pass.
    let timer:number|undefined;
    const moved=getCurrentWindow().onMoved(({payload})=>{window.clearTimeout(timer);timer=window.setTimeout(async()=>{
      if(!floatingRef.current||expandedRef.current)return;
      const w=getCurrentWindow();
      // Windows parks a minimised window at -32000 and says it moved there.
      if(!readyRef.current||restoring.current||await w.isMinimized()||!await w.isVisible())return;
      const q=payload.toLogical(await w.scaleFactor()),l=lastSet.current;
      // The shortcut's own report can disagree by a few pixels on GTK. A drag in the same moment
      // does not: it leaves the place the shortcut asked for. Only the near echo is dropped.
      if(holdPlace.current&&l&&Math.abs(q.x-l.x)<8&&Math.abs(q.y-l.y)<8)return;
      if(!l||Math.abs(q.x-l.x)>=2||Math.abs(q.y-l.y)>=2){const physical=hostOs()==='windows'?{windowPhysicalX:payload.x,windowPhysicalY:payload.y}:null;setSettle(n=>n+1);setData(d=>({...d,settings:{...d.settings,windowX:q.x,windowY:q.y,...physical}}));}
    },250);});
    return()=>{window.clearTimeout(timer);void moved.then(stop=>stop());};
  },[]);
  useEffect(()=>{
    if(!native||!ready)return;
    const w=getCurrentWindow();
    let stopFocus:(()=>void)|undefined;
    const monitors=async()=>{
      const found=await availableMonitors();
      return found.map(monitor=>{
        const scale=monitor.scaleFactor||1;
        const area=monitor.workArea;
        return {left:area.position.x/scale,top:area.position.y/scale,right:(area.position.x+area.size.width)/scale,bottom:(area.position.y+area.size.height)/scale,scale};
      });
    };
    void w.onFocusChanged(({payload:focused})=>{
      if(!focused||holdPlace.current||restoring.current||!floatingRef.current)return;
      // A window that was up before the microphone came on stays where the user put it (#377).
      if(capturingRef.current&&!cameForVoice.current)return;
      void (async()=>{
        const list=await monitors();
        const scale=await w.scaleFactor();
        const size=(await w.outerSize()).toLogical(scale);
        const at=(await w.outerPosition()).toLogical(scale);
        if(positionFits(list,at.x,at.y,size.width,size.height))return;
        if(await comeBack(null))setSettle(n=>n+1);
      })().catch(()=>setNotice('Could not place the companion.'));
    }).then(unlisten=>{stopFocus=unlisten;});
    return()=>{stopFocus?.();};
  },[ready]);
  useEffect(()=>{
    if(!native)return;
    const w=getCurrentWindow();
    const move=async()=>{
      if(!floatingRef.current)return;
      if(!readyRef.current){setNotice('Orbiter is still opening, so the window stayed put. Press the shortcut again.');return;}
      placeStamp.current+=1;
      const os=hostOs();
      const wayland=capsRef.current?.session==='wayland';
      let pointer:{x:number;y:number}|null=null;
      let pointerScale:number|null=os==='windows'?null:1;
      const reported=await invoke<{x:number;y:number;points:boolean}|null>('screen_pointer').catch(()=>null);
      if(reported&&Number.isFinite(reported.x)&&Number.isFinite(reported.y)){
        pointer={x:reported.x,y:reported.y};
        pointerScale=os==='windows'?null:reported.points?1:((await primaryMonitor())?.scaleFactor||1);
      }else if(!wayland){
        try{
          const cursor=await cursorPosition();
          if(Number.isFinite(cursor.x)&&Number.isFinite(cursor.y)){
            pointer={x:cursor.x,y:cursor.y};
            pointerScale=os==='windows'?null:((await primaryMonitor())?.scaleFactor||1);
          }
        }catch{pointer=null;}
      }
      let focus:{x:number;y:number}|null=null;
      if(!pointer){
        const at=await invoke<{x:number;y:number;points:boolean}|null>('focused_point').catch(()=>null);
        if(at&&Number.isFinite(at.x)&&Number.isFinite(at.y)){
          focus={x:at.x,y:at.y};
          if(os!=='windows')pointerScale=at.points?1:((await primaryMonitor())?.scaleFactor||1);
        }
      }
      const found=await availableMonitors();
      const monitors=found.map(monitor=>({
        scale:monitor.scaleFactor||1,
        work:{x:monitor.workArea.position.x,y:monitor.workArea.position.y,width:monitor.workArea.size.width,height:monitor.workArea.size.height},
        bounds:{x:monitor.position.x,y:monitor.position.y,width:monitor.size.width,height:monitor.size.height},
      }));
      const scale=await w.scaleFactor();
      const outer=(await w.outerSize()).toLogical(scale);
      let anchor={x:outer.width/2,y:outer.height/2};
      const pillEl=document.querySelector('.pill');
      if(pillEl){
        const rect=pillEl.getBoundingClientRect();
        if(rect.width>0&&rect.height>0){
          try{
            const inner=(await w.innerSize()).toLogical(scale);
            anchor={x:Math.max(0,(outer.width-inner.width)/2)+rect.left+rect.width/2,y:Math.max(0,(outer.height-inner.height)/2)+rect.top+rect.height/2};
          }catch{anchor={x:rect.left+rect.width/2,y:rect.top+rect.height/2};}
        }
      }
      const chosen=pillPlace(dataRef.current.settings.pillPlace);
      const next=placePill({place:chosen,monitors,pointer,focus,window:{width:outer.width,height:outer.height},anchor,pointerScale,macosBounds:os==='macos'});
      if(!next){
        setNotice(wayland&&!pointer
          ?'On this Wayland session the cursor position is not available, so the window stayed put.'
          :chosen==='cursor'&&!pointer
            ?'Could not read the cursor, so the window stayed put.'
            :'Could not tell which screen is active, so the window stayed put.');
        return;
      }
      const target=placeTarget(next,os);
      if(!target)return;
      window.clearTimeout(holdTimer.current);
      holdPlace.current=true;
      holdTimer.current=window.setTimeout(()=>{holdPlace.current=false;},700);
      await w.setPosition(target.physical?new PhysicalPosition(target.x,target.y):new LogicalPosition(target.x,target.y));
      lastSet.current={x:next.logicalX,y:next.logicalY};
      // Launch reads the collapsed robot. An open panel is taller, and quitting from the tray
      // never collapses it, so the remembered place is the collapsed window that keeps this robot.
      const robotOn=dataRef.current.settings.robot!==false;
      // Sized for the screen it is moving to, which may not be the one it was sized on.
      const fit=monitorFootprint(found[next.monitorIndex],robotOn);
      const stage=fit.stage;
      // The robot is read with the stage it is drawn with; the destination's sizes only place the
      // closed window around it. Closed or open, what is remembered is that closed window.
      const kept=keptClosed({window:{x:next.logicalX,y:next.logicalY,width:outer.width,height:outer.height},drawn:drawnStage.current??stage,shift:placed.current.shift,above:placed.current.above,fit,area:next.area,pad:WINDOW_PAD,reach:(document.querySelector<HTMLElement>('.robot-button')?.offsetWidth||outer.width)*ROBOT_REACH});
      // Closing an open panel returns to this closed window, not to where it was opened on the old screen.
      home.current=expandedRef.current?{x:kept.x,y:kept.y,shift:kept.shift,above:kept.above,opened:{x:next.logicalX,y:next.logicalY}}:null;
      const physical=os==='windows'?{windowPhysicalX:Math.round(kept.x*next.scale),windowPhysicalY:Math.round(kept.y*next.scale)}:null;
      setData(d=>d.settings.windowX===kept.x&&d.settings.windowY===kept.y&&(!physical||(d.settings.windowPhysicalX===physical.windowPhysicalX&&d.settings.windowPhysicalY===physical.windowPhysicalY))?d:{...d,settings:{...d.settings,windowX:kept.x,windowY:kept.y,...physical}});
      if(next.fellBack)setNotice('Could not read the cursor, so the window went to the center of that screen.');
      // The move listener skips this move, and the screen it landed on may want another size or layout.
      setSettle(n=>n+1);
      // Show and unminimize are not granted to the webview. The native side reveals a window
      // the tray hid, without opening the panel. A reveal failure leaves the new position.
      await invoke('reveal_pill').catch(error=>setNotice(`Orbiter was moved, but it could not be shown: ${error instanceof Error?error.message:String(error)}`));
    };
    const subscription=listen('move-pill',()=>{void move().catch(error=>setNotice(`Could not move Orbiter: ${error instanceof Error?error.message:String(error)}`));});
    return()=>{window.clearTimeout(holdTimer.current);holdPlace.current=false;void subscription.then(unlisten=>unlisten());};
  },[]);
  useEffect(()=>{
    if(!native)return;
    const subscription=listen('open-launcher',()=>{onSummon.current();setExpanded(true);setView('find');setScope('all');setProject(null);setShelf(null);setTimeout(()=>focusFilter(searchRef.current),60);});
    const settle=()=>{routineWait.current?.();routineWait.current=null;};
    const found=listen<{query?:string;provider?:string|null;scope?:typeof scope;prompt?:string;ids?:string[];browser?:string|null}>('voice-find',({payload})=>{
      drawer.close();
      showFound(payload.query||'',payload.provider||'all',payload.scope||'all',payload.prompt,payload.ids,payload.browser||'');
      if(payload.browser)setNotice(`Nothing is open yet. Choose the one to open in ${payload.browser}.`);
      setTimeout(()=>focusFilter(searchRef.current),60);
      settle();
    });
    const opened=listen<{id?:string;url?:string;prompt?:string;browser?:string|null}>('voice-open',({payload})=>{
      if(!payload.url){settle();return;}
      void Promise.resolve(onVoice.current.open(payload.id||'',payload.url,payload.prompt||'',payload.browser||'')).finally(settle);
    });
    const started=listen<{provider?:string|null;prompt?:string}>('voice-new-chat',({payload})=>{
      void Promise.resolve(onVoice.current.newChat(payload.provider||'',payload.prompt||'')).finally(settle);
    });
    const placed=listen<{report?:string}>('prime-result',event=>{if(event.payload.report)setNotice(event.payload.report);});
    const routine=listen<string>('routine-run',({payload})=>{void runRoutine.current(payload);});
    return()=>{void subscription.then(unlisten=>unlisten());void found.then(unlisten=>unlisten());void opened.then(unlisten=>unlisten());void started.then(unlisten=>unlisten());void placed.then(unlisten=>unlisten());void routine.then(unlisten=>unlisten());};
  },[]);
  // Principle 8: the microphone is never live without its indicator on screen, and the chord works
  // while the window is hidden. A window that came up only for that goes away with it, unless there
  // is now something in it to read.
  const live=['arming','listening','transcribing'].includes(voice.view.phase);
  const voiceIdle=voice.view.phase==='idle';
  const nothingToShow=!drawer.mode&&!drawer.clarify&&!notice;
  useEffect(()=>{
    if(!native||!live)return;
    let current=true;
    void (async()=>{
      const w=getCurrentWindow();
      const away=!await w.isVisible()||await w.isMinimized();
      if(!current||(!away&&await w.isFocused()))return;
      if(away)cameForVoice.current=true;
      await invoke('reveal_pill');
    })().catch(error=>setNotice(`Could not show that the microphone is on: ${error instanceof Error?error.message:String(error)}`));
    return()=>{current=false;};
  },[live]);
  useEffect(()=>{
    if(!native||!voiceIdle||!cameForVoice.current)return;
    const timer=window.setTimeout(async()=>{
      cameForVoice.current=false;
      if(!floatingRef.current&&nothingToShow&&!await getCurrentWindow().isFocused())hideWindow('back');
    },400);
    return()=>window.clearTimeout(timer);
  },[voiceIdle,nothingToShow]);
  // Drive waits for an approval that can only be given here.
  const driveAsks=!!drawer.asks;
  useEffect(()=>{
    if(native&&driveAsks)void invoke('reveal_pill').catch(error=>setNotice(`Drive is waiting for you in Orbiter: ${error instanceof Error?error.message:String(error)}`));
  },[driveAsks]);
  // The native side reads the saved side itself at launch. After that it hears of every change here,
  // and says so when the rail was dragged to the other edge.
  useEffect(()=>{
    if(native&&ready)void invoke('set_dock',{side:dockSide,floating}).catch(error=>setNotice(`Could not dock Orbiter: ${error instanceof Error?error.message:String(error)}`));
  },[ready,floating,dockSide]);
  useEffect(()=>{
    if(native&&ready)void invoke('set_sliver',{on:edgeSliver}).catch(error=>setNotice(`Could not change the edge handle: ${error instanceof Error?error.message:String(error)}`));
  },[ready,edgeSliver]);
  const dockTo=(side:DockSide)=>setData(d=>d.settings.dockSide===side?d:{...d,settings:{...d.settings,dockSide:side}});
  useEffect(()=>{
    if(!native)return;
    const dragged=listen<DockSide>('dock-side',({payload})=>dockTo(payload));
    const stayed=listen<string>('dock-notice',({payload})=>setNotice(payload));
    const off=listen('sliver-off',()=>setData(d=>({...d,settings:{...d.settings,edgeSliver:false}})));
    return()=>{void dragged.then(stop=>stop());void stayed.then(stop=>stop());void off.then(stop=>stop());};
  },[]);
  // A Wayland compositor decides where the window goes, so there is no side to choose or to draw.
  const placeable=native&&!floating&&caps?.docks!==false;
  const otherSide:DockSide=dockSide==='left'?'right':'left';
  const OtherSide=otherSide==='left'?PanelLeft:PanelRight;
  const Collapse=dockSide==='left'?ChevronsLeft:ChevronsRight;
  useEffect(()=>{
    if(!native)return;
    // Panel changes do not blur the window, so the shortcut still thinks All search
    // is open unless this reports the screen that is actually showing.
    let current=true;
    const open=allSearchOpen({expanded,view,scope,project:project||shelf,drawer:!!drawer.mode&&!drawer.busy});
    void invoke('set_all_search_open',{open}).catch(error=>{
      if(!current)return;
      const message=error instanceof Error&&error.message?error.message:typeof error==='string'?error:'';
      setNotice(message?`Could not tell the shortcut whether All search is open: ${message}`:'Could not tell the shortcut whether All search is open.');
    });
    return()=>{current=false;};
  },[expanded,view,scope,project,shelf,drawer.mode,drawer.busy]);
  useEffect(()=>{
    if(!native)return;
    // The tray menu opens the companion straight onto a panel.
    const subscription=listen<View>('open-view',event=>{
      if(!['new','find','projects','settings'].includes(event.payload))return;
      if(event.payload==='settings')setDesktopOpen(true);else {setExpanded(true);setView(event.payload);setProject(null);setShelf(null);setFilter('all');}
      if(event.payload==='projects')setScope('project');else if(event.payload==='find')setScope('all');
      if(event.payload==='settings')void refreshService().then(info=>{if((info?.pairing_seconds??0)>0){pairNonce.current+=1;setSettingsFocus({section:PAIR_BADGE_SECTION,nonce:pairNonce.current});}}).catch(()=>{});
    });
    return()=>{void subscription.then(unlisten=>unlisten());};
  },[]);
  useEffect(()=>{
    if(!native)return;
    // The browser extension posts to the companion service, which saves to SQLite and then sends
    // the items here. Merging the payload rather than re-reading keeps a concurrent window save
    // from dropping them.
    const subscription=listen<Item[]>('chats-added',event=>{
      const arriving=sanitizeData({items:event.payload}).items;
      if(!arriving.length)return;
      // An arriving entry is either new, or one already saved that the service has just filed,
      // renamed or moved up — matching by id replaces that one in place, keeping whatever was edited here.
      const fresh=arriving.filter(item=>!dataRef.current.items.some(existing=>same(existing,item)));
      const refiled=newlyFiled(dataRef.current.items,arriving).length;
      setData(current=>({...current,items:[...current.items.map(existing=>arriving.find(item=>item.id===existing.id)??existing),...fresh]}));
      const said=[];
      if(fresh.length)said.push(fresh.length===1?`Saved from your browser: ${fresh[0].title}`:`Saved ${describeItems(fresh)} from your browser.`);
      if(refiled)said.push(`Filed ${refiled} ${refiled===1?'chat':'chats'} under ${refiled===1?'its project':'their projects'}.`);
      if(said.length)setNotice(said.join(' '));
      void invoke<IndexStatus>('index_status').then(setIndex).catch(()=>{});
    });
    return()=>{void subscription.then(unlisten=>unlisten());};
  },[]);
  const refreshService=(quiet=false)=>invoke<ServiceInfo|null>('service_info').then(info=>{setService(info);setServiceKnown(true);setPairing(info?.pairing_seconds??0);return info;}).catch(failure=>{setServiceKnown(true);if(quiet)return null;const message=failure instanceof Error&&failure.message?`Could not refresh the companion service: ${failure.message}`:'Could not refresh the companion service.';setNotice(message);throw Error(message);});
  const refreshIndex=()=>invoke<IndexStatus>('index_status').then(status=>{setIndex(status);setIndexError('');return status;}).catch(error=>{setIndexError(error instanceof Error&&error.message?error.message:'The index could not be read.');throw error;});
  const updatesStopped=useRef(false);
  // Once at launch, then every six hours. Not now holds for this running app only.
  // An explicit check says so when the network is missed or times out; the timer stays quiet.
  // A non-2xx feed or bad signature is said either way, and can be retried or dismissed.
  const checkUpdates=async(asked:boolean)=>{
    if(!native)return;
    setChecking(true);
    if(asked){setCheckNote('');setUpdateError('');}
    const report=(error:unknown)=>{
      if(updatesStopped.current)return;
      const timedOut=error instanceof UpdateTimeoutError||isUpdateTimeout(error);
      const feed=error instanceof UpdateFeedError;
      if(feed){
        setUpdateError(error.message);setCheckNote(error.message);setCheckedAt(Date.now());
        return;
      }
      if(timedOut){
        const said=error instanceof UpdateTimeoutError?error.message:timeoutMessage(APP_CHECK_MS);
        if(asked){setUpdateError(said);setCheckNote(said);setCheckedAt(Date.now());}
        return;
      }
      // A missed network check stays out of the toast on background checks.
      // The Updates section says it when asked. A bad signature still uses the toast.
      const serious=updateFailure(error);
      if(serious){setUpdateError(serious);setCheckNote(serious);}
      else if(asked){setCheckNote(explicitUpdateFailure(error));setUpdateError('');}
      if(asked||serious)setCheckedAt(Date.now());
    };
    try{
      let manifest:unknown;
      const channel=releaseChannel(dataRef.current.settings.updateChannel,version);
      const endpoint=updateEndpoint(channel);
      try{
        manifest=await withTimeout(()=>fetchUpdateManifest(endpoint,{invokeImpl:invoke,timeoutMs:APP_CHECK_MS}),APP_CHECK_MS);
      }catch(error){
        report(error);
        return;
      }
      if(updatesStopped.current)return;
      const link=extensionOffer(manifest);
      if(link.startsWith('unknown/invalid'))setExtensionNotice(link);
      else if(link&&link!==declinedExtension.current)setExtensionNotice(link);
      else if(!link)setExtensionNotice('');
      try{
        const {Update}=await import('@tauri-apps/plugin-updater');
        const metadata=await withTimeout(()=>invoke<{rid:number;currentVersion:string;version:string;date?:string;body?:string;rawJson:Record<string,unknown>}|null>('check_channel_update',{channel,timeoutMs:APP_CHECK_MS}),APP_CHECK_MS);
        if(updatesStopped.current)return;
        setUpdateError('');setCheckNote('');
        if(metadata){
          const update=new Update(metadata);
          setAvailableUpdate(update.version);
          if(asked||update.version!==declinedUpdate.current)setUpdateOffer(update.version);
          await update.close().catch(()=>{});
        }else{
          setAvailableUpdate('');setUpdateOffer('');
        }
        setCheckedAt(Date.now());
      }catch(error){
        if(channel==='dev'&&isMissingUpdaterPlatform(error)){
          setAvailableUpdate('');setUpdateOffer('');setCheckedAt(Date.now());
        }else report(error);
      }
    }finally{setChecking(false);}
  };
  const checkRef=useRef(checkUpdates);checkRef.current=checkUpdates;
  useEffect(()=>{
    if(!native)return;
    updatesStopped.current=false;
    void checkRef.current(false);
    const timer=window.setInterval(()=>void checkRef.current(false),UPDATE_INTERVAL_MS);
    return()=>{updatesStopped.current=true;window.clearInterval(timer);};
  },[data.settings.updateChannel,version]);
  useEffect(()=>{
    if(!native)return;
    void import('@tauri-apps/api/app').then(mod=>mod.getVersion()).then(value=>{if(value)setVersion(value);}).catch(()=>{});
  },[]);
  useEffect(()=>{
    if(!desktopOpen&&view!=='settings')return;
    const pull=()=>{if(!native)return;void refreshIndex().catch(()=>{});void refreshService(true);};
    const first=window.setTimeout(pull,150);
    const timer=window.setInterval(pull,15000);
    return()=>{window.clearTimeout(first);window.clearInterval(timer);};
  },[view,desktopOpen]);
  const installUpdate=async()=>{
    setUpdating(true);setUpdateError('');
    try{
      const {Update}=await import('@tauri-apps/plugin-updater');
      const {relaunch}=await import('@tauri-apps/plugin-process');
      const channel=releaseChannel(dataRef.current.settings.updateChannel,version);
      let metadata=null;
      try{
        metadata=await withTimeout(()=>invoke<{rid:number;currentVersion:string;version:string;date?:string;body?:string;rawJson:Record<string,unknown>}|null>('check_channel_update',{channel,timeoutMs:APP_CHECK_MS}),APP_CHECK_MS);
      }catch(error){
        if(channel==='dev'&&isMissingUpdaterPlatform(error)){setUpdateOffer('');return;}
        throw error;
      }
      if(!metadata){setUpdateOffer('');return;}
      const update=new Update(metadata);
      await update.downloadAndInstall();
      await relaunch();
    }catch(error){
      const timedOut=error instanceof UpdateTimeoutError||isUpdateTimeout(error);
      const feed=error instanceof UpdateFeedError;
      const said=error instanceof UpdateTimeoutError||feed? (error instanceof Error?error.message:String(error)) : timedOut?timeoutMessage(APP_CHECK_MS) : (error instanceof Error?error.message:String(error));
      setUpdateError(said);
    }finally{setUpdating(false);}
  };
  useEffect(()=>{if(native)void refreshService().catch(()=>{});},[]);
  const loadInstalled=()=>{
    if(!native)return;
    const seq=++installSeq.current;
    void invoke<{name:string}[]>('installed_browsers').then(list=>{
      if(seq!==installSeq.current)return;
      setInstalledBrowsers((Array.isArray(list)?list:[]).map(browser=>browser?.name).filter((name):name is string=>!!name));
      installKnownRef.current=true;
      setInstalledKnown(true);
    }).catch(error=>{
      if(seq!==installSeq.current||installKnownRef.current||installTold.current)return;
      installTold.current=true;
      const message=error instanceof Error&&error.message?error.message:typeof error==='string'?error:'';
      setNotice(message?`Could not list installed browsers: ${message}`:'Could not list installed browsers.');
    });
  };
  useEffect(()=>{loadInstalled();},[native]);
  useEffect(()=>{
    if(!native)return;
    const pull=()=>{
      void invoke<Array<{id?:string;name?:string;profile?:string}>>('source_browsers').then(rows=>{
        setSources(sourceMap(rows));
      }).catch(error=>{
        if(sourcesTold.current)return;
        sourcesTold.current=true;
        const message=error instanceof Error&&error.message?error.message:typeof error==='string'?error:'';
        setNotice(message?`Could not read which browser indexed each chat: ${message}`:'Could not read which browser indexed each chat.');
      });
    };
    pull();
    const subscription=listen('source-browsers-changed',()=>pull());
    return()=>{void subscription.then(unlisten=>unlisten());};
  },[]);
  // A browser installed while Orbiter is open is not in the startup list.
  useEffect(()=>{
    if(!native||!desktopOpen)return;
    const timer=window.setTimeout(loadInstalled,250);
    return ()=>window.clearTimeout(timer);
  },[native,desktopOpen]);
  useEffect(()=>{
    if(pairing<=0)return;
    // Counts the pairing window down so the panel never claims to be open longer than it is.
    const timer=setInterval(()=>setPairing(left=>{
      if(left<=1){void refreshService().catch(()=>{});return 0;}
      return left-1;
    }),1000);
    return()=>clearInterval(timer);
  },[pairing>0]);
  const updateItems=(fn:(items:Item[])=>Item[])=>setData(current=>({...current,items:fn(current.items)}));
  const navigate=(next:View)=>{if(native&&next==='settings'){openDesktop();return;}setView(next);setExpanded(true);setProject(null);setShelf(null);setFilter('all');if(next==='projects')setScope('project');else if(next==='find')setScope('all');};
  useEffect(()=>{
    if(!filterWantsFocus({expanded,view,projectOpen:!!(project||shelf),dialogOpen:!!(modal||remove)}))return;
    // The box is rendered in this commit; focusing on the next frame avoids a layout scroll.
    const timer=window.setTimeout(()=>focusFilter(searchRef.current),0);
    return()=>window.clearTimeout(timer);
  },[expanded,view,project,shelf,modal,remove]);
  const filterSeen=useRef(new Set<string>());
  useEffect(()=>{
    const visible=new Set(filterApps(data.settings, data.items).map(provider=>provider.id));
    if(filter!=='all'&&!visible.has(filter)){
      // A voice search may name a provider that is off and has no rows. Keep that
      // filter until a later deletion removes the last row that put it in the list.
      const keepVoice=voiceProvider.current===filter&&!filterSeen.current.has(filter);
      if(!keepVoice){
        if(voiceProvider.current===filter)voiceProvider.current=null;
        setFilter('all');
      }
    }
    filterSeen.current=visible;
  },[filter,data.settings,data.items]);
  // `plain` says what the launcher did, not what is paired: the browser came from speech or from Link.
  const openChosen=async(url:string,browser:string,say:(text:string)=>void=setNotice,plain=false)=>{
    // The saved name is launched every time. Detection runs then, so a browser
    // installed after startup is not skipped because an older list lacked it.
    // The preview has no launcher. A named choice would otherwise open here and look like it worked.
    if(!native&&browser){
      say(`${browser} opens from the desktop app, so this preview opens in this browser.`);
      try{await openDestination(url,'');return true;}catch(error){say(openFailure(error));return false;}
    }
    try{
      const opened=await openDestination(url,browser);
      const status=plain?openingStatus({status:''},opened):launchStatus(browser,service?.paired??[],opened);
      if(status)say(status);
      return true;
    }catch(error){say(openFailure(error));return false;}
  };
  const tryOpen=async(url:string,provider='')=>{
    await openChosen(url,openingBrowser(data.settings,provider));
  };
  const openLink=async(raw:string,provider:string,explicit?:string,say:(text:string)=>void=setNotice,plain=false)=>{
    const url=validateChatUrl(raw,provider);
    if(!url){say('This link does not match its service.');return false;}
    const browser=explicit===undefined?openingBrowser(data.settings,provider):keptDefaultBrowser(explicit);
    return openChosen(url,browser,say,plain);
  };
  const handOff=(url:string,provider:string,prompt:string,open:(url:string)=>Promise<boolean>,say:(text:string)=>void=setNotice)=>handOffPrime({url,provider,prompt,native,open,notice:say,queue:request=>invoke<{id:string;url:string}>('prime_handoff',request),withdraw:id=>invoke<string>('prime_withdraw',{id})});
  const loadBook=async()=>{
    if(native)return invoke<{prompts:{id:string;name:string;text:string}[]}>('routines_load');
    return readPreviewBook();
  };
  const expandSpoken=async(prompt:string,item?:{title?:string;url?:string;provider?:string;note?:string}|null)=>{
    if(!prompt)return '';
    try{return expandPrompt(prompt, await loadBook(), item||{});}
    catch(error){setNotice(error instanceof Error?error.message:String(error));return '';}
  };
  const offerPrime=async(next:{item?:Item;provider?:{id:string;url:string}})=>{
    try{
      const book=await loadBook();
      if(!book.prompts.length){setNotice('No saved prompts yet. Add one in Settings.');return;}
      setSavedPrompts(book.prompts);setPrimePick(next);
    }catch(error){setNotice(error instanceof Error?error.message:String(error));}
  };
  const placeSavedPrompt=(prompt:{text:string})=>{
    const pick=primePick;setPrimePick(null);
    if(!pick)return;
    if(pick.item){void openItem(pick.item, fillPrompt(prompt.text, pick.item));return;}
    setLaunchPrompt(pick.provider?fillPrompt(prompt.text,{provider:pick.provider.id}):prompt.text);
    if(pick.provider)void launchPrimed(pick.provider, fillPrompt(prompt.text,{provider:pick.provider.id}));
  };
  const recipientName=(id:string)=>providers.find(entry=>entry.id===id)?.name||id||'the destination';
  const askContext=(prompt:string,recipient:string,destination:string,exceptId:string,place:(prompt:string)=>Promise<void>)=>{
    const items=contextItems(data.items,contextIds,exceptId);
    if(!items.length){void place(prompt);return;}
    setPendingContext({preview:previewContext({items,recipient,destination,prompt}),prompt,items,place});
  };
  const placePrimed=async(provider:string,url:string,prompt:string,open:(url:string)=>Promise<boolean>,say:(text:string)=>void=setNotice)=>{
    const decision=decidePrime({provider,url,prompt,insertEnabled:data.settings.insertDraft===true,surface:'desktop'});
    if(!decision.open){say(decision.report);return false;}
    const opened=await(decision.mode==='handoff'?handOff(decision.url,provider,prompt,open,say):open(decision.url));
    if(opened&&decision.report)say(decision.report);
    return opened;
  };
  const openItem=async(item:Item, promptText='')=>{
    const prompt=await expandSpoken(fillPrompt(promptText, item), item);
    const carrying=contextItems(data.items,contextIds,item.id).length>0;
    // Choosing a match finishes what was said, so it opens as it would have on its own.
    if(spoken&&item.url&&(prompt||spoken.browser||carrying)){onVoice.current.open(item.id,item.url,prompt,spoken.browser);return;}
    if(item.type==='project'){
      if(prompt||carrying)setNotice('Projects do not have a composer, so the prompt was not placed. Nothing was sent.');
      if(shelfMode==='virtual'&&!isBot(item)&&(view==='projects'||scope==='project')){
        setShelf(canonicalKey(item.title)||`id:${item.id}`);
        setProject(null);
        setShelfProvider('all');
        return;
      }
      setShelf(null);
      setProject(item);
      return;
    }
    if(!prompt&&!carrying){
      if(await openLink(item.url,item.provider)) updateItems(items=>items.map(i=>i.id===item.id?{...i,updated:Date.now()}:i));
      return;
    }
    askContext(prompt,recipientName(item.provider),item.title,item.id,async composed=>{
      const opened=await placePrimed(item.provider,item.url,composed,url=>openLink(url,item.provider));
      if(!opened)return;
      updateItems(items=>items.map(i=>i.id===item.id?{...i,updated:Date.now()}:i));
      if(carrying)setContextIds([]);
    });
  };
  const launchPrimed=async(provider:{id:string;url:string},prompt=launchPrompt)=>{
    prompt=fillPrompt(prompt,{provider:provider.id});
    const carrying=contextItems(data.items,contextIds).length>0;
    if(!prompt&&!carrying){
      const opened=await openChosen(provider.url,openingBrowser(data.settings,provider.id));
      if(opened)return;
      return;
    }
    askContext(prompt,recipientName(provider.id),'New chat','',async composed=>{
      await placePrimed(provider.id,provider.url,composed,url=>openChosen(url,openingBrowser(data.settings,provider.id)));
      if(carrying)setContextIds([]);
    });
  };
  // A spoken prompt is placed where that is known to be safe and never sent. Otherwise it stays
  // on screen, because it was only ever said once.
  onVoice.current={
    open:async(id,url,spokenPrompt,named)=>{
      if(native&&await invoke<boolean>('routines_cancelled').catch(()=>false))return;
      drawer.close();
      const item=data.items.find(row=>row.id===id)??data.items.find(row=>row.url===url);
      const provider=item?.provider||'';
      const prompt=await expandSpoken(spokenPrompt, item);
      setSpoken(current=>current&&{...current,browser:''});
      const carrying=contextItems(data.items,contextIds,item?.id||id).length>0;
      if((prompt||carrying)&&item?.type!=='project')showFound(item?.title||'','all','all',prompt,item?[item.id]:[]);
      if(item?.type==='project'){
        if(prompt||carrying)setNotice('Projects do not have a composer, so the prompt was not placed. Nothing was sent.');
        if(item)setProject(item);
        return;
      }
      const browser=spokenBrowser(named,sources[item?.id||id]);
      // "Firefox is not installed" stays in front of whatever is said about the prompt.
      let launched='';
      const say=(text:string)=>setNotice([launched,text].filter(Boolean).join(' '));
      const go=(next:string)=>openLink(next,provider,browser,text=>{launched=text;setNotice(text);},browser!==undefined);
      const run=async(composed:string)=>{
        if(!composed){const opened=await go(url);if(opened&&item&&item.type!=='project')updateItems(items=>items.map(i=>i.id===item.id?{...i,updated:Date.now()}:i));return;}
        const opened=await placePrimed(provider,url,composed,go,say);
        if(!opened)return;
        if(item&&item.type!=='project')updateItems(items=>items.map(i=>i.id===item.id?{...i,updated:Date.now()}:i));
        if(carrying)setContextIds([]);
      };
      if(!prompt&&!carrying){void run('');return;}
      askContext(prompt,recipientName(provider),item?.title||'',item?.id||id,run);
    },
    newChat:async(id,prompt)=>{
      if(native&&await invoke<boolean>('routines_cancelled').catch(()=>false))return;
      drawer.close();
      const service=providers.find(app=>app.id===(id||data.settings.defaultApp));
      const filled=await expandSpoken(prompt, service?{provider:service.id,title:'',url:service.url,note:''}:null);
      if(filled||!service){cameForVoice.current=false;setLaunchPrompt(filled);navigate('new');}
      if(service)await launchPrimed(service,filled);
    },
  };
  runRoutine.current=async(name:string)=>{
    if(!native){setNotice('A spoken routine runs in the desktop app.');return;}
    if(routineRunning.current){setNotice('A routine is already running.');return;}
    routineRunning.current=true;
    try{
      await invoke('routines_begin');
      const book=await loadBook() as {routines:{name:string;steps:string[]}[]};
      const routine=findRoutine(book, name);
      const total=routine.steps.length;
      for(let at=0;at<total;at++){
        if(await invoke<boolean>('routines_cancelled')){setNotice(`Routine ${routine.name} stopped. ${at} of ${total} steps ran.`);return;}
        const step=routine.steps[at];
        const remaining=total-at-1;
        if(parseCommand(step).intent==='routine'){setNotice('A routine cannot run another routine.');return;}
        const route=routeCommand(step,false,driveOpen.current);
        if(route.kind==='guide'||route.kind==='drive'){
          drawer.show(route.kind==='guide'?'Guide':'Drive', step);
          setNotice(`Routine ${routine.name} paused for Guide or Drive.${remaining?` ${remaining} later step${remaining===1?'':'s were'} not run.`:''}`);
          return;
        }
        if(route.kind==='blocked'){setNotice(route.message);return;}
        if(route.kind==='local'){showFound(route.query, route.provider, route.scope);continue;}
        if(route.kind!=='run'){setNotice(`Routine ${routine.name} stopped: that step is not a command.`);return;}
        const waited=new Promise<void>(resolve=>{
          routineWait.current=resolve;
          window.setTimeout(()=>{if(routineWait.current===resolve){routineWait.current=null;resolve();}},8000);
        });
        const drives=await invoke<boolean>('voice_run',{text:step});
        if(drives){
          drawer.show('Drive', step);
          setNotice(`Routine ${routine.name} paused at Drive.${remaining?` ${remaining} later step${remaining===1?'':'s were'} not run.`:''}`);
          return;
        }
        await waited;
      }
      setNotice(`Routine ${routine.name} finished. ${total} step${total===1?'':'s'} ran. Nothing was sent.`);
    }catch(error){setNotice(error instanceof Error?error.message:String(error));}
    finally{routineRunning.current=false;routineWait.current=null;}
  };
  const showAdd=(type:'chat'|'project')=>{
    const open=launchApps(data.settings);
    const fallback=appSettings(data.settings).defaultApp||open[0]?.id||'claude';
    const currentShelf=shelf?shelfByKey(data.items,shelf):null;
    const filing=project??filingMember(currentShelf,shelfProvider);
    const preferred=filing?.provider||(shelfProvider!=='all'?shelfProvider:'');
    const provider=preferred&&open.some(app=>app.id===preferred)?preferred:fallback;
    setModal(type);setDraft({...blank,projectId:filing?.id||'',provider});setError('');
  };
  const fileUnder=(provider:string,projectId:string)=>{
    const filed=data.items.find(item=>item.id===projectId);
    if(!shelf||filed?.provider===provider)return projectId;
    return filingMember(shelfByKey(data.items,shelf),provider)?.id||'';
  };
  const submit=(event:FormEvent)=>{
    event.preventDefault(); if(!ready){setError('Wait for your saved data to load.');return;}
    const title=draft.title.trim(); if(!title){setError('Give this a name.');return;}
    const url=modal==='chat'?validateChatUrl(draft.url.trim(),draft.provider):'';
    if(modal==='chat'&&!url){setError('Use an HTTPS chat link from the selected service.');return;}
    if(modal==='chat'&&draft.projectId){const filed=data.items.find(item=>item.id===draft.projectId);if(filed&&filed.provider!==draft.provider){setError('File this chat under a project from the same service.');return;}}
    const item:Item={...draft,title,url:url||'',folder:draft.folder.trim(),id:crypto.randomUUID(),type:modal!,pinned:false,updated:Date.now()};
    updateItems(items=>[item,...items]);setModal(null);setNotice(modal==='chat'?'Chat saved. You can find it here anytime.':'Project created. Add its related chats next.');
  };
  const chooseFolder=async()=>{try{const folder=await invoke<string|null>('pick_folder');if(folder)setDraft(d=>({...d,folder}));}catch{setError('Could not select a folder. You can enter its path manually.');}};
  const launchCode=async(provider:string,folder:string)=>{
    const web=providers.find(p=>p.id===provider)?.url||'';
    if(!native){setNotice('Local coding tools launch from the desktop app. Use the web option in this preview.');return;}
    setBusy(true);setFallback('');
    try{const result=await invoke<{status:string;message:string}>('launch_code',{provider,folder});setNotice(result.message);if(result.status!=='launched')setFallback(web);}
    catch(e){setNotice(String(e));setFallback(web);}finally{setBusy(false);}
  };
  const exportData=async(format:'markdown'|'csv'|'json'='json')=>{
    if(native){
      // The database lacks what did not save, and that is the backup the notice asked for.
      if(persistFailed.current&&format==='json'){
        try{const path=await invoke<string|null>('export_backup',{json:exportIndex(dataRef.current,'json').body});if(path)setNotice(`Backup saved to ${path}. It holds the changes that could not be saved.`);}
        catch(e){setNotice(`Could not save the backup: ${e}`);}
        return;
      }
      try{const path=await invoke<string|null>('export_index',{format});if(path)setNotice(`Export saved to ${path}`);}
      catch(e){setNotice(`Could not save the export: ${e}`);}
      return;
    }
    try{
      const file=exportIndex(dataRef.current,format);
      const url=URL.createObjectURL(new Blob([file.body],{type:file.mime}));const a=document.createElement('a');a.href=url;a.download=file.name;a.click();setTimeout(()=>URL.revokeObjectURL(url),1000);
    }catch(e){setNotice(e instanceof Error?e.message:'Could not export.');}
  };
  // The download name is orbiter-backup.json. Restore reads the JSON, not the file name, so an older orbit-backup.json still loads.
  const importData=async(file:File)=>{
    try{
      if(!ready)throw Error('Saved data has not loaded yet.');
      const raw=await file.text();
      parseBackup(raw);
      if(native){
        const report=await invoke<{notice:string;document:unknown}>('restore_index',{json:raw});
        const loaded=sanitizeData(report.document);
        setData(current=>({...current,items:loaded.items}));
        setNotice(report.notice);
        return;
      }
      const backup=parseBackup(raw);
      const imported=sanitizeData(backup);if(backup.items.length&&imported.items.length===0)throw Error('No valid chat or project entries were found.');
      let report={added:0,filled:0};
      setData(current=>{
        const merged=restoreItems(current.items,imported);
        report=merged;
        return {...current,items:merged.items};
      });setNotice(restoreNotice(report));
    }catch(e){setNotice(e instanceof Error?e.message:'Could not restore this file.');}
  };
  const sort=chatSort(data.settings.chatSort);
  const showPair=pairBadgeVisible({known:serviceKnown,clients:service?.paired});
  // The rail is dropped where the pointer lets go, which only the native side can watch for.
  const startDrag=()=>{
    if(placeable)void invoke('dock_drag').catch(error=>setNotice(`Could not follow the drag: ${error instanceof Error?error.message:String(error)}`));
    void getCurrentWindow().startDragging();
  };
  const dragWindow=(event:ReactMouseEvent)=>{if(native&&event.button===0&&!(event.target as Element).closest('button'))startDrag();};
  const askPair=(event:ReactMouseEvent)=>{event.preventDefault();event.stopPropagation();const next=pairBadgeTarget();pairNonce.current+=1;setSettingsFocus({section:next.section,nonce:pairNonce.current});if(native){openDesktop();return;}setView(next.view as View);setExpanded(next.expanded);setProject(null);setShelf(null);setFilter('all');setSettle(n=>n+1);};
  const asked=findRequest(query,spoken);
  const localResults:Item[]=searchItems(data.items,asked.query,filter,view==='find'||view==='projects'?scope:'all',sort);
  useEffect(()=>{
    if(!native||(view!=='find'&&view!=='projects')){setRankedIds(null);return;}
    let cancelled=false;
    setRankedIds(null);
    void invoke<string[]>('search_index',{query:asked.query,provider:filter,scope,sort}).then(ids=>{if(!cancelled)setRankedIds(ids);}).catch(()=>{if(!cancelled)setRankedIds(null);});
    return()=>{cancelled=true;};
  },[native,view,asked.query,filter,scope,sort,data.items]);
  const results:Item[]=(chosenRows(data.items,spoken,filter,scope)??(rankedIds?rankedIds.map(id=>data.items.find(item=>item.id===id)).filter((item):item is Item=>!!item):localResults)).filter(item=>inAccount(item,accountInUse));
  const projectsList=scope==='project'||view==='projects';
  const virtualOn=projectsList&&shelfMode==='virtual'&&scope!=='bot';
  const shelves=virtualOn?virtualShelves(results.filter(item=>item.type==='project'&&!isBot(item)),sort):[];
  const openShelf:{key:string;title:string;members:Item[];providers:string[];sources:{provider:string;accountId:string}[];pinned:boolean;updated:number}|null=shelf?shelfByKey(data.items,shelf):null;
  const shelfChats:Item[]=openShelf?(chatsOfShelf(data.items,openShelf,shelfProvider) as Item[]).filter(item=>inAccount(item,accountInUse)).sort((a,b)=>sort==='alpha'?a.title.localeCompare(b.title):b.updated-a.updated):[];
  const findKey=(event:ReactKeyboardEvent)=>{
    if(event.key==='Escape'){onEscapeRef.current(event.nativeEvent);return;}
    if(event.key!=='Enter'||event.shiftKey||event.altKey||event.ctrlKey||event.metaKey||event.nativeEvent.isComposing)return;
    event.preventDefault();
    if(asked.prompt&&results[0])void openItem(results[0], asked.prompt);
  };
  const add=listAdd(view,scope);
  // Find and Projects are the list itself: no heading, so the default window opens on saved rows.
  const listView=!project&&!shelf&&(view==='find'||view==='projects');
  const narrowed=!!query||filter!=='all'||scope!=='all';
  const linked=data.items.filter(i=>i.type==='chat'&&i.projectId===project?.id);
  const openRowMenu=(item:Item,x:number,y:number,opener:HTMLElement|null)=>{
    menuOpener.current=opener;
    const rows=rowMenu(item,{context:contextIds.includes(item.id)}).length;
    const box=menuBox(rows,window.innerHeight);
    setMenu({...menuPosition(x,y,window.innerWidth,window.innerHeight,box.width,box.height),id:item.id,rows});
  };
  const toggleOpenIn=(item:Item)=>{
    setMenu(current=>{
      if(!current)return current;
      const openIn=!current.openIn;
      const options=defaultBrowserOptions({paired:service?.paired??[],installed:installedBrowsers,selected:data.settings.defaultBrowser});
      const rows=menuActions(item,{openIn,options,native}).length;
      const box=menuBox(rows,window.innerHeight);
      const at=menuPosition(current.x,current.y,window.innerWidth,window.innerHeight,box.width,box.height);
      return {...current,...at,openIn,rows};
    });
  };
  const hasToast=!!(updateOffer||extensionNotice||updateError||notice);
  const toasts=<>
    {(updateOffer||extensionNotice||updateError)&&<div className="toast" role="status"><span>{updateError&&<>{updateError} <button type="button" className="text-button" disabled={checking||updating} onClick={()=>void (updateOffer?installUpdate():checkRef.current(true))}>Retry</button> <button type="button" className="text-button" onClick={()=>setUpdateError('')}>Dismiss</button> </>}{updateOffer&&<>Orbiter {updateOffer} is ready. <button type="button" className="text-button" disabled={updating} onClick={()=>void installUpdate()}>{updating?'Installing…':'Install and restart'}</button> <button type="button" className="text-button" disabled={updating} onClick={()=>{declinedUpdate.current=updateOffer;setUpdateOffer('');}}>Not now</button> </>}{extensionNotice&&<>{extensionNotice.startsWith('unknown/invalid')?<>Orbiter Link version is {extensionNotice}. The update feed's extensionVersion could not be read. </>:<>Orbiter Link {extensionNotice} is on this release. Open Preferences, then Install Orbiter Link, and load the new zip or xpi. The extension does not update by itself. </>}<button type="button" className="text-button" onClick={()=>{declinedExtension.current=extensionNotice;setExtensionNotice('');}}>Dismiss</button></>}</span></div>}
    {notice&&<div className="toast" role="status"><span>{notice}{fallback&&<> <button type="button" className="text-button" onClick={()=>{void tryOpen(fallback);setNotice('');setFallback('');}}>Open web version <ArrowUpRight size={12}/></button></>}</span><button type="button" className="icon-button" aria-label="Dismiss message" onClick={()=>{setNotice('');setFallback('');}}><X size={14}/></button></div>}
  </>;
  const preferences=<Preferences focus={settingsFocus} native={native} ready={ready} mac={mac} caps={caps} settings={data.settings} service={service} pairing={pairing} extensionNotice={extensionNotice} items={data.items} index={index} indexError={indexError} version={version} availableUpdate={availableUpdate} updateError={updateError} checking={checking} checkedAt={checkedAt} updating={updating} onToggle={key=>setData(d=>({...d,settings:{...d.settings,[key]:!d.settings[key]}}))} onInsertDraft={()=>setData(d=>({...d,settings:{...d.settings,insertDraft:d.settings.insertDraft!==true}}))} onMicrophone={granted=>{const next=granted?'granted':'denied';setData(d=>({...d,settings:{...d.settings,microphoneConsent:next}}));if(native)void invoke('set_microphone_consent',{granted}).catch(()=>{});}} onDock={dockTo} onPlace={place=>setData(d=>d.settings.pillPlace===place?d:{...d,settings:{...d.settings,pillPlace:place}})} installed={installedBrowsers} installedKnown={installedKnown} onBrowser={browser=>setData(d=>{const next=keptDefaultBrowser(browser);return d.settings.defaultBrowser===next?d:{...d,settings:{...d.settings,defaultBrowser:next}};})} onProviderBrowser={(provider,browser)=>setData(d=>{const next=withProviderBrowser(d.settings.providerBrowsers,provider,browser);return JSON.stringify(next)===JSON.stringify(d.settings.providerBrowsers)?d:{...d,settings:{...d.settings,providerBrowsers:next}};})} onApps={result=>{if(!result.ok){setNotice(result.reason);return;}setData(d=>({...d,settings:{...d.settings,apps:result.apps,defaultApp:result.defaultApp,grok:result.grok}}));}} onExport={format=>void exportData(format)} onImport={importData} onOpen={(url,provider)=>void(provider?openLink(url,provider):tryOpen(url))} onNotice={setNotice} onPairing={setPairing} onRefresh={refreshService} checkNote={checkNote} onResync={async()=>{if(!native)return countIndex(dataRef.current.items);await persistQueue.current;if(persistFailed.current)throw Error('Your latest change has not been saved, so the index was not re-read.');const loaded=sanitizeData(JSON.parse(await invoke<string>('load_data')));const items=itemsAfterResync(dataRef.current.items,loaded.items,removedIds.current);setData(current=>({...current,items}));setProject(open=>open&&!items.some(item=>item.id===open.id)?null:open);setShelf(open=>open&&!shelfByKey(items,open)?null:open);return refreshIndex();}} onReleaseChannel={channel=>setData(d=>d.settings.updateChannel===channel?d:{...d,settings:{...d.settings,updateChannel:channel}})} onCheck={()=>void checkRef.current(true)} onInstall={()=>void installUpdate()}/>;
  const pairBadge=showPair?<button type="button" className="pair-badge pair-badge-bot" aria-label="Pair Orbiter Link" onMouseDown={event=>event.stopPropagation()} onClick={askPair}>{PAIR_BADGE_LABEL}</button>:null;
  const paintedHeight=native&&floating?shellHeight({expanded,settings:settingsOpen,nativeHeight,collapsed:frameHeights.collapsed,open:frameHeights.open,settingsHeight:frameHeights.settings}):null;
  return <div className={`${native?`app native${layout==='normal'?'':layout==='tiny'?' compact tiny':' compact'}`:'app browser'}${floating?'':' rail'}${placeable?` dock-${dockSide}`:''}${data.settings.robot?'':' flat'}`} style={paintedHeight?{'--native-frame-height':`${paintedHeight}px`} as CSSProperties:undefined}>
    {native&&<SettingsHost panel={preferences} notice={notice} onClose={()=>{setDesktopOpen(false);setSettingsFocus(null);}}
      onVoice={(voice,models)=>setData(current=>({...current,settings:{...current.settings,voice,models,
        microphoneConsent:voice.consent?'granted':current.settings.voice.consent?'denied':current.settings.microphoneConsent}}))}/>}
    {native&&floating&&<div className="resize-grips">{RESIZE_GRIPS.map(grip=><button key={grip.edge} type="button" className={`resize-grip edge-${grip.edge}${grip.corner?' is-corner':''}`} aria-label={grip.label} title={grip.label} onMouseDown={event=>{if(event.button!==0)return;event.preventDefault();event.stopPropagation();resizing.current=true;startResize(grip.direction);}}/>)}</div>}
    {!native&&<><header className="page-header"><a className="brand" href="#"><span className="brand-symbol">◉</span> Orbiter<span className="version">EARLY BUILD 01</span></a><span className="header-caption">Your AI workspace, within reach.</span><button className="outline-button" onClick={()=>navigate('settings')}><SettingsIcon size={15}/> Preferences</button></header><aside className="intro"><div className="eyebrow"><span/> DESKTOP COMPANION</div><h1>A small robot. <br/>A doorway to <br/><em>all your work.</em></h1><p>Start a conversation, pick up a thread,<br/>or return to your next big idea.</p><div className="intro-rule"/><div className="principles"><span><ShieldCheck size={16}/> Your accounts. Your subscriptions.</span><span><Folder size={16}/> Chats and projects, together.</span><span><Command size={16}/> One shortcut away.</span></div><div className="preview-label"><span className="status-dot"/> Interactive browser preview <small>The floating companion runs in the desktop app.</small></div></aside></>}
    <main className={`companion ${expanded?'expanded':'collapsed'}${pillHeld?' pill-held':''}${pillHidden?' pill-hidden':''}${placement.above?' above':''}${rowHeight||voice.view.pillRing?' voice-live':''}`} {...voice.attrs} style={{...voice.attrs.style,'--shift':`${placement.shift}px`,'--pill-shift':`${placement.pill}px`} as CSSProperties} onMouseEnter={event=>{const from=event.relatedTarget;if(from instanceof Node&&event.currentTarget.contains(from))return;setPillHidden(false);}}>
      {floating?<div className="robot-stage" data-tauri-drag-region data-surface={data.settings.robot?'robot':'circle'}><div className="robot-halo"/><VoiceRig view={voice.view}/><button className="robot-button" aria-label={expanded?'Collapse companion':'Open companion'} title={native?`Click to open or close.${caps?.tray?' Double-click to hide in the tray.':''} Drag to move.`:undefined} onMouseDown={e=>{if(native&&e.button===0)drag.current={x:e.screenX,y:e.screenY,moved:false};}} onMouseMove={e=>{const d=drag.current;if(!d||d.moved||Math.abs(e.screenX-d.x)+Math.abs(e.screenY-d.y)<5)return;d.moved=true;void getCurrentWindow().startDragging();}} onClick={e=>{const d=drag.current;drag.current=null;if(d?.moved)return;const tray=native&&!!caps?.tray;window.clearTimeout(clickTimer.current);if(tray&&e.detail>1){hideWindow('hide');return;}if(expanded){setExpanded(false);return;}clickTimer.current=window.setTimeout(()=>setExpanded(true),tray?DOUBLE_CLICK_MS:0);}}>{data.settings.robot?<Suspense fallback={<span className="robot-glyph" aria-hidden="true">◉</span>}><Robot active={expanded} voice={voice.view} level={voice.level}/></Suspense>:<span className="robot-glyph" aria-hidden="true">◉</span>}</button><span className="robot-caption"><span/> ORBITER / 360</span>{pairBadge}</div>
      :<header className="rail-header" onMouseDown={dragWindow}><RobotGlyph/><strong>Orbiter</strong>{pairBadge}<span className="rail-actions">{placeable&&<button type="button" className="icon-button rail-side" aria-label={`Dock to the ${otherSide} edge`} title={`Dock to the ${otherSide} edge`} onClick={()=>dockTo(otherSide)}><OtherSide size={16}/></button>}<button type="button" className="icon-button" aria-label="Settings" title="Settings" onClick={()=>navigate('settings')}><SettingsIcon size={16}/></button>{placeable&&edgeSliver&&<button type="button" className="icon-button rail-collapse" aria-label="Collapse to the edge" title="Collapse to the edge (Esc)" onClick={()=>hideWindow('collapse')}><Collapse size={16}/></button>}{native&&<button type="button" className="icon-button rail-hide" aria-label="Hide Orbiter" title={`Hide in the ${caps?.tray===false?'taskbar':'tray'}${placeable&&edgeSliver?'':' (Esc)'}`} onClick={()=>hideWindow('hide')}><X size={16}/></button>}</span></header>}
      <nav className={`pill ${expanded?'open':''}${floating?'':` rail-tabs${drawer.mode?' voice-open':''}`}`} aria-label="Companion actions" style={{'--row-height':rowHeight+'px'} as CSSProperties}>
        {voice.mic}
        {RAIL_TABS.filter(tab=>tab.id!=='voice').map(({id,label})=>{const Icon=TAB_ICONS[id],here=!drawer.mode&&view===id&&expanded;return <button key={id} aria-label={label} aria-current={here?'page':undefined} className={`rail-tab${here?' selected':''}`} onClick={()=>{if(drawer.mode){leaveDrawer();navigate(id as View);}else if(floating&&view===id&&expanded&&!project&&!shelf)setExpanded(false);else navigate(id as View);}}><Icon size={17}/><span>{label}</span></button>;})}{rowHeight ? <div className="voice-row" onMouseDown={e=>e.preventDefault()}>
          {!drawer.mode&&<b>In Orbiter</b>}
          <VoiceBars phase={voice.view.phase}/>
          <div role="status" aria-live="polite" ref={element=>{if(element)element.scrollTop=element.scrollHeight;}}>{voiceBarLine({phase:voice.view.phase,liveText:voice.liveText,drawerMode:!!drawer.mode,drawerStatus:drawer.status,clarify:drawer.clarify,line:voice.view.line})}</div>
          {!drawer.mode&&<button aria-label="Expand Voice" onClick={()=>drawer.show('Guide')}>↗</button>}
          <button onClick={voice.stop}>Stop</button>
        </div>:voice.view.asksConsent?null:voice.voiceLine}
      </nav>
      {expanded&&drawer.mode&&drawer.panel(voice.liveText,leaveDrawer,voice.stop)}
      {!drawer.mode&&panelMounted(expanded)&&<section className={`panel${listView?' list-panel':''}`} aria-label={listView?(scope==='project'?'Projects':'Find'):undefined} onMouseDown={e=>{if(native&&e.button===0&&!(e.target as Element).closest('button,a,input,select,textarea,label,summary,.result-row'))startDrag();}}>
        {!listView&&<div className="panel-heading"><div><div className="eyebrow">{project||shelf?'PROJECT SPACE':view==='settings'?'MAKE IT YOURS':'PICK YOUR NEXT CONVERSATION'}</div><h2>{project?project.title:shelf?(openShelf?.title||shelf):view==='new'?'Where shall we begin?':'Preferences.'}</h2></div>{floating&&<button className="icon-button" aria-label="Collapse panel" onClick={()=>setExpanded(false)}><Minimize2 size={17}/></button>}</div>}
        <div className="panel-body">
        {!ready&&<div className="inline-error">{loadingError?'Saved data could not be loaded. Reload before making changes.':'Loading your workspace…'}</div>}
        {shelf&&openShelf?<div className="project-detail"><button className="text-button" onClick={()=>{setShelf(null);setShelfProvider('all');}}><ArrowLeft size={14}/> All projects</button><p>One shelf across {openShelf.sources.length} source{openShelf.sources.length===1?'':'s'}. Each link still opens in its own tool.</p><div className="virtual-members">{openShelf.members.map(member=>{const name=providers.find(p=>p.id===member.provider)?.name||member.provider;const account=splitProviders.has(member.provider)?accountLabel(member.accountId??''):'';return <div className="virtual-member" key={member.id}><ProviderMark id={member.provider} size={14}/><span>{name}{account?` · ${account}`:''} · {member.title}</span>{member.url&&<button className="outline-button" onClick={()=>void openLink(member.url,member.provider)}><ArrowUpRight size={15}/> Open</button>}{member.folder&&native&&<button className="icon-button" aria-label={`Open ${member.title} folder`} onClick={()=>void invoke('open_folder',{folder:member.folder}).catch(()=>setNotice('Could not open this folder.'))}><Folder size={15}/></button>}</div>;})}</div><div className="project-actions"><button className="primary-button" onClick={()=>showAdd('chat')} disabled={!ready}><Plus size={15}/> Add related chat</button></div>{openShelf.providers.length>1&&<div className="scope-switch" role="group" aria-label="Filter shelf chats by tool"><button type="button" className={shelfProvider==='all'?'active':''} aria-pressed={shelfProvider==='all'} onClick={()=>setShelfProvider('all')}>All tools</button>{openShelf.providers.map(id=><button key={id} type="button" className={shelfProvider===id?'active':''} aria-pressed={shelfProvider===id} onClick={()=>setShelfProvider(id)}>{providers.find(p=>p.id===id)?.name||id}</button>)}</div>}<div className="section-label">RELATED CHATS <span>{shelfChats.length}</span></div><div className="results">{shelfChats.map(item=><SavedRow item={item} source={sources[item.id]} account={accountOf(item)} key={item.id} onOpen={item=>void openItem(item)} onPin={id=>updateItems(items=>items.map(i=>i.id===id?{...i,pinned:!i.pinned}:i))} onDelete={setRemove} onMenu={openRowMenu}/>)}{!shelfChats.length&&<div className="empty compact-empty">No chats linked yet. Add a chat to keep this project together.</div>}</div></div>
        :project?<div className="project-detail"><button className="text-button" onClick={()=>setProject(null)}><ArrowLeft size={14}/> All projects</button><p>{project.note||'A home for related chats and coding work.'}</p>{project.folder&&<div className="folder-path"><Folder size={16}/><span>{project.folder}</span>{native&&<button className="icon-button" aria-label="Open project folder" onClick={()=>void invoke('open_folder',{folder:project.folder}).catch(()=>setNotice('Could not open this folder.'))}><ArrowUpRight size={15}/></button>}</div>}<div className="project-actions"><button className="primary-button" onClick={()=>showAdd('chat')} disabled={!ready}><Plus size={15}/> Add related chat</button>{project.url&&<button className="outline-button" onClick={()=>void openLink(project.url,project.provider)}><ArrowUpRight size={15}/> Open {isBot(project)?'bot':'project'}</button>}{['codex','claude-code'].includes(project.provider)&&<button className="outline-button" disabled={busy} onClick={()=>void launchCode(project.provider,project.folder)}><Terminal size={15}/> Open coding tool</button>}</div><div className="section-label">RELATED CHATS <span>{linked.length}</span></div><div className="results">{linked.map(item=><SavedRow item={item} source={sources[item.id]} account={accountOf(item)} key={item.id} onOpen={item=>void openItem(item)} onPin={id=>updateItems(items=>items.map(i=>i.id===id?{...i,pinned:!i.pinned}:i))} onDelete={setRemove} onMenu={openRowMenu}/>)}{!linked.length&&<div className="empty compact-empty">No chats linked yet. Add a chat to keep this project together.</div>}</div></div>
        :view==='new'?(()=>{const cue=firstRunCue(data.items.length,ready);const start=cue.paths.find(path=>path.id==='start');const bring=cue.paths.find(path=>path.id==='import');return <><p className="panel-description">Choose a tool. Continue with your own signed-in account.</p><label className="launch-prompt">Prompt for the new chat <span className="muted">(optional, not sent)</span><textarea aria-label="Prompt for the new chat" maxLength={4000} rows={3} value={launchPrompt} placeholder="Typed into the composer. Line breaks stay. You still press Enter there." onChange={event=>setLaunchPrompt(event.target.value)}/></label><button type="button" className="text-button" onClick={()=>void offerPrime({})}>Prime with…</button>{contextIds.length>0&&<div className="context-bar" role="status"><span>Context for the next prompt: {contextIds.map(id=>data.items.find(item=>item.id===id)?.title).filter(Boolean).join(', ')}. Nothing leaves until you approve.</span><button type="button" className="text-button" onClick={()=>setContextIds([])}>Clear</button></div>}{cue.ready&&<div className="first-run" role="status" aria-live="polite">{cue.empty&&start&&bring?<><p className="first-run-status"><strong>{cue.status}</strong></p><div className="first-run-paths"><button type="button" className="primary-button" title="Choose a tool below." onClick={()=>{document.querySelector('.provider-grid')?.scrollIntoView({block:'nearest'});(document.querySelector('.provider-grid .provider-launch') as HTMLButtonElement|null)?.focus();}}>{start.label}</button><button type="button" className="outline-button" title="Opens Browser &amp; MCP in Settings." onClick={()=>{pairNonce.current+=1;setSettingsFocus({section:bring.section,nonce:pairNonce.current});navigate('settings');}}>{bring.label}</button></div></>:<button type="button" className="text-button first-run-find" onClick={()=>navigate('find')}>{cue.findLabel}</button>}</div>}<div className="provider-grid">{shown.map(provider=><div className={`provider-card${provider.id===chosen?' is-default':''}`} key={provider.id}><button className="provider-launch" onClick={()=>void launchPrimed(provider)}><ProviderMark id={provider.id}/><span><strong>{provider.name}</strong><small>{provider.id===chosen?'Default · new conversation':'New conversation'}</small></span><ArrowUpRight size={16}/></button>{provider.kind==='code'&&<button className="local-launch" disabled={busy} onClick={()=>void launchCode(provider.id,'')}><Terminal size={12}/> {native?'Open local terminal':'Local tool · desktop app'}</button>}</div>)}</div>{cue.ready&&!cue.empty&&<div className="save-callout"><span><MessageSquare size={19}/><span><strong>Already have a conversation?</strong><small>Save its link so you can find it again.</small></span></span><button className="icon-button" aria-label="Save a chat link" disabled={!ready} onClick={()=>showAdd('chat')}><Plus size={19}/></button></div>}<div className="account-note"><ShieldCheck size={14}/> No API keys. Provider usage limits still apply.</div></>;})()
        :view==='settings'?preferences
        :<><div className="find-row"><div className="search-box"><Search size={18}/><textarea ref={searchRef} rows={1} aria-label="Search saved chats, projects, and bots" placeholder={scope==='project'?'Search projects…':scope==='chat'?'Search chats, then > and a prompt':scope==='bot'?'Search bots…':'Search, then > and a prompt'} value={query} onChange={e=>editQuery(e.target.value)} onKeyDown={findKey}/>{ready&&<span className="result-count" title={`${virtualOn?shelves.length:results.length} of ${data.items.length} saved. Searches saved links. Older history stays in each service.`}>{virtualOn?shelves.length:results.length}<span className="wide-label">{narrowed?` of ${data.items.length}`:' saved'}</span></span>}{query?<button className="icon-button" aria-label="Clear search" onClick={()=>editQuery('')}><X size={14}/></button>:<kbd className="wide-label">{mac?'⌘K':'Ctrl K'}</kbd>}</div>{floating&&<button className="icon-button" aria-label="Collapse panel" onClick={()=>setExpanded(false)}><Minimize2 size={15}/></button>}</div>{spoken&&spoken.prompt!==null&&<div className="search-box spoken-prompt"><MessageSquare size={16}/><textarea rows={1} aria-label="Prompt you said" placeholder="Prompt" value={spoken.prompt} onChange={e=>setSpoken({...spoken,prompt:e.target.value})} onKeyDown={findKey}/><button className="icon-button" aria-label="Discard prompt" onClick={()=>setSpoken({...spoken,prompt:null})}><X size={14}/></button></div>}{asked.prompt&&<p className="prime-hint" role="status">Enter types it into the first result, not sent.<span className="wide-label"> Shift+Enter adds a line.</span></p>}{contextIds.length>0&&<div className="context-bar" role="status"><span>Context for the next prompt: {contextIds.map(id=>data.items.find(item=>item.id===id)?.title).filter(Boolean).join(', ')}. Right-click a row to add or remove. Nothing leaves until you approve.</span><button type="button" className="text-button" onClick={()=>setContextIds([])}>Clear</button></div>}<div className="find-bar"><div className="scope-switch" role="group" aria-label="What to search">{([['all','All',mac?'⌘⇧Space':'Ctrl Shift Space'],['chat','Chats',mac?'⌘⇧C':'Ctrl Shift C'],['project','Projects',mac?'⌘⇧P':'Ctrl Shift P'],['bot','Bots',mac?'⌘⇧B':'Ctrl Shift B']] as const).map(([id,label,keys])=><button key={id} type="button" className={scope===id?'active':''} aria-pressed={scope===id} title={keys} onClick={()=>{setScope(id);setView(id==='project'?'projects':'find');setProject(null);setShelf(null);}}>{label}</button>)}</div><div className="find-tools">{projectsList&&scope!=='bot'&&<div className="scope-switch shelf-switch" role="group" aria-label="How to list projects">{([['tool','By tool'],['virtual','Virtual']] as const).map(([id,label])=><button key={id} type="button" className={shelfMode===id?'active':''} aria-pressed={shelfMode===id} onClick={()=>setShelfMode(id)}>{label}</button>)}</div>}<div className="scope-switch sort-switch" role="group" aria-label="Sort chats">{([['recent','Recent','Most recently updated first',Clock],['alpha','A–Z','Alphabetical by title',ArrowDownAZ]] as const).map(([id,label,hint,Icon])=><button key={id} type="button" className={sort===id?'active':''} aria-label={`${label}: ${hint}`} aria-pressed={sort===id} title={hint} onClick={()=>setData(d=>d.settings.chatSort===id?d:{...d,settings:{...d.settings,chatSort:id}})}><Icon size={13}/><span className="wide-label">{label}</span></button>)}</div>{add&&<button className="find-add" aria-label={add.label} title={add.label} onClick={()=>showAdd(add.type)} disabled={!ready}><Plus size={13}/><span className="wide-label">{add.label}</span></button>}</div></div><div className="results">{virtualOn?shelves.map(group=><VirtualRow shelf={group} splitProviders={splitProviders} key={group.key} onOpen={()=>{setShelf(group.key);setProject(null);setShelfProvider('all');}}/>):results.map(item=><SavedRow item={item} source={sources[item.id]} account={accountOf(item)} key={item.id} onOpen={item=>void openItem(item, asked.prompt)} onPin={id=>updateItems(items=>items.map(i=>i.id===id?{...i,pinned:!i.pinned}:i))} onDelete={setRemove} onMenu={openRowMenu}/>)}{!(virtualOn?shelves.length:results.length)&&<div className="empty"><span className="empty-icon">{scope==='project'?<Folder size={26}/>:scope==='bot'?<Bot size={26}/>:<Search size={26}/>}</span><strong>{(query||filter!=='all')&&scope==='chat'?'No chats match.':query||filter!=='all'?'Nothing matches yet.':scope==='project'?'Room for your next idea.':scope==='bot'?'Room for the bots you use.':'Your work starts here.'}</strong>{query&&<button className="outline-button" onClick={()=>drawer.show('Drive', 'Do it in Chrome')}>Do it in Chrome</button>}<p>{emptyDetail(view,Boolean(query)||filter!=='all',scope)}</p>{add&&!query&&filter==='all'&&<button className="outline-button" disabled={!ready} onClick={()=>showAdd(add.type)}><Plus size={15}/>{add.emptyLabel}</button>}</div>}</div></>}        </div>
        {hasToast&&<div className="panel-toasts">{toasts}</div>}
        <footer className={`panel-footer${floating?'':' rail-footer'}`}>{listView?<div className="apps-section"><div className="filters" role="group" aria-label="Apps"><button className={filter==='all'?'active':''} aria-pressed={filter==='all'} onClick={()=>setFilter('all')}>All tools</button>{filters.flatMap(p=>[<button key={p.id} className={filter===p.id?'active':''} aria-label={p.name} aria-pressed={filter===p.id} title={p.name} onClick={()=>setFilter(p.id)}><ProviderMark id={p.id} size={12}/><span className="wide-label">{p.name}</span></button>,...(filter===p.id?accounts.map(entry=><button key={`${p.id}:${entry.id}`} className={`account${accountInUse===entry.id?' active':''}`} aria-label={`${p.name}, ${entry.label}`} aria-pressed={accountInUse===entry.id} title={`${entry.label} · ${entry.count} saved`} onClick={()=>setAccount(accountInUse===entry.id?'all':entry.id)}>{entry.id?`…${entry.id.slice(-4)}`:'none'}</button>):[])])}</div></div>:<span><span className="status-dot"/> {native?'LOCAL WORKSPACE':'BROWSER PREVIEW'}</span>}<span>{!listView&&<>{data.items.length} saved {floating&&<span className="footer-divider">/</span>} </>}{floating&&<button type="button" onClick={()=>navigate('settings')}>Settings</button>}</span></footer>
      </section>}
      {!expanded&&hasToast&&<div className="toast-stack">{toasts}</div>}
      {menu&&(()=>{const item=data.items.find(entry=>entry.id===menu.id);if(!item)return null;const options=defaultBrowserOptions({paired:service?.paired??[],installed:installedBrowsers,selected:data.settings.defaultBrowser});const actions=menuActions(item,{openIn:!!menu.openIn,options,native,context:contextIds.includes(item.id)});const box=menuBox(actions.length,window.innerHeight);return <div ref={menuPopup} className="row-menu" role="menu" style={{left:menu.x,top:menu.y,maxHeight:box.height}} onMouseDown={event=>event.stopPropagation()} onBlur={event=>{const next=event.relatedTarget;if(next instanceof Node&&event.currentTarget.contains(next))return;closeRowMenu(false);}} onKeyDown={event=>{if(event.key==='Escape'){event.preventDefault();event.stopPropagation();closeRowMenu(true);return;}if(event.key==='Tab'){event.preventDefault();const opener=menuOpener.current;closeRowMenu(false);const tabbables=[...document.querySelectorAll<HTMLElement>('a[href],button:not([disabled]),input:not([disabled]),select:not([disabled]),textarea:not([disabled])')].filter(el=>el.tabIndex>=0&&!el.hidden);(tabNeighbor(opener,tabbables,event.shiftKey)||opener)?.focus();return;}const buttons=[...event.currentTarget.querySelectorAll<HTMLButtonElement>('[role="menuitem"]')];const active=buttons.indexOf(document.activeElement as HTMLButtonElement);if(event.key==='ArrowRight'&&actions[active]?.id==='open-in'){event.preventDefault();toggleOpenIn(item);return;}if(event.key==='ArrowLeft'&&menu.openIn){event.preventDefault();toggleOpenIn(item);return;}const index=nextMenuIndex(actions,active,event.key);if(index===null)return;event.preventDefault();buttons[index]?.focus({preventScroll:true});buttons[index]?.scrollIntoView({block:'nearest'});}}>{actions.map(action=><button key={action.id} type="button" role="menuitem" tabIndex={-1} disabled={!!action.disabled} title={action.title||undefined} data-choice={action.choice?'' :undefined} data-open-in={action.id==='open-in'?'' :undefined} className={action.choice?'is-choice':undefined} onClick={()=>{if(action.id==='open-in'){toggleOpenIn(item);return;}closeRowMenu(true);if(action.id==='copy-name'||action.id==='copy-link'){void writeClipboard(action.text||'').then(()=>setNotice('Copied.')).catch(()=>setNotice('Could not copy that.'));}else if(action.id==='open'){void openLink(item.url,item.provider);}else if(action.choice){void openLink(item.url,item.provider,action.browser||'');}else if(action.id==='prime-with'){void offerPrime({item});}else if(action.id==='pin'){updateItems(items=>items.map(entry=>entry.id===item.id?{...entry,pinned:!entry.pinned}:entry));}else if(action.id==='context'){setContextIds(ids=>toggleContext(ids,item.id));}}}>{action.label}</button>)}</div>;})()}    </main>
    {!desktopOpen&&!settingsOpen&&voice.consentDialog}
    {!native&&<footer className="page-footer"><span>Built to stay out of your way.</span><span>LOCAL FIRST <span>·</span> SUBSCRIPTION FRIENDLY</span></footer>}
    {modal&&<div className="modal-backdrop"><section className="modal" role="dialog" aria-modal="true" aria-labelledby="modal-title"><div className="modal-header"><h2 id="modal-title">{modal==='chat'?'Save a conversation':'Create a project'}</h2><button className="icon-button" aria-label="Close dialog" onClick={()=>setModal(null)}><X size={19}/></button></div><form onSubmit={submit}><label>Name<input autoFocus required maxLength={120} value={draft.title} placeholder={modal==='chat'?'e.g. Robot camera design':'e.g. Mini bot firmware'} onChange={e=>setDraft({...draft,title:e.target.value})}/></label><label>{modal==='project'?'Preferred tool':'Service'}<select value={draft.provider} onChange={e=>{const provider=e.target.value;setDraft(d=>({...d,provider,projectId:fileUnder(provider,d.projectId)}));}}>{shown.map(p=><option key={p.id} value={p.id}>{p.name}</option>)}</select></label>{modal==='chat'?<><label>Conversation link<input required type="url" value={draft.url} placeholder="https://…" onChange={e=>setDraft({...draft,url:e.target.value})}/></label><label>Project<select value={draft.projectId} onChange={e=>setDraft({...draft,projectId:e.target.value})}><option value="">No project</option>{data.items.filter(i=>i.type==='project').map(i=><option key={i.id} value={i.id}>{i.title} · {providers.find(p=>p.id===i.provider)?.name||i.provider}</option>)}</select></label></>:<label>Local folder <span className="muted">(optional)</span><div className="folder-input"><input value={draft.folder} placeholder={caps?.os==='windows'?'C:\\Projects\\my-robot':caps?.os==='macos'?'/Users/you/Projects/my-robot':'/home/you/projects/my-robot'} onChange={e=>setDraft({...draft,folder:e.target.value})}/>{native&&<button type="button" className="icon-button" aria-label="Choose folder" onClick={()=>void chooseFolder()}><Folder size={18}/></button>}</div></label>}<label>Note <span className="muted">(optional)</span><input maxLength={240} value={draft.note} placeholder="A little context for later" onChange={e=>setDraft({...draft,note:e.target.value})}/></label>{error&&<p className="inline-error" role="alert">{error}</p>}<div className="form-actions"><button type="button" className="outline-button" onClick={()=>setModal(null)}>Cancel</button><button className="primary-button" type="submit">{modal==='chat'?'Save chat':'Create project'}<ChevronRight size={15}/></button></div></form></section></div>}
    {primePick&&<div className="modal-backdrop"><section className="modal" role="dialog" aria-modal="true" aria-labelledby="prime-title"><div className="modal-header"><h2 id="prime-title">Prime with…</h2><button className="icon-button" aria-label="Close dialog" onClick={()=>setPrimePick(null)}><X size={19}/></button></div><p className="panel-description">The prompt is filled in and never sent. You still press Enter there.</p><div className="prime-pick">{savedPrompts.map(prompt=><button key={prompt.id} type="button" className="outline-button" onClick={()=>placeSavedPrompt(prompt)}>{prompt.name}</button>)}</div></section></div>}
    {remove&&<div className="modal-backdrop"><section className="modal" role="dialog" aria-modal="true" aria-labelledby="delete-title"><h2 id="delete-title">Remove saved entry?</h2><p>This removes “{data.items.find(i=>i.id===remove)?.title}” from Orbiter. Your original conversation and files remain in their service.</p><div className="form-actions"><button autoFocus className="outline-button" onClick={()=>setRemove(null)}>Keep it</button><button className="primary-button danger" onClick={()=>{removedIds.current=[...removedIds.current,remove];updateItems(items=>items.filter(i=>i.id!==remove).map(i=>i.projectId===remove?{...i,projectId:''}:i));setRemove(null);}}>Remove entry</button></div></section></div>}
    {pendingContext&&<div className="modal-backdrop"><section className="modal context-preview" role="dialog" aria-modal="true" aria-labelledby="context-title"><h2 id="context-title">Approve this use of index context</h2><p>Recipient: {pendingContext.preview.recipient}{pendingContext.preview.destination?` · ${pendingContext.preview.destination}`:''}</p>{pendingContext.preview.prompt&&<p className="muted">Prompt: {pendingContext.preview.prompt}</p>}<ul className="context-list">{pendingContext.preview.items.map(item=><li key={item.id||item.title}><strong>{item.title||'(none)'}</strong><small>{item.url||'(none)'}</small><small>{item.note||'(none)'}</small></li>)}</ul><p className="muted">{pendingContext.preview.disclosure}</p><p className="muted">Nothing is sent. The composer is filled and left.</p><div className="form-actions"><button autoFocus type="button" className="outline-button" onClick={()=>setPendingContext(null)}>Cancel</button><button type="button" className="primary-button" onClick={()=>{const pending=pendingContext;const released=releaseContext({approved:true,prompt:pending.prompt,items:pending.items});setPendingContext(null);if(!released.ok){setNotice(released.report);return;}void pending.place(released.prompt);}}>Approve this use</button></div></section></div>}
  </div>;
}

function VirtualRow({shelf,splitProviders,onOpen}:{shelf:{key:string;title:string;members:Item[];providers:string[];sources:{provider:string;accountId:string}[];pinned:boolean};splitProviders:Set<string>;onOpen:()=>void}){
  const names=shelf.sources.map(source=>{
    const name=providers.find(p=>p.id===source.provider)?.name||source.provider;
    return splitProviders.has(source.provider)?`${name} · ${accountLabel(source.accountId)}`:name;
  });
  return <div className="result-row"><button className="result-main" title={`${shelf.title}\n${names.join(' · ')}`} onClick={onOpen}><span className="item-icon project stacked-marks">{shelf.providers.map(id=><ProviderMark key={id} id={id} size={12}/>)}</span><span><strong>{shelf.title}</strong><small><span>{names.join(' · ')}</span></small></span><ChevronRight size={16}/></button></div>;
}

function SavedRow({item,source,account,onOpen,onPin,onDelete,onMenu}:{item:Item;source?:{name:string;profile:string;label:string};account?:string;onOpen:(item:Item)=>void;onPin:(id:string)=>void;onDelete:(id:string)=>void;onMenu:(item:Item,x:number,y:number,opener:HTMLElement|null)=>void}){
  const provider=providers.find(p=>p.id===item.provider);
  const bot=isBot(item);
  const markId=bot&&item.provider==='grok'?'grok-bot':provider?.id;
  const kind=item.type==='project'?(bot?'Bot':'Project'):'Saved chat';
  const indexed=source?.name?source:null;
  // The icon already says chat, project or bot, so the line spends its width on the title. The tooltip says it in full.
  const from=[account,indexed?.label,item.note].filter(Boolean).map(part=>` · ${part}`).join('');
  return <div className="result-row" onContextMenu={event=>{event.preventDefault();const row=event.currentTarget;const active=document.activeElement instanceof HTMLElement&&row.contains(document.activeElement)?document.activeElement:row.querySelector<HTMLElement>('.result-main');onMenu(item,event.clientX,event.clientY,active);}}><button className="result-main" title={`${item.title}\n${provider?.name} · ${kind}${from}`} onClick={()=>onOpen(item)}><span className={`item-icon ${item.type}`} style={{color:provider?.color}}>{item.type==='project'?bot?<Bot size={18}/>:<Folder size={18}/>:<MessageSquare size={18}/>}</span><span><strong>{item.title}</strong><small>{markId&&<ProviderMark id={markId} size={11}/>}<span>{provider?.name}{from}</span></small></span>{indexed&&<span className="browser-mark source-mark" role="img" title={`Indexed in ${indexed.label}`} aria-label={`Indexed in ${indexed.label}`}><BrowserMark name={indexed.name}/></span>}<ChevronRight size={16}/></button><button className={`icon-button ${item.pinned?'pinned':''}`} aria-label={`${item.pinned?'Unpin':'Pin'} ${item.title}`} onClick={()=>onPin(item.id)}><Pin size={14}/></button><button className="icon-button delete" aria-label={`Delete ${item.title}`} onClick={()=>onDelete(item.id)}><Trash2 size={14}/></button></div>;
}
