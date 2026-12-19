<script setup lang="ts">
defineProps<{ text: string; tone?: "ok" | "waiting" | "error" }>();
</script>
<template>
  <span class="status-chip" :class="tone">
    <span class="status-dot" :class="`status-${tone ?? 'waiting'}`" />
    {{ text }}
  </span>
</template>
