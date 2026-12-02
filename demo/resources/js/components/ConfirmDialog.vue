<script setup lang="ts">
import { registerConfirmHandler } from '@table-builder';
import type { ConfirmDetails } from '@table-builder';
import { DialogContent, DialogDescription, DialogOverlay, DialogPortal, DialogRoot, DialogTitle } from 'reka-ui';
import { computed, onBeforeUnmount, ref } from 'vue';

const question = ref<string | null>(null);
const details = ref<ConfirmDetails | null>(null);
let answer: ((confirmed: boolean) => void) | null = null;

const open = computed({
    get: () => question.value !== null,
    set: (isOpen: boolean) => {
        if (!isOpen) {
            settle(false);
        }
    },
});

function settle(confirmed: boolean): void {
    answer?.(confirmed);
    answer = null;
    question.value = null;
    details.value = null;
}

registerConfirmHandler(
    (message: string, given?: ConfirmDetails) =>
        new Promise<boolean>((resolve) => {
            settle(false);
            question.value = message;
            details.value = given ?? null;
            answer = resolve;
        }),
);

onBeforeUnmount(() => {
    settle(false);
    registerConfirmHandler(null);
});
</script>

<template>
    <DialogRoot v-model:open="open">
        <DialogPortal>
            <DialogOverlay class="fixed inset-0 z-50 bg-black/50" />
            <DialogContent
                data-confirm-dialog
                class="fixed top-1/2 left-1/2 z-50 grid w-full max-w-md -translate-x-1/2 -translate-y-1/2 gap-4 rounded-lg border bg-white p-6 shadow-lg"
            >
                <DialogTitle class="text-lg font-semibold">{{ question }}</DialogTitle>
                <DialogDescription v-if="details?.text" class="text-sm text-gray-600">
                    {{ details.text }}
                </DialogDescription>
                <div class="flex justify-end gap-2">
                    <button type="button" class="rounded-md border px-3 py-1.5 text-sm" @click="settle(false)">
                        {{ details?.cancelButton || 'Cancel' }}
                    </button>
                    <button type="button" class="rounded-md bg-black px-3 py-1.5 text-sm text-white" @click="settle(true)">
                        {{ details?.confirmButton || 'Confirm' }}
                    </button>
                </div>
            </DialogContent>
        </DialogPortal>
    </DialogRoot>
</template>
