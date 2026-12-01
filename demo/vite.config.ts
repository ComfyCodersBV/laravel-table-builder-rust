import inertia from '@inertiajs/vite';
import tailwindcss from '@tailwindcss/vite';
import vue from '@vitejs/plugin-vue';
import laravel from 'laravel-vite-plugin';
import path from 'node:path';
import { defineConfig } from 'vite';

export default defineConfig({
    resolve: {
        alias: {
            '@table-builder': path.resolve(
                process.env.VUE_TABLE_BUILDER_PATH ?? path.resolve(import.meta.dirname, '../../laravel-vue-table-builder'),
                'resources/js',
            ),
        },
        dedupe: ['@inertiajs/vue3', 'reka-ui', 'vue'],
    },
    plugins: [
        laravel({
            input: 'resources/js/app.ts',
            refresh: ['resources/views/**'],
            detectTls: false,
        }),
        inertia(),
        vue(),
        tailwindcss(),
    ],
    server: {
        host: 'localhost',
        watch: { ignored: ['**/storage/**', '**/target/**'] },
    },
});
