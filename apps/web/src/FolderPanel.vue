<script setup lang="ts">
import IconButton from "./IconButton.vue";
import { computed, ref, watch } from 'vue'
import { type FileFolder, type FolderAction, type FolderSnapshot } from './api'
import { folderTrail } from './fileFolders'
const props = defineProps<{ data: FolderSnapshot; current: string | null; busy: boolean; descending: boolean; revision: number; run: (action:FolderAction,version:number)=>Promise<boolean> }>()
const emit = defineEmits<{ navigate:[string|null]; editing:[boolean] }>()
const name=ref(''), renameId=ref<string|null>(null), renameName=ref(''), renameVersion=ref(1)
const trail=computed(()=>folderTrail(props.data.items,props.current))
const children=computed(()=>props.data.items.filter(f=>f.parent_id===props.current).sort((a,b)=>(props.descending?-1:1)*(a.name.localeCompare(b.name,'ko')||a.id.localeCompare(b.id))))
const currentFolder=computed(()=>props.data.items.find(f=>f.id===props.current))
watch([name,renameId],()=>emit('editing',!!name.value||!!renameId.value))
watch(()=>props.revision,()=>{name.value='';renameId.value=null;renameName.value=''})
async function create() {if (await props.run({type:'create',name:name.value,parent_id:props.current},props.data.version)) name.value=''}
function edit(folder:FileFolder){renameId.value=folder.id;renameName.value=folder.name;renameVersion.value=props.data.version}
async function rename(){if(renameId.value&&await props.run({type:'rename',id:renameId.value,name:renameName.value},renameVersion.value))renameId.value=null}
function latest(){
  if(!confirm('입력 중인 이름을 최신 폴더 이름으로 바꿀까요?'))return
  const folder=props.data.items.find(f=>f.id===renameId.value)
  if(!folder){renameId.value=null;return}
  renameName.value=folder.name;renameVersion.value=props.data.version
}
async function remove(folder:FileFolder){
  if(!confirm(`“${folder.name}” 폴더만 삭제할까요? 안의 파일과 하위 폴더는 상위 위치로 옮겨 보존합니다.`))return
  await props.run({type:'delete',id:folder.id},props.data.version)
}
</script>
<template>
  <section class="folder-panel" aria-label="폴더 탐색">
    <nav class="folder-breadcrumbs" aria-label="폴더 경로"><button class="quiet" :disabled="busy" @click="emit('navigate',null)">파일 보관함</button><template v-for="folder in trail" :key="folder.id"><span aria-hidden="true">/</span><button class="quiet" :disabled="busy" @click="emit('navigate',folder.id)">{{ folder.name }}</button></template></nav>
    <div class="folder-current"><h2>{{ currentFolder?.name ?? '파일 보관함' }}</h2><div v-if="currentFolder"><IconButton name="edit" class="quiet" :disabled="busy || !!renameId || !!name" @click="edit(currentFolder)" label="현재 폴더 이름 변경"/><IconButton name="delete" class="quiet danger" :disabled="busy || !!renameId || !!name" @click="remove(currentFolder)" label="현재 폴더 삭제"/></div></div>
    <form class="folder-create" @submit.prevent="create"><label for="folder-name">새 폴더 이름</label><input id="folder-name" v-model="name" required maxlength="100" :disabled="busy || !!renameId"><IconButton name="add" :disabled="busy || !!renameId || !name.trim()" label="폴더 만들기" primary type="submit"/></form>
    <form v-if="renameId" class="folder-rename" @submit.prevent="rename"><label for="folder-rename">변경할 이름</label><input id="folder-rename" v-model="renameName" required maxlength="100" :disabled="busy"><IconButton name="save" :disabled="busy || !renameName.trim() || renameVersion !== data.version" label="이름 저장" primary type="submit"/><IconButton name="close" type="button" class="quiet" :disabled="busy" @click="renameId=null" label="취소"/><p v-if="renameVersion !== data.version">폴더 목록이 변경됐습니다. 입력을 보존했습니다. <button class="quiet" type="button" :disabled="busy" @click="latest">최신 이름 불러오기</button></p></form>
    <ul v-if="children.length" class="folder-tiles"><li v-for="folder in children" :key="folder.id"><button class="folder-open" :disabled="busy" @click="emit('navigate',folder.id)"><span aria-hidden="true">▱</span>{{ folder.name }}</button><div><IconButton name="edit" class="quiet" :label="`${folder.name} 폴더 이름 변경`" :disabled="busy || !!name || !!renameId" @click="edit(folder)"/><IconButton name="delete" class="quiet danger" :label="`${folder.name} 폴더 삭제`" :disabled="busy || !!name || !!renameId" @click="remove(folder)"/></div></li></ul>
    <p v-else class="muted folder-empty">하위 폴더가 없습니다. 이 위치에서 폴더나 파일을 추가할 수 있습니다.</p>
  </section>
</template>
