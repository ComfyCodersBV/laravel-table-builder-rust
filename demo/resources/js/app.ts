import '../css/app.css';
import { createInertiaApp } from '@inertiajs/vue3';

void createInertiaApp({
    resolve: (name) => {
        const pages = import.meta.glob('./pages/**/*.vue', { eager: true });

        return pages[`./pages/${name}.vue`];
    },
});
