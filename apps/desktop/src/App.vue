<script setup lang="ts">
const overlay = document.documentElement.dataset.window === "overlay";
const { snapshot, error } = provideEngine(overlay);
const navigation = [
  { to: "/", label: "Overview", icon: "◈" },
  { to: "/champions", label: "Champions", icon: "♜" },
  { to: "/builds", label: "Builds", icon: "⊞" },
  { to: "/history", label: "History", icon: "◷" },
  { to: "/settings", label: "Settings", icon: "⚙" },
  { to: "/diagnostics", label: "Diagnostics", icon: "≋" },
] as const;
</script>
<template>
  <RouterView v-if="overlay" />
  <div v-else class="app-shell">
    <aside class="sidebar">
      <div class="brand">
        <div class="brand-mark">R</div>
        <div>
          <strong>
            reroll
            <span>.</span>
          </strong>
          <small>MAYHEM</small>
        </div>
      </div>
      <nav aria-label="Main navigation">
        <RouterLink
          v-for="item in navigation"
          :key="item.to"
          :to="item.to"
          :title="item.label"
        >
          <span class="nav-icon" aria-hidden="true">{{ item.icon }}</span>
          <span>{{ item.label }}</span>
        </RouterLink>
      </nav>
      <div class="side-bottom">
        <div class="connection">
          <span
            class="status-dot"
            :class="snapshot?.client.connected ? 'status-ok' : 'status-waiting'"
          />
          {{
            snapshot?.client.connected ? "Client connected" : "Client offline"
          }}
        </div>
        <small>Local match data</small>
      </div>
    </aside>
    <main class="main-content">
      <div v-if="error" class="notice error" role="alert">{{ error }}</div>
      <RouterView />
    </main>
  </div>
</template>
