<script setup lang="ts">
import { version } from "../package.json";
const overlay = document.documentElement.dataset.window === "overlay";
const { error } = provideEngine(overlay);
const route = useRoute();
/** The start page is the whole window; every other page is a step away from it. */
const home = computed(() => route.path === "/");
</script>
<template>
  <RouterView v-if="overlay" />
  <div v-else class="app-shell" :class="{ home }">
    <header class="topbar">
      <RouterLink to="/" class="brand" title="Home">
        <div class="brand-mark">R</div>
        <strong>
          reroll
          <span>.</span>
        </strong>
      </RouterLink>
      <RouterLink v-if="!home" to="/" class="back-link">← Back</RouterLink>
      <small v-else class="muted">v{{ version }}</small>
    </header>
    <main class="main-content">
      <div v-if="error" class="notice error" role="alert">{{ error }}</div>
      <RouterView />
    </main>
    <UpdatePrompt />
  </div>
</template>
