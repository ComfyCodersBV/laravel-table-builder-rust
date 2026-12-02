<script setup lang="ts">
import { TableBuilder } from '@table-builder';
import type { TableData } from '@table-builder';
import ConfirmDialog from '../components/ConfirmDialog.vue';

defineProps<{
    products: TableData;
}>();
</script>

<template>
    <main class="mx-auto max-w-5xl p-8">
        <h1 class="mb-6 text-2xl font-semibold">Products</h1>
        <TableBuilder :table="products" />
        <ConfirmDialog />
    </main>
</template>
