import { readFileSync } from 'node:fs'
import { runInNewContext } from 'node:vm'
import { expect, test, vi } from 'vitest'

function fixture() {
  const handlers:Record<string,(event:any)=>void>={} // eslint-disable-line @typescript-eslint/no-explicit-any
  const data=new Map<string,Response>()
  const cache={put:vi.fn(async(key:string,value:Response)=>{data.set(key,value)}),match:vi.fn(async(key:string)=>data.get(key))}
  const caches={open:vi.fn(async()=>cache),delete:vi.fn(async()=>true),keys:vi.fn(async()=>['deepria-public-old','deepria-public-test','unrelated-private-cache'])}
  const fetch=vi.fn(async(request?:Request)=>{void request;return new Response('network')})
  const skipWaiting=vi.fn(async()=>{})
  const clients={matchAll:vi.fn(async()=>[{id:'this-window'}])}
  const self={location:{origin:'https://cloud.example'},skipWaiting,clients,addEventListener:(name:string,handler:(event:any)=>void)=>{handlers[name]=handler}} // eslint-disable-line @typescript-eslint/no-explicit-any
  class WorkerRequest extends Request {constructor(url:string,options?:RequestInit){super(new URL(url,'https://cloud.example'),options)}}
  const source=readFileSync(new URL('../pwa/sw.js',import.meta.url),'utf8').replace("'__VERSION__'","'test'").replace('const ASSETS = __PRECACHE__','const ASSETS = '+JSON.stringify(['/offline.html','/assets/app.js']))
  runInNewContext(source,{self,caches,fetch,Request:WorkerRequest,Response,URL,Set,Promise,Error})
  const call=async(name:string,event:Record<string,unknown>)=>{
    let result:Promise<Response>|undefined, work:Promise<unknown>|undefined
    handlers[name]({...event,respondWith:(promise:Promise<Response>)=>{result=promise},waitUntil:(promise:Promise<unknown>)=>{work=promise}})
    return {result:await result,work:await work}
  }
  return {handlers,cache,caches,data,fetch,skipWaiting,clients,call}
}
test('API, OAuth, upload, private paths, writes and foreign origins never enter Cache Storage', async()=>{
  const f=fixture()
  for(const path of ['/api/me','/api/memos','/api/files/123/content','/api/auth/github/callback?code=secret','/uploads/123','/_protected/files/123','/internal/tusd','/health','/ready','/assets/app.js?private=1','https://elsewhere.test/assets/app.js']){
    const response=await f.call('fetch',{request:{method:'GET',url:new URL(path,'https://cloud.example').href,mode:'navigate'}})
    expect(response.result).toBeUndefined()
  }
  expect((await f.call('fetch',{request:{method:'POST',url:'https://cloud.example/api/tasks/actions',mode:'cors'}})).result).toBeUndefined()
  expect(f.caches.open).not.toHaveBeenCalled();expect(f.fetch).not.toHaveBeenCalled()
})
test('navigation remains network-only; only a network failure returns generic offline help', async()=>{
  const f=fixture();f.data.set('/offline.html',new Response('generic offline help'))
  const request={method:'GET',url:'https://cloud.example/memos/11111111-1111-4111-8111-111111111111?private=1',mode:'navigate'}
  f.fetch.mockResolvedValueOnce(new Response('current private document'))
  expect(await (await f.call('fetch',{request})).result?.text()).toBe('current private document')
  expect(f.cache.put).not.toHaveBeenCalled()
  f.fetch.mockRejectedValueOnce(new TypeError('offline'))
  expect(await (await f.call('fetch',{request})).result?.text()).toBe('generic offline help')
  f.fetch.mockResolvedValueOnce(new Response('denied',{status:403}))
  expect((await f.call('fetch',{request})).result?.status).toBe(403)
})
test('activation is explicit and old cache deletion waits for a sole matching-version client', async()=>{
  const f=fixture();expect(f.skipWaiting).not.toHaveBeenCalled()
  const source={id:'this-window',type:'window',url:'https://cloud.example/files'}
  await f.call('message',{source,data:{type:'APPLY_UPDATE',version:'old'}});expect(f.skipWaiting).not.toHaveBeenCalled()
  await f.call('message',{source,data:{type:'APPLY_UPDATE',version:'test'}});expect(f.skipWaiting).toHaveBeenCalledOnce()
  f.clients.matchAll.mockResolvedValueOnce([{id:'this-window'},{id:'other-old-tab'}])
  await f.call('message',{source,data:{type:'CLIENT_READY',version:'test'}});expect(f.caches.delete).not.toHaveBeenCalled()
  await f.call('message',{source,data:{type:'CLIENT_READY',version:'old'}});expect(f.caches.delete).not.toHaveBeenCalled()
  await f.call('message',{source,data:{type:'CLIENT_READY',version:'test'}})
  expect(f.caches.delete.mock.calls).toEqual([['deepria-public-old']])
})
test('asset installation omits credentials, validates MIME and rolls back partial caches on errors', async()=>{
  const f=fixture()
  const response=(url:string,type:string)=>{const r=new Response('public only',{headers:{'Content-Type':type}});Object.defineProperty(r,'url',{value:'https://cloud.example'+url});return r}
  f.fetch.mockResolvedValueOnce(response('/offline.html','text/html')).mockResolvedValueOnce(response('/assets/app.js','text/javascript'))
  await f.call('install',{})
  expect(f.cache.put.mock.calls.map(call=>call[0])).toEqual(['/offline.html','/assets/app.js'])
  const request=f.fetch.mock.calls[0][0] as Request
  expect(request.credentials).toBe('omit');expect(request.cache).toBe('reload')
  expect(f.skipWaiting).not.toHaveBeenCalled()
  f.fetch.mockResolvedValueOnce(response('/offline.html','text/html')).mockResolvedValueOnce(response('/assets/app.js','text/html'))
  await expect(f.call('install',{})).rejects.toThrow('Public asset unavailable')
  expect(f.caches.delete).toHaveBeenCalledWith('deepria-public-test')
})
