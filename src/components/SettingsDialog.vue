<script setup lang="ts">
import { ChevronsUpDown } from "@lucide/vue";
import { reactive, ref } from "vue";
import { api, type Failure, type Settings } from "../api";
import { errorText, t } from "../i18n";
import { toFailure } from "../store";
import { theme, themes } from "../theme";
import FolderField from "./FolderField.vue";
import ModalDialog from "./ModalDialog.vue";

const props = defineProps<{ settings: Settings }>();
const emit = defineEmits<{ close: []; saved: [settings: Settings] }>();
const form = reactive({ ...props.settings, limitKb: Math.round(props.settings.speedLimit / 1024) });
const chosenTheme = ref(theme.value);
const error = ref<Failure>();

async function submit() {
  const { limitKb, ...rest } = form;
  const settings = { ...rest, speedLimit: limitKb * 1024 };
  try {
    await api.updateSettings(settings);
    theme.value = chosenTheme.value;
    emit("saved", settings);
  } catch (e) {
    error.value = toFailure(e);
  }
}
</script>

<template>
  <ModalDialog :title="t.settings" @close="emit('close')" @submit="submit">
    <FolderField v-model="form.dir" />
    <div class="pair">
      <label>{{ t.connectionsPerDownload }} <input v-model.number="form.connections" type="number" min="1" max="32" required /></label>
      <label>{{ t.maxActive }} <input v-model.number="form.maxActive" type="number" min="1" max="10" required /></label>
    </div>
    <label>
      {{ t.speedLimit }}
      <input v-model.number="form.limitKb" type="number" min="0" max="100000000" required />
      <small>{{ t.speedLimitHint }}</small>
    </label>
    <div class="pair">
      <label>
        {{ t.theme }}
        <span class="select">
          <select v-model="chosenTheme">
            <option v-for="name in themes" :key="name" :value="name">{{ t.themes[name] }}</option>
          </select>
          <ChevronsUpDown />
        </span>
      </label>
      <label>
        {{ t.language }}
        <span class="select">
          <select v-model="form.language">
            <option value="auto">{{ t.languageAuto }}</option>
            <option value="en" lang="en">English</option>
            <option value="id" lang="id">Bahasa Indonesia</option>
          </select>
          <ChevronsUpDown />
        </span>
      </label>
    </div>
    <p v-if="error" class="error" role="alert">{{ errorText(error) }}</p>
    <template #action><button class="primary">{{ t.save }}</button></template>
  </ModalDialog>
</template>
