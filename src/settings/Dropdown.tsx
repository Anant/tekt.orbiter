import { Children, isValidElement, useId, useRef, useState, type ReactNode } from 'react';

type Option = { value?: string; children: ReactNode; disabled?: boolean };
export default function Dropdown({ value, children, disabled, onChange, 'aria-label': name }: {
  value: string; children: ReactNode; disabled?: boolean; 'aria-label'?: string;
  onChange: (event: {target: {value: string}}) => void;
}) {
  const options = Children.toArray(children).filter(isValidElement<Option>).map(({props})=>({
    ...props, value: props.value ?? String(props.children),
  }));
  const id = useId();
  const button = useRef<HTMLButtonElement>(null);
  const [active, setActive] = useState(-1);
  const selected = options.findIndex(item=>item.value===value);
  const open = active >= 0;
  function move(index:number) {
    setActive(index);
    requestAnimationFrame(()=>document.getElementById(id+'-'+index)?.scrollIntoView({block:'nearest'}));
  }
  function choose(index:number) {
    const option = options[index];
    if (!option || option.disabled) return;
    setActive(-1);
    if (option.value !== value) onChange({target:{value:option.value}});
    button.current?.focus();
  }
  return <span className="dropdown">
    <button ref={button} type="button" role="combobox" aria-label={name} aria-expanded={open}
      aria-controls={id} aria-activedescendant={open?id+'-'+active:undefined} disabled={disabled}
      onClick={()=>move(open?-1:Math.max(0,selected))} onBlur={()=>setActive(-1)}
      onKeyDown={event=>{
        const key=event.key;
        const last=options.length-1;
        if(key==='Escape' && open) setActive(-1);
        else if(key==='Home') move(0);
        else if(key==='End') move(last);
        else if(key==='ArrowDown'||key==='ArrowUp') move(open?Math.max(0,Math.min(last,active+(key==='ArrowDown'?1:-1))):Math.max(0,selected));
        else if(open && (key==='Enter'||key===' ')) choose(active);
        else return;
        event.stopPropagation();
        event.preventDefault();
      }}>{options[selected]?.children ?? value}</button>
    <span style={{display:open?'block':'none'}} id={id} role="listbox" onMouseDown={e=>e.preventDefault()}>
      {options.map((item,i)=><span key={item.value} id={id+'-'+i} role="option" data-value={item.value} aria-selected={selected===i}
        aria-disabled={item.disabled} className={i===active?'active':''}
        onClick={e=>{e.preventDefault();choose(i);}}>{item.children}</span>)}
    </span>
  </span>;
}
