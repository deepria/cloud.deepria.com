import { createApp } from 'vue'
import { createRouter, createWebHistory } from 'vue-router'
import App from './App.vue'
import './style.css'
import './uiux.css'
import './workspace.css'
import { startPwa } from './pwa'
startPwa()

const router = createRouter({
  history: createWebHistory(),
  scrollBehavior: (_to, _from, saved) => saved ?? { top: 0 },
  routes: [
    { name: 'home', path: '/', component: { render: () => null } },
    { name: 'memos', path: '/memos/:id?', component: () => import('./MemoWorkspace.vue') },
    { name: 'tasks', path: '/tasks', component: () => import('./TaskWorkspace.vue') },
    { name: 'files', path: '/files', component: () => import('./FileWorkspace.vue') },
    { name: 'admin', path: '/admin/users', component: () => import('./AdminWorkspace.vue') },
    { path: '/:pathMatch(.*)*', redirect: '/' },
  ],
})

const titles: Record<string, string> = { memos: '메모', tasks: '할 일', files: '파일', admin: '관리' }
router.afterEach((to, _from, failure) => {
  if (failure) return
  const title = titles[String(to.name)]
  document.title = title ? `${title} · Deepria Cloud` : 'Deepria Cloud'
})
createApp(App).use(router).mount('#app')
