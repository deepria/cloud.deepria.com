import { computed, onScopeDispose, reactive, shallowRef, watch, type ComputedRef } from 'vue'
declare const __APP_VERSION__: string
const blockers = reactive(new Map<symbol,string>())
export const updateBlockers = computed(()=>[...new Set(blockers.values())])
export function useUpdateBlocker(reason:string, blocked:ComputedRef<boolean>) {
  const id=Symbol(reason)
  const stop=watch(blocked,value=>{if(value)blockers.set(id,reason);else blockers.delete(id)},{immediate:true,flush:'sync'})
  onScopeDispose(()=>{stop();blockers.delete(id)})
}
interface InstallPrompt extends Event {
  prompt():Promise<void>
  userChoice:Promise<{outcome:'accepted'|'dismissed'}>
}
export const pwa = reactive({
  online:typeof navigator==='undefined'||navigator.onLine,
  installed:false, supported:false, ready:false, waiting:false, updating:false, checking:false,
  message:'', error:'', installAvailable:false,
})
export const appVersion = typeof __APP_VERSION__==='string'?__APP_VERSION__:'development'
let installPrompt:InstallPrompt|undefined
let registration:ServiceWorkerRegistration|undefined
let waitingVersion=''
let started=false
let lastCheck=0
const waitingWorker=shallowRef<ServiceWorker>()
const workerVersion=(worker:ServiceWorker):Promise<string>=>new Promise((resolve,reject)=>{
  const channel=new MessageChannel()
  const timer=setTimeout(()=>{channel.port1.close();reject(new Error('업데이트 응답이 없습니다. 잠시 후 다시 확인해주세요.'))},5000)
  channel.port1.onmessage=event=>{clearTimeout(timer);channel.port1.close();if(typeof event.data?.version==='string')resolve(event.data.version);else reject(new Error('업데이트 정보를 확인할 수 없습니다.'))}
  try{worker.postMessage({type:'GET_VERSION'},[channel.port2])}catch(error){clearTimeout(timer);channel.port1.close();reject(error)}
})
let checkSequence = 0
function clearWaiting(){
  waitingWorker.value=undefined
  waitingVersion=''
  pwa.waiting=false
}
async function matchesDeployment(version:string){
  // Hashes have no ordering. The active worker can be older than the loaded page.
  if(!version || version===appVersion)return false
  try{
    const response=await fetch('/version.json',{
      cache:'no-store',credentials:'omit',signal:AbortSignal.timeout(5000)
    })
    if(response.ok)return (await response.json())?.pwa_version===version
  }catch{
    // Never infer availability from a stale worker when the server is unreachable.
  }
  throw new Error('배포 버전을 확인하지 못했습니다. 잠시 후 다시 확인해 주세요.')
}
async function findWaiting(){
  const sequence=++checkSequence
  const worker=registration?.waiting??registration?.active
  if(!worker || !pwa.online){clearWaiting();return}
  try{
    const version=await workerVersion(worker)
    if(sequence!==checkSequence)return
    const available=await matchesDeployment(version)
    if(sequence!==checkSequence)return
    if(!available || !pwa.online || worker!==(registration?.waiting??registration?.active)){
      clearWaiting()
      return
    }
    waitingVersion=version
    waitingWorker.value=worker
    pwa.waiting=true
  }catch(error){
    if(sequence!==checkSequence)return
    clearWaiting()
    pwa.error=error instanceof Error?error.message:'업데이트 확인에 실패했습니다.'
  }
}
function clientReady(){navigator.serviceWorker?.controller?.postMessage({type:'CLIENT_READY',version:appVersion})}
export async function checkUpdate(manual=false){
  if(!registration||!pwa.online||pwa.checking||pwa.updating)return
  pwa.checking=true;pwa.error='';lastCheck=Date.now()
  if(manual)pwa.message=''
  try{await registration.update();await findWaiting();if(manual)pwa.message=pwa.waiting||pwa.error?'':'업데이트 확인을 마쳤습니다.'}
  catch{clearWaiting();pwa.error='업데이트를 확인하지 못했습니다. 연결을 확인한 뒤 다시 시도해주세요.'}
  finally{pwa.checking=false}
}
export async function installApp(){
  const prompt=installPrompt
  if(!prompt)return
  installPrompt=undefined;pwa.installAvailable=false;pwa.error=''
  try{await prompt.prompt();const choice=await prompt.userChoice;pwa.message=choice.outcome==='accepted'?'설치 요청을 전달했습니다. 브라우저의 설치 결과를 확인해주세요.':'설치를 취소했습니다. 브라우저 메뉴에서 다시 설치할 수 있습니다.'}
  catch{pwa.error='설치 창을 열지 못했습니다. 브라우저 메뉴에서 설치해주세요.'}
}
export async function applyUpdate(){
  const worker=waitingWorker.value
  if(!worker||!pwa.online||pwa.updating||updateBlockers.value.length)return
  const version=waitingVersion
  pwa.updating=true;pwa.error=''
  try{
    if(!(await matchesDeployment(version)) || worker!==(registration?.waiting??registration?.active)){
      pwa.updating=false
      await findWaiting()
      return
    }
    if(!pwa.online || updateBlockers.value.length){pwa.updating=false;return}
    // Freeze this window's UI before activating. Other windows never auto-reload.
    await new Promise<void>((resolve,reject)=>{
      const done=()=>{clearTimeout(timer);worker.removeEventListener('statechange',changed)}
      const changed=()=>{if(worker.state==='activated'){done();resolve()}else if(worker.state==='redundant'){done();reject(new Error('새 버전을 사용할 수 없습니다. 다시 확인해주세요.'))}}
      const timer=setTimeout(()=>{done();reject(new Error('업데이트 적용 시간이 초과됐습니다. 다시 확인해주세요.'))},15000)
      worker.addEventListener('statechange',changed)
      worker.postMessage({type:'APPLY_UPDATE',version})
      changed()
    })
    location.reload()
  }catch(error){pwa.error=error instanceof Error?error.message:'업데이트하지 못했습니다.';pwa.updating=false;await findWaiting()}
}
export function startPwa(){
  if(started)return
  started=true
  const display=window.matchMedia('(display-mode: standalone)')
  const installed=()=>{pwa.installed=display.matches||!!(navigator as Navigator&{standalone?:boolean}).standalone}
  installed();display.addEventListener('change',installed)
  window.addEventListener('beforeinstallprompt',event=>{event.preventDefault();installPrompt=event as InstallPrompt;pwa.installAvailable=true})
  window.addEventListener('appinstalled',()=>{installPrompt=undefined;pwa.installAvailable=false;pwa.installed=true;pwa.message='앱 설치가 완료됐습니다.'})
  window.addEventListener('offline',()=>{pwa.online=false;clearWaiting()})
  window.addEventListener('online',()=>{pwa.online=true;pwa.message='연결이 복구됐습니다. 저장하지 못한 입력은 상태를 확인한 뒤 다시 시도해주세요.';void checkUpdate()})
  document.addEventListener('visibilitychange',()=>{if(document.visibilityState==='visible'){clientReady();if(Date.now()-lastCheck>15*60*1000)void checkUpdate()}})
  // Development runs never register a worker or intercept API traffic.
  if(!import.meta.env.PROD||!('serviceWorker' in navigator))return
  pwa.supported=true
  void navigator.serviceWorker.register('/sw.js',{scope:'/',updateViaCache:'none'}).then(async value=>{
    registration=value;pwa.ready=true;lastCheck=Date.now();clientReady()
    const observed=new WeakSet<ServiceWorker>()
    const observe=()=>{
      const worker=value.installing
      if(!worker||observed.has(worker))return
      observed.add(worker)
      worker.addEventListener('statechange',()=>{if(worker.state==='installed')void findWaiting()})
      if(worker.state==='installed')void findWaiting()
    }
    value.addEventListener('updatefound',observe)
    observe()
    await findWaiting()
  }).catch(()=>{pwa.error='앱 설치·업데이트 준비를 완료하지 못했습니다. 온라인 서비스는 계속 사용할 수 있습니다.'})
}
