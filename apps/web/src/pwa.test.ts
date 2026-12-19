import { effectScope, nextTick, ref, computed } from 'vue'
import { afterEach, expect, test, vi } from 'vitest'
import { useUpdateBlocker, updateBlockers } from './pwa'
import { api } from './api'
afterEach(()=>{vi.unstubAllGlobals();vi.unstubAllEnvs()})
test('update blockers track active work synchronously and release on component unmount',async()=>{
  const busy=ref(false),dirty=ref(false),scope=effectScope()
  scope.run(()=>{useUpdateBlocker('파일 전송',computed(()=>busy.value));useUpdateBlocker('메모 편집',computed(()=>dirty.value))})
  busy.value=true;expect(updateBlockers.value).toEqual(['파일 전송'])
  dirty.value=true;expect(updateBlockers.value).toEqual(['파일 전송','메모 편집'])
  busy.value=false;expect(updateBlockers.value).toEqual(['메모 편집'])
  scope.stop();await nextTick();expect(updateBlockers.value).toEqual([])
})
test('offline writes fail before fetch and cannot report a server save',async()=>{
  const fetch=vi.fn();vi.stubGlobal('fetch',fetch);vi.stubGlobal('navigator',{onLine:false})
  await expect(api.create({title:'unsaved',body:'draft'},crypto.randomUUID())).rejects.toMatchObject({status:0})
  expect(fetch).not.toHaveBeenCalled()
})

async function setupUpdate(){
  let candidate = 'next-build'
  let deployed = 'next-build'
  const fetch=vi.fn(async()=>Response.json({pwa_version:deployed}))
  vi.stubGlobal('fetch',fetch)
  vi.resetModules();vi.stubEnv('PROD',true)
  class Worker extends EventTarget {
    state='installed'
    postMessage=vi.fn((data:{type:string},ports?:MessagePort[])=>{
      if(data.type==='GET_VERSION')ports?.[0]?.postMessage({version:candidate})
      if(data.type==='APPLY_UPDATE')queueMicrotask(()=>{this.state='activated';this.dispatchEvent(new Event('statechange'))})
    })
  }
  const worker=new Worker(),registration=Object.assign(new EventTarget(),{waiting:worker as Worker|null,active:null as Worker|null,installing:null,update:vi.fn(async()=>{})})
  const controller=Object.assign(new EventTarget(),{postMessage:vi.fn()})
  const serviceWorker=Object.assign(new EventTarget(),{controller,register:vi.fn(async()=>registration)})
  vi.stubGlobal('navigator',{onLine:true,serviceWorker})
  vi.stubGlobal('document',Object.assign(new EventTarget(),{visibilityState:'visible'}))
  vi.stubGlobal('window',Object.assign(new EventTarget(),{matchMedia:()=>Object.assign(new EventTarget(),{matches:false})}))
  const reload=vi.fn();vi.stubGlobal('location',{reload})
  const module=await import('./pwa')
  return { module,registration,worker,reload,serviceWorker,fetch,
    setCandidate:(version:string)=>{candidate=version},
    setDeployed:(version:string)=>{deployed=version} }
}

test('same-version waiting worker and outdated active worker do not prompt',async()=>{
  const {module,registration,worker,fetch,setCandidate,setDeployed}=await setupUpdate()
  setCandidate(module.appVersion)
  setDeployed(module.appVersion)
  module.startPwa()
  await vi.waitFor(()=>expect(worker.postMessage).toHaveBeenCalled())
  await module.checkUpdate()
  expect(module.pwa.waiting).toBe(false)
  expect(fetch).not.toHaveBeenCalled()
  registration.active=worker
  registration.waiting=null
  setCandidate('obsolete-build')
  await module.checkUpdate()
  expect(fetch).toHaveBeenCalledWith('/version.json',expect.objectContaining({cache:'no-store'}))
  expect(module.pwa.waiting).toBe(false)
})
test('withdraws a stale prompt and never activates a superseded release',async()=>{
  const {module,setDeployed,reload,worker}=await setupUpdate()
  module.startPwa()
  await vi.waitFor(()=>expect(module.pwa.waiting).toBe(true))
  setDeployed('newer-release')
  await module.applyUpdate()
  expect(module.pwa.waiting).toBe(false)
  expect(worker.postMessage.mock.calls.some(c=>c[0].type==='APPLY_UPDATE')).toBe(false)
  expect(reload).not.toHaveBeenCalled()
})
test('a failed version lookup cannot leave an update prompt visible',async()=>{
  const {module,fetch}=await setupUpdate()
  module.startPwa()
  await vi.waitFor(()=>expect(module.pwa.waiting).toBe(true))
  fetch.mockRejectedValueOnce(new Error('network'))
  await module.checkUpdate()
  expect(module.pwa.waiting).toBe(false)
})
test('a waiting worker never reloads by itself; explicit update waits for an idle editor',async()=>{
  const {module,worker,registration,reload,serviceWorker}=await setupUpdate()
  module.startPwa()
  await vi.waitFor(()=>expect(module.pwa.waiting).toBe(true))
  expect(reload).not.toHaveBeenCalled()
  expect(worker.postMessage.mock.calls.map(c=>c[0].type)).toEqual(['GET_VERSION'])
  // Another window may activate the worker before this editor finishes.
  registration.waiting=null;registration.active=worker;worker.state='activated'
  await module.checkUpdate();expect(module.pwa.waiting).toBe(true);expect(reload).not.toHaveBeenCalled()
  const dirty=ref(true),scope=effectScope()
  scope.run(()=>module.useUpdateBlocker('메모',computed(()=>dirty.value)))
  await module.applyUpdate();expect(reload).not.toHaveBeenCalled()
  dirty.value=false
  await module.applyUpdate()
  expect(reload).toHaveBeenCalledOnce()
  expect(worker.postMessage.mock.calls.at(-1)?.[0]).toEqual({type:'APPLY_UPDATE',version:'next-build'})
  expect(serviceWorker.register).toHaveBeenCalledWith('/sw.js',{scope:'/',updateViaCache:'none'})
  scope.stop();vi.unstubAllEnvs()
})
