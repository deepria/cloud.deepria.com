import { createApp } from 'vue'
import { createRouter, createWebHistory } from 'vue-router'
import App from './App.vue'
import './style.css'
import './uiux.css'
import { startPwa } from './pwa'
startPwa()

const router = createRouter({
  history: createWebHistory(),
  routes: [
    { name: 'home', path: '/', component: { render: () => null } },
    { name: 'memos', path: '/memos/:id?', component: () => import('./MemoWorkspace.vue') },
    { name: 'tasks', path: '/tasks', component: () => import('./TaskWorkspace.vue') },
    { name: 'files', path: '/files', component: () => import('./FileWorkspace.vue') },
    { name: 'admin', path: '/admin/users', component: () => import('./AdminWorkspace.vue') },
    { path: '/:pathMatch(.*)*', redirect: '/' },
  ],
})

createApp(App).use(router).mount('#app')
