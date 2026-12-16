import { createApp } from 'vue'
import { createRouter, createWebHistory } from 'vue-router'
import App from './App.vue'
import MemoWorkspace from './MemoWorkspace.vue'
import TaskWorkspace from './TaskWorkspace.vue'
import FileWorkspace from './FileWorkspace.vue'
import AdminWorkspace from './AdminWorkspace.vue'
import './style.css'
import { startPwa } from './pwa'
startPwa()

const router = createRouter({
  history: createWebHistory(),
  routes: [
    { name: 'home', path: '/', component: { render: () => null } },
    { name: 'memos', path: '/memos/:id?', component: MemoWorkspace },
    { name: 'tasks', path: '/tasks', component: TaskWorkspace },
    { name: 'files', path: '/files', component: FileWorkspace },
    { name: 'admin', path: '/admin/users', component: AdminWorkspace },
    { path: '/:pathMatch(.*)*', redirect: '/' },
  ],
})

createApp(App).use(router).mount('#app')
