<script setup lang="ts">
defineProps<{ title: string; subtitle?: string }>();
</script>
<template>
  <section class="card">
    <div class="card-header">
      <div>
        <h2>{{ title }}</h2>
        <p v-if="subtitle" class="muted">{{ subtitle }}</p>
      </div>
      <slot name="action" />
    </div>
    <slot />
  </section>
</template>
