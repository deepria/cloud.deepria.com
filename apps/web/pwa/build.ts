import { createHash } from 'node:crypto'
import { readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { resolve, relative } from 'node:path'
import type { Plugin } from 'vite'

function walk(dir: string): string[] {
  return readdirSync(dir, {withFileTypes:true}).flatMap(entry => entry.isDirectory() ? walk(resolve(dir,entry.name)) : [resolve(dir,entry.name)])
}
export function pwaBuild(root: string): {version:string; plugin:Plugin} {
  const inputs = ['src','public','pwa'].flatMap(dir=>walk(resolve(root,dir))).filter(file=>!file.endsWith('.test.ts'))
  inputs.push(...['index.html','vite.config.ts','package.json','package-lock.json'].map(file=>resolve(root,file)))
  const hash=createHash('sha256')
  for(const path of inputs.sort()) hash.update(relative(root,path)).update(readFileSync(path))
  const version=hash.digest('hex').slice(0,20)
  return {version,plugin:{name:'deepria-pwa',apply:'build',closeBundle(){
    const assets=['/offline.html','/manifest.webmanifest','/favicon.svg',...walk(resolve(root,'public/icons')).map(path=>'/'+relative(resolve(root,'public'),path)),...walk(resolve(root,'dist/assets')).map(path=>'/'+relative(resolve(root,'dist'),path))].sort()
    const source=readFileSync(resolve(root,'pwa/sw.js'),'utf8').replace("'__VERSION__'",JSON.stringify(version)).replace('const ASSETS = __PRECACHE__','const ASSETS = '+JSON.stringify(assets))
    writeFileSync(resolve(root,'dist/sw.js'),source)
    const revision=process.env.APP_REVISION??'development'
    if(!/^(?:[0-9a-f]{40}|development)$/.test(revision))throw new Error('Invalid APP_REVISION')
    writeFileSync(resolve(root,'dist/version.json'),JSON.stringify({revision,pwa_version:version})+'\n')
  }}}
}
