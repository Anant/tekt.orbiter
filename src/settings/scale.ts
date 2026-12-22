const levels = [100,115,125];
const key = 'orbiter.uiScale';
export function scale() {
  const n = Number(localStorage.getItem(key));
  return levels.includes(n)?n:100;
}
function apply() {
  document.documentElement.style.setProperty('--ui-scale',String(scale()/100));
  window.dispatchEvent(new Event('orbiter-scale'));
}
export function setScale(value:number) {
  if (levels.includes(value)) localStorage.setItem(key,String(value));
  apply();
}
export function setupScale() {
  apply();
  window.addEventListener('storage',e=>{if(e.key===key)apply();});
  window.addEventListener('keydown',e=>{
    if (!e.ctrlKey || !['+','=','-'].includes(e.key)) return;
    e.preventDefault();
    setScale(levels[levels.indexOf(scale())+(e.key==='-'?-1:1)]);
  });
}
