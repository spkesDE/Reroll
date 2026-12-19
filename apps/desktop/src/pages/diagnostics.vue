<script setup lang="ts">
const { snapshot: s } = useEngine();
const v = computed(() => s.value?.vision);
const pct = (value: number) => `${(value * 100).toFixed(1)}%`;
</script>
<template>
  <header class="page-heading">
    <div>
      <h1>Diagnostics</h1>
      <p class="muted">Live client, data and screen recognition details.</p>
    </div>
  </header>
  <template v-if="s && v">
    <div class="columns">
      <SectionCard title="Client & statistics">
        <dl class="details">
          <dt>Installation</dt>
          <dd>{{ s.client.installDir ?? "Unknown" }}</dd>
          <dt>Queue</dt>
          <dd>{{ s.client.queueName ?? "—" }}</dd>
          <dt>Locale</dt>
          <dd>{{ s.client.locale ?? "—" }}</dd>
          <dt>Phase</dt>
          <dd>{{ s.client.phase ?? "—" }}</dd>
          <dt>Champion table</dt>
          <dd>
            {{ s.champSelect.rankedChampions }} ·
            {{ s.champSelect.dataPatch || "—" }}
          </dd>
          <dt>Source</dt>
          <dd>{{ s.champSelect.source ?? "Unavailable" }}</dd>
          <dt>Offer pools</dt>
          <dd>{{ s.champion.poolsLoaded }} / {{ s.champion.poolsExpected }}</dd>
          <dt>Target</dt>
          <dd>
            {{ s.overlay.target }} ·
            {{ s.overlay.hostFocused ? "focused" : "unfocused" }}
          </dd>
          <dt>Data error</dt>
          <dd>{{ s.dataset.error ?? s.champSelect.rankingsError ?? "—" }}</dd>
        </dl>
      </SectionCard>
      <SectionCard title="Screen recognition">
        <dl class="details">
          <dt>OCR engine</dt>
          <dd>{{ v.ocrEngine ?? "Starting" }}</dd>
          <dt>Window</dt>
          <dd>{{ v.clientSize?.join(" × ") ?? "Not found" }}</dd>
          <dt>Sample rate</dt>
          <dd>{{ v.samplesPerSecond.toFixed(1) }} Hz</dd>
          <dt>Card frames</dt>
          <dd>
            {{ v.cards.map((c) => c.score.toFixed(3)).join(" · ") || "—" }}
          </dd>
          <dt>Rerolls</dt>
          <dd>
            {{ v.rerolls.map((c) => c.score.toFixed(3)).join(" · ") || "—" }}
          </dd>
          <dt>Hide button</dt>
          <dd>{{ v.button.score.toFixed(3) }}</dd>
          <dt>Blocker</dt>
          <dd>{{ s.augments.ocrBlocker ?? "None" }}</dd>
          <dt>Last error</dt>
          <dd>{{ v.lastError ?? "—" }}</dd>
        </dl>
      </SectionCard>
    </div>
    <SectionCard title="OCR last pass">
      <table v-if="v.lastOcr">
        <thead>
          <tr>
            <th>Card</th>
            <th>Text</th>
            <th>Match</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="(t, i) in v.lastOcr.texts" :key="i">
            <td>{{ i + 1 }}</td>
            <td>{{ t || "—" }}</td>
            <td>{{ v.lastOcr.scores[i]?.toFixed(2) ?? "—" }}</td>
          </tr>
        </tbody>
      </table>
      <p v-if="v.lastOcr" class="muted">
        {{ v.lastOcr.millis }} ms · {{ v.lastOcr.texts.length }} cards
      </p>
      <p v-else class="empty">No OCR pass yet.</p>
    </SectionCard>
    <SectionCard title="Stat anvils">
      <dl class="details">
        <dt>Shards</dt>
        <dd>
          {{ s.anvil.shardsLoaded }}
          {{ s.anvil.shardsSource ? `· ${s.anvil.shardsSource}` : "" }}
        </dd>
        <dt>Group / tier</dt>
        <dd>{{ s.anvil.group ?? "—" }} / {{ s.anvil.tier ?? "—" }}</dd>
        <dt>Status</dt>
        <dd>{{ s.anvil.status ?? s.anvil.error ?? "—" }}</dd>
        <dt>Enemy damage</dt>
        <dd>
          {{
            s.anvil.enemyDamage
              ? `${pct(s.anvil.enemyDamage.physical)} physical · ${pct(s.anvil.enemyDamage.magic)} magic`
              : "Unavailable"
          }}
        </dd>
      </dl>
      <table v-if="v.anvil">
        <thead>
          <tr>
            <th>Card</th>
            <th>Text</th>
            <th>Shard</th>
            <th>Rank</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="(t, i) in v.anvil.titleTexts" :key="i">
            <td>{{ i + 1 }}</td>
            <td>{{ t }}</td>
            <td>{{ v.anvil.decision.shards[i] ?? "—" }}</td>
            <td>{{ s.anvil.cards[i]?.rank ?? "—" }}</td>
          </tr>
        </tbody>
      </table>
    </SectionCard>
    <SectionCard title="Recent events">
      <p class="muted path">
        {{ s.diagnostics.logFile ?? "Log unavailable" }}
      </p>
      <p v-if="s.diagnostics.tuning" class="muted">
        Tuning · {{ s.diagnostics.tuning }}
      </p>
      <ul class="events">
        <li v-for="(event, i) in v.recentEvents" :key="i">{{ event }}</li>
      </ul>
      <p v-for="fault in s.diagnostics.faults" :key="fault" class="error">
        {{ fault }}
      </p>
    </SectionCard>
  </template>
  <p v-else class="empty">Waiting for engine.</p>
</template>
